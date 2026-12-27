use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use windows::Gaming::Input::{Gamepad, GamepadVibration, RawGameController};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

use super::direct_xbox::DirectXbox;
use super::core::{invalidate_xinput_write_cache, send_vibration_force_zero, send_xinput};
use super::force_trigger::{FORCE_FEEDBACK_ENABLED, force_levels};
use crate::config::{ForceFeedbackTriggerConfig, TriggerCurve, TriggerMotorConfig, TriggerRumbleMode};
use crate::state::AppState;
use crate::ui_api::TriggerConnection;

const MICROSOFT_VENDOR_ID: u16 = 0x045e;
const REST_THRESHOLD: f64 = 0.004;
const DEVICE_SCAN_INTERVAL: Duration = Duration::from_millis(500);
const MOTOR_REFRESH_INTERVAL: Duration = Duration::from_millis(100);

/// ★音频反馈混合模式: 行程电平与音频电平按权重合成到扳机马达。
/// `weight_pct` = 音频占比 (0 = 纯行程 / 100 = 纯音频)，中间线性混合，音量越大音频项越强。
/// 仅扳机按下期间由调用方送入；未按下时调用方直接给 0。
#[inline]
fn mix_trigger_level(travel_level: u16, audio_level: u16, weight_pct: u32) -> u16 {
    if weight_pct == 0 {
        return travel_level;
    }
    if weight_pct >= 100 {
        return audio_level;
    }
    let w = weight_pct as f32 / 100.0;
    ((travel_level as f32) * (1.0 - w) + (audio_level as f32) * w).round() as u16
}

/// ★力反馈扳机预留接口：自适应扳机（DualSense 等）的阻力/行程反馈入口。
/// 当前只有 Xbox Impulse 触发马达，此接口先占位，后续适配时在此下发阻力曲线，
/// 不影响现有输出链。
#[allow(dead_code)]
fn apply_force_feedback_resistance(_side: usize, _travel: f64, _audio_level: u16) {
    // TODO: 力反馈扳机 (e.g. DualSense adaptive trigger) 阻力曲线下发。
}

#[derive(Default)]
struct TriggerMotor {
    mode: TriggerRumbleMode,
    stroke_complete: bool,
    active_level: u16,
    tail: Option<(Instant, u16)>,
}

impl TriggerMotor {
    fn level(&mut self, now: Instant, position: f64, config: TriggerMotorConfig) -> u16 {
        if !config.has_feedback() || !position.is_finite() {
            *self = Self::default();
            return 0;
        }
        if self.mode != config.mode {
            *self = Self { mode: config.mode, ..Self::default() };
        }

        let curve = TriggerCurve::new(config.points());
        let first = curve.points[0].travel_pct;
        let start = first / 100.0;
        let end = curve.points[2].travel_pct / 100.0;
        let resting = position <= REST_THRESHOLD;
        if resting {
            self.stroke_complete = false;
        }
        let tail_ms = match config.mode {
            TriggerRumbleMode::Hold => config.release_ms,
            TriggerRumbleMode::Pulse => config.pulse_ms,
        };
        if resting || position < start || self.stroke_complete {
            let last_level = std::mem::take(&mut self.active_level);
            if last_level > 0 {
                self.start_tail(now, last_level, tail_ms);
            }
            return match self.tail {
                Some((until, level)) if now < until => level,
                _ => 0,
            };
        }

        self.tail = None;
        let strength = curve.strength_at((position * 100.0).max(first));
        let level = (f64::from(u16::MAX) * strength / 100.0).round() as u16;
        if config.mode == TriggerRumbleMode::Pulse && position >= end {
            self.stroke_complete = true;
            self.active_level = 0;
            self.start_tail(now, level, tail_ms);
        } else {
            self.active_level = level;
        }
        level
    }

    fn start_tail(&mut self, now: Instant, level: u16, ms: u32) {
        self.tail = (ms > 0).then(|| {
            (now + Duration::from_millis(u64::from(ms.min(1000))), level)
        });
    }
}

struct WinRt;

impl WinRt {
    fn initialize() -> windows::core::Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}

impl Drop for WinRt {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

#[derive(Default)]
pub(super) struct TriggerOutput {
    direct: Option<DirectXbox>,
    next_direct_scan: Option<Instant>,
    motors: [TriggerMotor; 2],
    pad: Option<Gamepad>,
    last_levels: [u16; 4],
    last_write: Option<Instant>,
    next_scan: Option<Instant>,
    apartment: Option<WinRt>,
}

impl TriggerOutput {
    /// 主输出入口。
    /// - `left`/`right`: 已合流的握把马达电平 (游戏 + 音频)。
    /// - `audio`: 当前音频动态电平 `[L, R]`, 供音频反馈混合模式驱动扳机。
    pub(super) fn write(
        &mut self,
        state: &AppState,
        left: u16,
        right: u16,
        audio: [u16; 2],
    ) {
        let config = *crate::util::read_guard(&state.trigger_rumble_config);
        let configs = [config.left, config.right];
        let enabled = configs.into_iter().any(TriggerMotorConfig::has_feedback);
        let allowed = enabled && state.trigger_rumble_allowed();
        state.trigger_rumble_waiting_game.store(enabled && !allowed, Relaxed);

        // ★音频反馈混合模式参数 (AppState 原子镜像, 关闭时行为与 fork 完全一致)
        let mix_on = state.trigger_audio_mix_enabled.load(Relaxed);
        let mix_w = state.trigger_audio_weight_pct.load(Relaxed).min(100);
        let mute_grip = state.trigger_mute_grip_on_press.load(Relaxed);

        // 独立扫描线程发布结果，输出路径只读原子标志。
        let mut force = *crate::util::read_guard(&state.force_feedback_config);
        // ★功能总闸: 未启用时强制关掉力反馈开关, 旧配置残留也不会输出。
        if !FORCE_FEEDBACK_ENABLED {
            force.enabled = false;
        }
        let now = Instant::now();

        let grip = [left, right];
        // 力反馈扳机只要总开关开 + 识别到力反馈型号, 就算"允许输出" —— 不必依赖
        // Xbox 扳机震动曲线开关 (它是独立功能, 有自己的原生/音频两路)。
        let force_active = force.enabled && state.force_trigger_detected.load(Relaxed);
        // 扳机候选按本台控制器的硬件 ID 判断，不能拿整机的北通扫描结果替另一台授权。
        let connection = if allowed || force_active {
            self.write_xbox(
                grip, configs, audio, mix_on, mix_w, mute_grip, force, force_active,
                now,
            )
        } else {
            self.stop();
            TriggerConnection::None
        };
        state.trigger_rumble_connection.store(connection as u8, Relaxed);
        if connection == TriggerConnection::None {
            // 只补 XInput。原生输出已在仲裁器投递，不能用上一轮的显示值覆盖新音频/停震。
            let _ = send_xinput(left, right);
        }
    }

    fn write_xbox(
        &mut self,
        [left, right]: [u16; 2],
        [lt, rt]: [TriggerMotorConfig; 2],
        audio: [u16; 2],
        mix_on: bool,
        mix_w: u32,
        mute_grip: bool,
        force: ForceFeedbackTriggerConfig,
        force_active: bool,
        now: Instant,
    ) -> TriggerConnection {
        if self.direct.is_none() && self.next_direct_scan.is_none_or(|end| now >= end) {
            self.next_direct_scan = Some(now + DEVICE_SCAN_INTERVAL);
            if let Some(pad) = DirectXbox::open() {
                self.detach_wgi();
                self.motors = Default::default();
                send_vibration_force_zero();
                invalidate_xinput_write_cache();
                self.direct = Some(pad);
            }
        }
        if let Some(pad) = &mut self.direct {
            if let Some(positions) = pad.trigger_positions() {
                let levels = trigger_levels(
                    &mut self.motors,
                    now, [left, right], positions, [lt, rt], audio, mix_on, mix_w, mute_grip,
                    force, force_active,
                );
                if pad.write(levels).is_ok() {
                    return pad.connection;
                }
            }
            self.direct = None;
            self.motors = Default::default();
            self.next_direct_scan = Some(now + DEVICE_SCAN_INTERVAL);
        }

        if self.next_scan.is_none_or(|deadline| now >= deadline) {
            self.next_scan = Some(now + DEVICE_SCAN_INTERVAL);
            if self.apartment.is_none() {
                self.apartment = WinRt::initialize().ok();
            }
            if self.apartment.is_none() {
                return TriggerConnection::None;
            }
            let first_pad = Gamepad::Gamepads().ok().and_then(|pads| {
                let mut first = None;
                for index in 0..pads.Size().ok()? {
                    let Ok(pad) = pads.GetAt(index) else { continue };
                    if !trigger_candidate(&pad) { continue; }
                    if self.pad.as_ref() == Some(&pad) {
                        return Some(pad);
                    }
                    if first.is_none() {
                        first = Some(pad);
                    }
                }
                first
            });
            if first_pad != self.pad {
                self.detach_wgi();
                self.pad = first_pad;
                self.motors = Default::default();
                if self.pad.is_some() {
                    send_vibration_force_zero();
                    invalidate_xinput_write_cache();
                }
            }
        }

        let Some(pad) = &self.pad else { return TriggerConnection::None };
        let Ok(reading) = pad.GetCurrentReading() else {
            self.detach_wgi();
            return TriggerConnection::None;
        };
        let levels = trigger_levels(
            &mut self.motors,
            now,
            [left, right],
            [reading.LeftTrigger, reading.RightTrigger],
            [lt, rt],
            audio,
            mix_on,
            mix_w,
            mute_grip,
            force,
            force_active,
        );
        let refresh = levels != [0; 4]
            && self.last_write.is_some_and(|time| now.duration_since(time) >= MOTOR_REFRESH_INTERVAL);
        if levels != self.last_levels || refresh {
            if pad.SetVibration(vibration(levels)).is_err() {
                self.detach_wgi();
                return TriggerConnection::None;
            }
            self.last_levels = levels;
            self.last_write = Some(now);
        }
        TriggerConnection::Windows
    }

    fn detach_wgi(&mut self) {
        if let Some(pad) = self.pad.take() {
            if self.last_levels != [0; 4] {
                let _ = pad.SetVibration(GamepadVibration::default());
            }
            self.last_levels = [0; 4];
            self.last_write = None;
        }
    }

    pub(super) fn stop(&mut self) {
        self.direct = None;
        self.detach_wgi();
        self.motors = Default::default();
        self.next_scan = None;
        self.next_direct_scan = None;
    }
}

impl Drop for TriggerOutput {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 计算四马达电平 `[握把L, 握把R, LT, RT]` (独立函数, 只借 motors,
/// 避免与 `self.direct` 的借用冲突)。
/// 音频反馈混合: 扳机按下 (position 超行程起点) 时，用 `mix_trigger_level` 把
/// 音频动态信号按权重并入扳机马达；`mute_grip` 开启时同步把握把电平清零。
fn trigger_levels(
    motors: &mut [TriggerMotor; 2],
    now: Instant,
    grip: [u16; 2],
    positions: [f64; 2],
    configs: [TriggerMotorConfig; 2],
    audio: [u16; 2],
    mix_on: bool,
    mix_w: u32,
    mute_grip: bool,
    force: ForceFeedbackTriggerConfig,
    force_active: bool,
) -> [u16; 4] {
    let mut levels = [0u16; 4];
    // 与行程曲线使用同一个起点；已关闭的一侧不能混入音频，也不能误屏蔽握把。
    let pressed = [0, 1].map(|i| {
        let position = positions[i];
        configs[i].has_feedback() && position.is_finite() && position > REST_THRESHOLD
            && position >= TriggerCurve::new(configs[i].points()).points[0].travel_pct / 100.0
    });
    for side in 0..2 {
        let travel = motors[side].level(now, positions[side], configs[side]);
        let level = if mix_on && pressed[side] {
            mix_trigger_level(travel, audio[side], mix_w)
        } else {
            travel
        };
        levels[2 + side] = level;
    }
    // ★按下瞬间屏蔽握把音频震动: 任一侧扳机按下时握把让位给扳机。
    let any_pressed = pressed[0] || pressed[1];
    if mute_grip && mix_on && any_pressed {
        levels[0] = 0;
        levels[1] = 0;
        // 预留: 力反馈扳机阻力曲线在此下发。
        apply_force_feedback_resistance(0, positions[0], audio[0]);
        apply_force_feedback_resistance(1, positions[1], audio[1]);
    } else {
        levels[0] = grip[0];
        levels[1] = grip[1];
    }

    // ★力反馈扳机: 识别到北通70 手柄且总开关打开时, 扳机通道改由力反馈逻辑
    // 驱动 (原生行程 / 音频混合), 握把通道保持上方游戏/音频结果不变。
    // 关闭时整段跳过, 输出与旧版逐字节一致。
    if force_active {
        let [lt, rt] = force_levels(positions, audio, force);
        levels[2] = lt;
        levels[3] = rt;
    }
    levels
}

fn trigger_candidate(pad: &Gamepad) -> bool {
    let Ok(raw) = RawGameController::FromGameController(pad) else { return false };
    match (raw.HardwareVendorId(), raw.HardwareProductId()) {
        (Ok(vid), Ok(pid)) => supports_trigger_output(vid, pid),
        _ => false,
    }
}

fn supports_trigger_output(vid: u16, pid: u16) -> bool {
    use crate::pad_identity::{BetopTriggerCapability, betop_trigger_capability};
    if vid == MICROSOFT_VENDOR_ID {
        // 360（含虚拟 360）只有握把。02FF 为 Windows XboxGIP 逻辑接口。
        return matches!(pid, 0x02d1 | 0x02d9 | 0x02dd | 0x02e0 | 0x02e3 | 0x02ea | 0x02fd
            | 0x02ff | 0x0b00 | 0x0b05 | 0x0b12 | 0x0b13 | 0x0b20 | 0x0b22);
    }
    betop_trigger_capability(vid, pid) != BetopTriggerCapability::None
}

fn vibration([left, right, lt, rt]: [u16; 4]) -> GamepadVibration {
    let normalize = |value| f64::from(value) / f64::from(u16::MAX);
    GamepadVibration {
        LeftMotor: normalize(left),
        RightMotor: normalize(right),
        LeftTrigger: normalize(lt),
        RightTrigger: normalize(rt),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(strength: u32) -> u16 {
        (f64::from(u16::MAX) * f64::from(strength) / 100.0).round() as u16
    }

    fn example_range() -> TriggerMotorConfig {
        TriggerMotorConfig {
            enabled: true,
            min_strength: 5,
            max_strength: 15,
            travel_start: 10,
            travel_end: 100,
            ..Default::default()
        }
    }

    #[test]
    fn hold_maps_example_range_both_ways_and_saturates_above_the_upper_bound() {
        let now = Instant::now();
        let mut motor = TriggerMotor::default();
        let config = example_range();
        assert_eq!(motor.level(now, 0.09, config), 0);
        assert_eq!(motor.level(now, 0.10, config), level(5));
        assert_eq!(motor.level(now, 0.55, config), level(10));
        assert_eq!(motor.level(now, 1.0, config), level(15));
        assert_eq!(motor.level(now, 1.0, config), level(15));
        assert_eq!(motor.level(now, 0.55, config), level(10));
        assert_eq!(motor.level(now, 0.09, config), 0);
        let shorter = TriggerMotorConfig { travel_end: 70, ..config };
        assert_eq!(motor.level(now, 0.70, shorter), level(15));
        assert_eq!(motor.level(now, 0.95, shorter), level(15));
    }

    #[test]
    fn single_stroke_reaches_the_upper_strength_then_tails_once() {
        let now = Instant::now();
        let mut motor = TriggerMotor::default();
        let config = TriggerMotorConfig {
            travel_end: 70,
            mode: TriggerRumbleMode::Pulse,
            pulse_ms: 80,
            ..example_range()
        };
        let t = |ms| now + Duration::from_millis(ms);
        assert_eq!(motor.level(t(0), 0.10, config), level(5));
        assert_eq!(motor.level(t(10), 0.40, config), level(10));
        assert_eq!(motor.level(t(20), 0.70, config), level(15));
        assert_eq!(motor.level(t(99), 0.85, config), level(15));
        assert_eq!(motor.level(t(100), 1.0, config), 0);
        assert_eq!(motor.level(t(110), 0.50, config), 0);
        assert_eq!(motor.level(t(120), 0.0, config), 0);
        assert_eq!(motor.level(t(130), 0.10, config), level(5));
    }

    #[test]
    fn hold_tail_begins_below_the_range_and_a_zero_duration_stops_immediately() {
        let now = Instant::now();
        let config = TriggerMotorConfig { release_ms: 50, ..example_range() };
        let [mut left, mut right]: [TriggerMotor; 2] = Default::default();
        let t = |ms| now + Duration::from_millis(ms);
        assert_eq!(left.level(t(0), 0.10, config), level(5));
        assert_eq!(left.level(t(10), 0.09, config), level(5));
        assert_eq!(left.level(t(60), 0.09, config), 0);
        let other = TriggerMotorConfig { min_strength: 10, max_strength: 30, ..example_range() };
        assert_eq!(right.level(t(20), 0.55, other), level(20));
        assert_eq!(right.level(t(30), 0.0, other), 0);
        assert_eq!(left.level(t(70), f64::NAN, config), 0);
    }

    #[test]
    fn curve_drives_waiting_threshold_and_end_strength_independently_of_legacy_sliders() {
        use crate::config::TriggerCurvePoint;

        let config = TriggerMotorConfig {
            enabled: true,
            max_strength: 0,
            curve_points: Some([
                TriggerCurvePoint { travel_pct: 20.0, strength_pct: 27.0 },
                TriggerCurvePoint { travel_pct: 80.0, strength_pct: 40.0 },
                TriggerCurvePoint { travel_pct: 50.0, strength_pct: 72.0 },
            ]),
            ..Default::default()
        };
        let now = Instant::now();
        let mut motor = TriggerMotor::default();
        assert_eq!(motor.level(now, 0.19, config), 0);
        assert_eq!(motor.level(now, 0.20, config), level(27));
        assert_eq!(motor.level(now, 0.50, config), level(72));
        assert_eq!(motor.level(now, 0.95, config), level(40));
        assert_eq!(motor.level(now, 0.50, config), level(72));

        let pulse = TriggerMotorConfig { mode: TriggerRumbleMode::Pulse, pulse_ms: 25, ..config };
        assert_eq!(motor.level(now, 0.95, pulse), level(40));
        assert_eq!(motor.level(now + Duration::from_millis(25), 0.95, pulse), 0);
        assert_eq!(motor.level(now + Duration::from_millis(30), 0.50, pulse), 0);
    }

    #[test]
    fn single_stroke_with_zero_tail_emits_the_peak_only_on_arrival() {
        let now = Instant::now();
        let mut motor = TriggerMotor::default();
        let config = TriggerMotorConfig { mode: TriggerRumbleMode::Pulse, pulse_ms: 0, ..example_range() };
        assert_eq!(motor.level(now, 1.0, config), level(15));
        assert_eq!(motor.level(now, 1.0, config), 0);
    }

    // ── 音频反馈混合模式 ───────────────────────────────────────────────

    #[test]
    fn audio_mix_weight_endpoints_and_linear_middle() {
        // 0% = 纯行程, 100% = 纯音频, 50% = 线性中点。音量越大音频项越强。
        assert_eq!(mix_trigger_level(10_000, 40_000, 0), 10_000);
        assert_eq!(mix_trigger_level(10_000, 40_000, 100), 40_000);
        assert_eq!(mix_trigger_level(10_000, 40_000, 50), 25_000);
        // 音量 0 时混合结果趋向行程值, 不会凭空震动。
        assert_eq!(mix_trigger_level(12_000, 0, 50), 6_000);
    }

    #[test]
    fn trigger_routes_use_the_selected_device_not_global_brand_presence() {
        for (vid, pid) in [(0x045e, 0x028e), (0x045e, 0x0719), (0x20bc, 0x9999),
                           (0x054c, 0x0ce6), (0x057e, 0x2009), (0x28de, 0x1205)] {
            assert!(!supports_trigger_output(vid, pid));
        }
        assert!(supports_trigger_output(0x20bc, 0x5159));
        assert!(supports_trigger_output(0x045e, 0x0b12));
        assert!(supports_trigger_output(0x045e, 0x02ff));
    }

    #[test]
    fn muted_trigger_cannot_steal_audio_or_silence_the_grip() {
        let off = TriggerMotorConfig { enabled: false, ..example_range() };
        let mut motors = Default::default();
        for (configs, positions) in [([off, example_range()], [1.0, 0.0]),
                                     ([example_range(), off], [0.0, 1.0])] {
            let levels = trigger_levels(&mut motors, Instant::now(), [12, 34], positions,
                configs, [50000, 60000], true, 100, true, Default::default(), false);
            assert_eq!(levels, [12, 34, 0, 0]);
        }
    }

    #[test]
    fn audio_mix_travel_levels_with_mute_grip() {
        let now = Instant::now();
        let mut motors: [TriggerMotor; 2] = Default::default();
        let config = example_range(); // 行程 10%~100%, 强度 5%~15%
        // 两侧都按下到 50%, 音频左大右小, 权重 100% (纯音频), 开启屏蔽握把。
        let levels = trigger_levels(
            &mut motors,
            now,
            [30_000, 30_000],       // 握把电平
            [0.5, 0.5],             // 扳机行程
            [config, config],
            [50_000, 10_000],       // 音频电平: 左大右小
            true, 100, true,        // 混合开/纯音频/屏蔽握把
            ForceFeedbackTriggerConfig::default(), false, // 力反馈扳机关
        );
        assert_eq!(levels[0], 0, "按下瞬间握把音频被屏蔽");
        assert_eq!(levels[1], 0, "按下瞬间握把音频被屏蔽");
        assert_eq!(levels[2], 50_000, "LT 跟音频音量");
        assert_eq!(levels[3], 10_000, "RT 跟音频音量");

        // 松开扳机: 握把恢复, 扳机走行程强度 (权重 100% 但音频仍在 → 会跟音频,
        // 这是设计; 校验握把恢复即可)。
        let released = trigger_levels(
            &mut motors, now, [30_000, 30_000], [0.0, 0.0], [config, config],
            [50_000, 10_000], true, 100, true,
            ForceFeedbackTriggerConfig::default(), false,
        );
        assert_eq!(released[0], 30_000, "松开后握把恢复");
        assert_eq!(released[1], 30_000, "松开后握把恢复");
    }

    #[test]
    fn force_trigger_overrides_trigger_channels_but_leaves_grip_untouched() {
        let now = Instant::now();
        let mut motors: [TriggerMotor; 2] = Default::default();
        let config = example_range();
        let force = ForceFeedbackTriggerConfig {
            enabled: true,
            native_enabled: true,
            audio_enabled: false,
            audio_weight_pct: 50,
            left_strength_pct: 50,
            right_strength_pct: 50,
        };
        // 力反馈激活: 行程 100% × 强度 50% = 32768, 握把保持游戏电平。
        let levels = trigger_levels(
            &mut motors, now, [12_000, 9_000], [1.0, 0.5], [config, config],
            [0, 0], false, 0, false, force, true,
        );
        assert_eq!(levels[0], 12_000, "握把 L 不被力反馈改动");
        assert_eq!(levels[1], 9_000, "握把 R 不被力反馈改动");
        assert_eq!(levels[2], 32_768, "LT = 行程满 × 50% 强度");
        assert_eq!(levels[3], 16_384, "RT = 行程 50% × 50% 强度");
    }
}
