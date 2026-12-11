use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use windows::Gaming::Input::{Gamepad, GamepadVibration, RawGameController};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

use super::direct_xbox::DirectXbox;
use super::core::{invalidate_xinput_write_cache, send_vibration, send_vibration_force_zero};
use crate::config::{TriggerCurve, TriggerMotorConfig, TriggerRumbleMode};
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

        let grip = [left, right];
        let connection = if allowed {
            self.write_xbox(grip, configs, audio, mix_on, mix_w, mute_grip, Instant::now())
        } else {
            self.stop();
            TriggerConnection::None
        };
        state.trigger_rumble_connection.store(connection as u8, Relaxed);
        if connection == TriggerConnection::None {
            // 主线 send_vibration 为三参数 (第三位 force), 扳机不可用时走标准 XInput 双马达。
            let _ = send_vibration(left, right, false);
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
                    if self.pad.as_ref() == Some(&pad) {
                        return Some(pad);
                    }
                    if first.is_none() && is_xbox(&pad) {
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
) -> [u16; 4] {
    let mut levels = [0u16; 4];
    let pressed = [
        positions[0] > REST_THRESHOLD && configs[0].travel_start as f64 / 100.0 <= positions[0],
        positions[1] > REST_THRESHOLD && configs[1].travel_start as f64 / 100.0 <= positions[1],
    ];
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
    levels
}

fn is_xbox(pad: &Gamepad) -> bool {
    RawGameController::FromGameController(pad)
        .and_then(|controller| controller.HardwareVendorId())
        .is_ok_and(|vendor| vendor == MICROSOFT_VENDOR_ID)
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
        );
        assert_eq!(released[0], 30_000, "松开后握把恢复");
        assert_eq!(released[1], 30_000, "松开后握把恢复");
    }
}
