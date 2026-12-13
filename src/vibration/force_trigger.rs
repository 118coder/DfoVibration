//! ★力反馈扳机 (北通70 系列) —— 识别 + 电平计算, 纯逻辑优先, 便于离线单测。
//!
//! 两种输入源:
//!   - 原生模式: 扳机行程越大, 力反馈越强 (与"扳机震动"同一套行程语义);
//!   - 音频模式: 读系统音频电平, 音量越大/节奏越强, 力反馈越强。
//! 两种模式可同时开, 用 `audio_weight_pct` 线性混合。
//! 无论哪种模式, **只在扳机按下时输出**, 松开立即归零。
//!
//! ★当前状态: 功能暂未启用。将来要启用时, 把下面的 `FORCE_FEEDBACK_ENABLED`
//! 改成 `true`, 并恢复 gui/types.rs 与 gui/lite/mod.rs 里注释掉的导航项即可。
//! 关闭时即使旧配置里留着 enabled=true 也不会产生任何输出。

/// ★力反馈扳机功能总闸 (暂关)。将来启用改 true + 恢复两处导航项。
pub(super) const FORCE_FEEDBACK_ENABLED: bool = false;

use hidapi::HidApi;

use crate::config::ForceFeedbackTriggerConfig;
use crate::pad_identity::{BetopTriggerCapability, betop_trigger_capability, is_betop};

/// 静止阈值: 行程低于该比例视为未按下 (与扳机震动保持一致)。
const REST_THRESHOLD: f64 = 0.004;

/// 一次 HID 扫描得到的北通手柄识别结果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct BetopScan {
    /// 识别到任意北通手柄 (VID 属于北通)
    pub any: bool,
    /// 识别到支持原生扳机震动的北通型号 (线性/共享扳机, 扳机震动页用)
    pub linear_trigger: bool,
    /// 识别到北通70 力反馈扳机型号 (VID+PID 命中清单)
    pub force_trigger: bool,
}

// 在独立线程复用原北通扫描，绝不在输出 tick / GUI / 鼠标回调里枚举 HID。
fn inventory() -> (BetopScan, String) {
    let Ok(api) = HidApi::new() else { return Default::default() };
    let mut result = BetopScan::default();
    let mut labels = std::collections::BTreeSet::new();
    for info in api.device_list() {
        let vid = info.vendor_id();
        let pid = info.product_id();
        if let Some(label) = crate::pad_identity::brands::identify(
            vid, pid, info.usage_page(), info.usage(),
            info.manufacturer_string().unwrap_or_default(), info.product_string().unwrap_or_default(),
        ) {
            labels.insert(label);
        }
        // 北通能力继续只看原有 VID/PID 清单，绝不使用名称推断。
        if is_betop(vid) {
            result.any = true;
            match betop_trigger_capability(vid, pid) {
                BetopTriggerCapability::LinearTrigger => result.linear_trigger = true,
                BetopTriggerCapability::ForceTrigger => result.force_trigger = true,
                BetopTriggerCapability::None => {}
            }
        }
    }
    (result, labels.into_iter().collect::<Vec<_>>().join("、"))
}

pub(super) fn watch_pads(state: &crate::state::AppState) {
    use std::sync::atomic::Ordering::Relaxed;
    while !state.should_exit() {
        let (scan, labels) = inventory();
        state.betop_detected.store(scan.any, Relaxed);
        state.betop_linear_detected.store(scan.linear_trigger, Relaxed);
        state.force_trigger_detected.store(scan.force_trigger, Relaxed);
        if crate::util::read_guard(&state.pad_labels).as_ref() != labels.as_str() {
            *crate::util::write_guard(&state.pad_labels) = labels.into();
        }
        // 扳机启用时保持 500ms 热插拔探测，普通状态降到 3s。
        for _ in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let cfg = *crate::util::read_guard(&state.trigger_rumble_config);
            if state.should_exit() || cfg.left.has_feedback() || cfg.right.has_feedback() { break; }
        }
    }
}

#[cfg(test)]
mod detect_tests {
    use super::*;
    use crate::pad_identity::{BETOP, BETOP_FORCE_TRIGGER_PIDS, is_betop_force_trigger};

    #[test]
    fn scan_classifies_vendor_and_force_model_from_pid_list() {
        // 用与运行扫描相同的判定, 验证分类逻辑: 力反馈型号必然也是北通系列。
        for pid in BETOP_FORCE_TRIGGER_PIDS {
            assert!(is_betop(BETOP));
            assert!(is_betop_force_trigger(BETOP, pid));
        }
        assert!(is_betop(BETOP) && !is_betop_force_trigger(BETOP, 0x5159));
    }
}

#[inline]
fn pct_to_level(pct: u32) -> u16 {
    ((u16::MAX as f32) * (pct.min(100) as f32) / 100.0).round() as u16
}

/// 单侧电平: 行程比例 (0.0..=1.0) × 强度上限 → u16 电平。
#[inline]
fn travel_level(position: f64, strength_pct: u32) -> u16 {
    let p = position.clamp(0.0, 1.0);
    ((u16::MAX as f64) * p * (strength_pct.min(100) as f64) / 100.0).round() as u16
}

/// 计算力反馈扳机左右通道电平 `[LT, RT]`。
///
/// - `positions`: 左右扳机行程比例 (0.0..=1.0);
/// - `audio`: 左右音频电平 (0..=65535), 仅音频模式使用;
/// - `config`: 力反馈扳机配置。
///
/// 语义:
///   - 总开关关 / 两模式都关 → 全 0;
///   - 只开原生 → 按行程比例 × 强度;
///   - 只开音频 → 按音频电平 × 强度, 仅按下时起震;
///   - 两开 → 原生×(1-w) + 音频×w, w = 权重/100。
pub(super) fn force_levels(
    positions: [f64; 2],
    audio: [u16; 2],
    config: ForceFeedbackTriggerConfig,
) -> [u16; 2] {
    let mut out = [0u16; 2];
    if !config.enabled || (!config.native_enabled && !config.audio_enabled) {
        return out;
    }
    let strengths = [config.left_strength_pct, config.right_strength_pct];
    let w = (config.audio_weight_pct.min(100) as f32) / 100.0;

    for side in 0..2 {
        let position = positions[side];
        if !position.is_finite() || position <= REST_THRESHOLD {
            // 松开扳机 → 该通道立即归零 (仅按下时触发)。
            out[side] = 0;
            continue;
        }
        let native = if config.native_enabled {
            travel_level(position, strengths[side])
        } else {
            0
        };
        let audio_level = if config.audio_enabled {
            // 音频按强度上限等比缩放, 保证滑杆能真正控制力度。
            ((audio[side] as f32) * (strengths[side].min(100) as f32) / 100.0).round() as u16
        } else {
            0
        };
        out[side] = match (config.native_enabled, config.audio_enabled) {
            (true, true) => ((native as f32) * (1.0 - w) + (audio_level as f32) * w).round() as u16,
            (true, false) => native,
            (false, true) => audio_level,
            (false, false) => 0,
        };
    }
    out
}

/// 强度上限对应的 u16 电平, 供 UI/状态显示复用。
#[allow(dead_code)]
pub(super) fn strength_ceiling(strength_pct: u32) -> u16 {
    pct_to_level(strength_pct)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> ForceFeedbackTriggerConfig {
        ForceFeedbackTriggerConfig {
            enabled: true,
            native_enabled: true,
            audio_enabled: false,
            audio_weight_pct: 50,
            left_strength_pct: 60,
            right_strength_pct: 60,
        }
    }

    #[test]
    fn disabled_or_no_mode_emits_zero() {
        let mut c = cfg();
        c.enabled = false;
        assert_eq!(force_levels([0.5, 0.5], [u16::MAX; 2], c), [0, 0]);
        let mut c = cfg();
        c.native_enabled = false;
        c.audio_enabled = false;
        assert_eq!(force_levels([0.5, 0.5], [u16::MAX; 2], c), [0, 0]);
    }

    #[test]
    fn native_only_scales_with_travel_and_strength() {
        let c = cfg();
        let half = force_levels([0.5, 0.0], [0; 2], c);
        assert_eq!(half[0], pct_to_level(30), "行程 50% × 强度 60% = 30%");
        assert_eq!(half[1], 0, "未按下通道归零");
        let full = force_levels([1.0, 0.5], [0; 2], c);
        assert_eq!(full[0], pct_to_level(60));
    }

    #[test]
    fn audio_only_fires_only_when_trigger_pressed() {
        let mut c = cfg();
        c.native_enabled = false;
        c.audio_enabled = true;
        let levels = force_levels([0.4, 0.0], [u16::MAX, u16::MAX], c);
        assert_eq!(levels[0], pct_to_level(60), "音频满幅 × 强度 60%");
        assert_eq!(levels[1], 0, "未按下时音频不驱动");
    }

    #[test]
    fn both_modes_mix_by_weight_endpoints_and_middle() {
        let mut c = cfg();
        c.audio_enabled = true;
        let pos = [1.0, 1.0];
        let audio = [0, u16::MAX];
        c.audio_weight_pct = 0;
        assert_eq!(force_levels(pos, audio, c)[0], pct_to_level(60), "0% = 纯原生");
        c.audio_weight_pct = 100;
        assert_eq!(force_levels(pos, audio, c)[0], 0, "100% = 纯音频 (音频为 0)");
        assert_eq!(force_levels(pos, audio, c)[1], pct_to_level(60));
        c.audio_weight_pct = 50;
        assert_eq!(
            force_levels(pos, audio, c)[0],
            (pct_to_level(60) as f32 / 2.0).round() as u16,
            "50% 混合 = 原生一半"
        );
    }

    #[test]
    fn resting_and_non_finite_positions_are_silent() {
        let mut c = cfg();
        c.audio_enabled = true;
        assert_eq!(force_levels([0.003, f64::NAN], [u16::MAX; 2], c), [0, 0]);
    }
}
