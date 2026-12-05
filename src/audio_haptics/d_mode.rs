//! ★D 模式（仿飞智系音频算法 / HapticsRouter multiband）—— 多频段冲击增强层。
//!
//! # 来源与边界（重要，勿冒充"逐字节移植"）
//! 参考对象：HapticsRouter v2.5（Gitee `violetpr/HapticsRouter_manual`，仓库描述"仅文档"，
//! 无源码）。2026-12-06 用 IDA Pro 9.4 反编译其发行版 exe，取得：
//!   - `haptic_mode` 四模式：`none=0 / lowpass=1 / envelope=2 / multiband=3`；
//!     README 明示 multiband = 多频段加权混合，对应飞智"冲击增强"，玩游戏推荐。
//!   - `mb.*`（Layered haptic shared）全套配置键：input_gain / gain_env / gain_mb /
//!     noise_gate / limiter / bg_gain / bg_limit / bg_mix / tr_gain / tr_threshold /
//!     tr_ratio / slow_env_ms / duck / punch_limit / rms_limit / res_attack_ms /
//!     res_release_ms / carrier_morph_ms / dyn_* 等。
//! 默认值是运行期全局变量（静态不可得），所以本模块的常数是**按同语义重新标定**，
//! 不是从 exe 抄来的数值。本文件是本项目独立实现。
//!
//! # 设计约束（与 A/B/C 一致）
//! - 纯函数 + 小状态容器，引擎线程独占，热路径零堆分配；
//! - `DMode::fuse` 在 `active=false`（D 未启用/参数 0/非有限输入）时原样返回 B 目标，
//!   保证 A/B/C 路径逐字节不变；
//! - 量纲：输入 int16 尺度 RMS（`dsp::XSCALE`），输出 0..1 马达电平。

use crate::audio_haptics::dsp::{BAND_EDGES, NUM_BANDS};

/// D 层参数（复用 C 的三个用户旋钮；0 = 整层旁路，无损回 B）。
#[derive(Debug, Clone, Copy)]
pub struct DParams {
    /// 冲击增强强度 % 0..=100（映射 mb.tr_gain / gain_mb）。0 = 旁路。
    pub punch_pct: u32,
    /// 背景抑制 % 0..=100（映射 mb.bg_gain / bg_mix / duck）。
    pub background_suppress_pct: u32,
    /// 多频带融合开关（false = 只保留单频包络，接近 envelope 模式）。
    pub multiband: bool,
    /// 固定频率正弦载波 Hz（HapticsRouter `env_sine_hz`；0 = 不做载波，
    /// 直接用包络电平驱动马达；>0 = 包络幅度 × 正弦载波）。
    pub carrier_hz: u32,
}

impl Default for DParams {
    fn default() -> Self {
        Self {
            punch_pct: 70,
            background_suppress_pct: 55,
            multiband: true,
            carrier_hz: 0,
        }
    }
}

/// D 层一帧融合输出。
#[derive(Debug, Clone, Copy)]
pub struct DOut {
    pub active: bool,
    pub target_l: f32,
    pub target_r: f32,
    /// 本帧瞬态冲击强度（遥测/调试）。
    pub punch: f32,
    /// 本帧背景层电平（遥测/调试）。
    pub background: f32,
}

impl Default for DOut {
    fn default() -> Self {
        Self {
            active: false,
            target_l: 0.0,
            target_r: 0.0,
            punch: 0.0,
            background: 0.0,
        }
    }
}

/* ── HapticsRouter mb.* 语义的常数（按本项目量纲重新标定） ── */
/// 慢包络时间常数 ms（mb.slow_env_ms）。
const SLOW_ENV_MS: f32 = 260.0;
/// 瞬态门限相对慢包络的倍数（mb.tr_threshold）。
const TRANSIENT_THRESHOLD: f32 = 1.35;
/// 瞬态扩张比（mb.tr_ratio）。
const TRANSIENT_RATIO: f32 = 1.8;
/// 背景层混合上限（mb.bg_mix / bg_gain）。
const BG_MIX_MAX: f32 = 0.45;
/// 输出总限幅（mb.limiter / punch_limit / rms_limit）。
const OUTPUT_LIMIT: f32 = 1.0;
/// 多频段权重（20-80 / 80-250 / 250-2k / 2k-8k / 8k+ Hz），
/// 对应 mb.gain_mb 的五段加权：低频给重量、中频给主体、高频给细节。
const BAND_WEIGHTS: [f32; NUM_BANDS] = [0.30, 0.55, 1.00, 0.75, 0.35];
/// 左马达取低三段、右马达取高三段的分界（与 dsp 的 BAND_EDGES 对应）。
const LEFT_BANDS: usize = 3;

/// D 模式状态（引擎线程独占；构造期定长，热路径零堆分配）。
pub struct DMode {
    rate: f32,
    /// 慢包络（背景层）：每频带一个（mb.slow_env_ms）。
    slow: [f32; NUM_BANDS],
    /// 快包络（冲击层）：每频带一个。
    fast: [f32; NUM_BANDS],
    /// 上一帧融合目标（用于 carrier_morph 平滑）。
    prev_l: f32,
    prev_r: f32,
    /// 固定频率正弦载波相位（envelope 模式; HapticsRouter env_sine_hz）。
    carrier_phase: f32,
    warmed: bool,
}

impl DMode {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            slow: [0.0; NUM_BANDS],
            fast: [0.0; NUM_BANDS],
            prev_l: 0.0,
            prev_r: 0.0,
            carrier_phase: 0.0,
            warmed: false,
        }
    }

    pub fn reset(&mut self) {
        self.slow.fill(0.0);
        self.fast.fill(0.0);
        self.prev_l = 0.0;
        self.prev_r = 0.0;
        self.carrier_phase = 0.0;
        self.warmed = false;
    }

    #[inline]
    fn hop_ms(&self) -> f32 {
        // dsp 用 FFT_SIZE=1024 / HOP=512, 每 hop = 512/sample 秒。
        if self.rate > 0.0 {
            512.0 * 1000.0 / self.rate
        } else {
            32.0
        }
    }

    /// 一帧融合：输入 B 层已算好的 tl/tr + 本帧 5 频带 RMS（int16 尺度）。
    /// `active=false` 时原样返回 B 目标（A/B/C 零改动保证）。
    pub fn fuse(&mut self, tl: f32, tr: f32, band_rms: [f32; NUM_BANDS], p: &DParams) -> DOut {
        if p.punch_pct == 0 {
            return DOut {
                active: false,
                target_l: tl,
                target_r: tr,
                ..Default::default()
            };
        }
        if !tl.is_finite() || !tr.is_finite() || band_rms.iter().any(|v| !v.is_finite()) {
            return DOut {
                active: false,
                target_l: tl.max(0.0),
                target_r: tr.max(0.0),
                ..Default::default()
            };
        }

        let dt = self.hop_ms();
        let a_slow = (1.0 - (-dt / SLOW_ENV_MS).exp()).clamp(0.0, 1.0);
        let a_fast = (1.0 - (-dt / 28.0).exp()).clamp(0.0, 1.0);

        let punch = (p.punch_pct.min(100) as f32 / 100.0).clamp(0.0, 1.0);
        let bg_sup = (p.background_suppress_pct.min(100) as f32 / 100.0).clamp(0.0, 1.0);

        let mut low_sum = 0.0f32;
        let mut high_sum = 0.0f32;
        let mut bg_sum = 0.0f32;
        let mut punch_sum = 0.0f32;

        for i in 0..NUM_BANDS {
            let x = band_rms[i].max(0.0);
            // 慢包络 = 背景层（mb.bg_gain / slow_env_ms）
            self.slow[i] += (x - self.slow[i]) * a_slow;
            // 快包络 = 冲击层（tr_gain / res_attack_ms）
            self.fast[i] += (x - self.fast[i]) * a_fast;

            let bg = self.slow[i] * BAND_WEIGHTS[i];
            let tr = self.fast[i] - self.slow[i] * TRANSIENT_THRESHOLD;
            let tr = if tr > 0.0 { tr * TRANSIENT_RATIO } else { 0.0 };

            bg_sum += bg;
            punch_sum += tr * BAND_WEIGHTS[i];

            // 双马达分频：低三段给左，高三段给右（multiband 才分频；
            // 非 multiband 时退化为 envelope —— 左右取同一加权和）。
            if p.multiband && i < LEFT_BANDS {
                low_sum += bg * (1.0 - bg_sup * BG_MIX_MAX) + tr * punch;
            } else if p.multiband {
                high_sum += bg * (1.0 - bg_sup * BG_MIX_MAX) + tr * punch;
            } else {
                let v = bg * (1.0 - bg_sup * BG_MIX_MAX) + tr * punch;
                low_sum += v;
                high_sum += v;
            }
        }

        // 归一到 0..1 马达电平（int16 尺度 → 与 dsp map_max 同量级）。
        let denom = 4200.0f32;
        let mut dl = (low_sum / denom).clamp(0.0, OUTPUT_LIMIT);
        let mut dr = (high_sum / denom).clamp(0.0, OUTPUT_LIMIT);

        // 首帧暖机：避免冷启动从 0 跳到满幅（carrier_morph_ms 的简化）。
        if !self.warmed {
            self.prev_l = dl;
            self.prev_r = dr;
            self.warmed = true;
        }
        let morph = (1.0 - (-dt / 60.0).exp()).clamp(0.0, 1.0);
        dl = self.prev_l + (dl - self.prev_l) * morph;
        dr = self.prev_r + (dr - self.prev_r) * morph;
        self.prev_l = dl;
        self.prev_r = dr;

        // ★固定频率正弦载波（HapticsRouter envelope/multiband 的 env_sine_hz 语义）：
        // 载波不改变包络的能量，只把连续电平调制成"固定频率的震颤"，
        // 让马达起振更干脆、低频重量感更明显。相位按帧步进，避免每帧重置产生咔哒声。
        if p.carrier_hz > 0 && self.rate > 0.0 {
            let hz = p.carrier_hz.min(200) as f32;
            self.carrier_phase += 2.0 * std::f32::consts::PI * hz * dt / 1000.0;
            if self.carrier_phase > std::f32::consts::TAU {
                self.carrier_phase -= std::f32::consts::TAU;
            }
            // 0.65 + 0.35*sin: 保留 65% 直流分量，避免过零点完全没输出（马达起不来）。
            let carrier = 0.65 + 0.35 * self.carrier_phase.sin();
            dl *= carrier;
            dr *= carrier;
        }

        // D 层是"增强层"：取 B 目标与本层目标的较大者，保证不削弱 B 的手感。
        let out_l = tl.max(dl);
        let out_r = tr.max(dr);

        DOut {
            active: true,
            target_l: out_l.clamp(0.0, OUTPUT_LIMIT),
            target_r: out_r.clamp(0.0, OUTPUT_LIMIT),
            punch: punch_sum / denom,
            background: bg_sum / denom,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d_mode_bypass_when_punch_zero() {
        let mut d = DMode::new(48000.0);
        let out = d.fuse(0.31, 0.42, [100.0; NUM_BANDS], &DParams { punch_pct: 0, ..Default::default() });
        assert!(!out.active);
        assert_eq!(out.target_l, 0.31);
        assert_eq!(out.target_r, 0.42);
    }

    #[test]
    fn d_mode_boosts_transient_without_weakening_b() {
        let mut d = DMode::new(48000.0);
        let bands = [1500.0, 1800.0, 2600.0, 400.0, 100.0];
        let out = d.fuse(0.20, 0.20, bands, &DParams::default());
        assert!(out.active);
        assert!(out.target_l >= 0.20, "D 层不得削弱 B 目标");
        assert!(out.target_r >= 0.20, "D 层不得削弱 B 目标");
        assert!(out.punch >= 0.0 && out.punch.is_finite());
        assert!(out.background >= 0.0 && out.background.is_finite());
    }

    #[test]
    fn d_mode_non_multiband_keeps_left_right_symmetric() {
        let mut d = DMode::new(48000.0);
        let bands = [1200.0, 1500.0, 2200.0, 900.0, 200.0];
        let out = d.fuse(0.0, 0.0, bands, &DParams {
            punch_pct: 50,
            background_suppress_pct: 50,
            multiband: false,
            carrier_hz: 0, // 载波关闭才测左右对称（载波开启会引入相位差）
        });
        assert!(out.active);
        assert!((out.target_l - out.target_r).abs() < 1e-5, "非 multiband 应左右对称");
    }

    #[test]
    fn d_mode_carrier_modulates_without_silence() {
        let mut d = DMode::new(48000.0);
        let bands = [1500.0; NUM_BANDS];
        let p = DParams {
            punch_pct: 70,
            background_suppress_pct: 50,
            multiband: false,
            carrier_hz: 34, // env_sine_hz
        };
        let mut saw_output = false;
        for _ in 0..20 {
            let out = d.fuse(0.0, 0.0, bands, &p);
            assert!(out.active);
            // 载波保留 65% 直流，任何相位都不该完全静音（马达起不来）。
            assert!(out.target_l > 0.0);
            saw_output = true;
        }
        assert!(saw_output);
    }

    #[test]
    fn d_mode_reset_clears_envelopes() {
        let mut d = DMode::new(48000.0);
        let _ = d.fuse(0.0, 0.0, [1000.0; NUM_BANDS], &DParams::default());
        d.reset();
        assert!(!d.warmed);
        assert!(d.slow.iter().all(|v| *v == 0.0));
    }
}
