//! ★D 模式（仿飞智系音频算法 / HapticsRouter layered+multiband）—— 原版算法忠实复刻。
//!
//! # 来源与边界（重要）
//! 参考：HapticsRouter v2.5（Gitee `violetpr/HapticsRouter_manual`，仓库"仅文档"无源码）。
//! 2026-12-06 用 REA 7.0.0 + IDA 9.4 headless 完整逆向其 exe（SHA256 `2adde753…`）：
//!   - 模式 none=0/lowpass=1/envelope=2/multiband=3（`sub_140060170`）；
//!   - 7 频带硬编码表 `unk_1402261C0`（exe .data VA 0x1402261C0，63 float）；
//!   - ★先用默认配置工厂 `sub_14005FD20` 拿到 mb.* **全部真实默认值**（此前静态读不到）；
//!   - ★"感觉上分离 BGM"的真正机制（layered `sub_1400643B0`）：
//!       `bg = fminf(bg_mix=0.12, bg_gain·bg_env)` 背景封顶 12% +
//!       `tr = tr_gain=5.0 · (bg_hp - tr_threshold=0.82)` 瞬态放大 5 倍 +
//!       瞬态命中时 punch_phase_reset 清零全部带状态 + duck 闪避。
//!     一压一放 → 听感上就像 BGM 被分离。完整证据见：
//!       `研究文档/HapticsRouter_飞智算法_完整逆向与复刻评估_REA_20261206.md` §11。
//!
//! # 复刻边界（诚实）
//! 原版逐样本 IIR + 逐样本正弦波形；本项目是帧级 FFT RMS + 每帧一个马达电平。
//! 用 FFT 频域能量替代逐样本带通（稳态数学等价 Parseval），载波做帧级幅度调制。
//! 是**算法结构与数值忠实复刻**，非逐字节波形等价。
//!
//! # 设计约束
//! - D 关闭（punch_pct==0 / 非有限输入）时原样返回 B 目标，A/B/C 逐字节不变；
//! - 纯逻辑 + 定长状态，热路径零堆分配；量纲：输入 int16 尺度 RMS（`XSCALE`）。

use crate::audio_haptics::dsp::XSCALE;

/// 原项目 7 频带硬编码表 `unk_1402261C0`（63 float，逐项从 exe .data 读出）。
/// 每带：[low, high, carrier_hz, gate%, env_param, release_ms, gain%, L%, R%]。
/// 带 0/1、5/6 频率重叠 = 原设计的叠加强化层，DSP 按 [low,high] 独立聚合。
pub const D_BANDS: usize = 7;
pub const D_BAND_TABLE: [[f32; 9]; D_BANDS] = [
    [35.0, 140.0, 65.0, 56.0, 8.0, 120.0, 14.0, 28.0, 28.0],
    [55.0, 95.0, 65.0, 48.0, 35.0, 80.0, 1.0, 1.0, 1.0],
    [180.0, 700.0, 72.0, 32.0, 1.8, 52.0, 18.0, 18.0, 18.0],
    [800.0, 1600.0, 78.0, 24.0, 0.55, 24.0, 18.0, 14.0, 14.0],
    [1800.0, 5200.0, 65.0, 2.0, 0.32, 18.0, 100.0, 96.0, 96.0],
    [4800.0, 9800.0, 96.0, 1.0, 0.18, 18.0, 78.0, 72.0, 72.0],
    [5200.0, 9500.0, 65.0, 1.0, 0.22, 18.0, 100.0, 100.0, 100.0],
];

/// ★原版 mb.* 真实默认值（exe 配置工厂 `sub_14005FD20` 解码；配置存百分比整数，
/// 算法里 ×0.01）。默认预设（Xbox 均衡）= 这些值，逐项可追溯。
pub mod original_defaults {
    pub const INPUT_GAIN: f32 = 1.28;      // 128
    pub const NOISE_GATE: f32 = 0.10;      // 10
    pub const GAIN_ENV: f32 = 0.04;        // 4
    pub const GAIN_MB: f32 = 0.04;         // 4
    pub const BG_GAIN: f32 = 0.04;         // 4
    pub const BG_LIMIT: f32 = 0.08;        // 直接用
    pub const BG_MIX: f32 = 0.12;          // 背景封顶 12% —— BGM 屏蔽核心
    pub const TR_GAIN: f32 = 5.00;         // 500 —— 瞬态放大 5 倍 —— 分离感核心
    pub const TR_THRESHOLD: f32 = 0.82;    // 直接用
    pub const TR_RATIO: f32 = 1.78;        // 178
    pub const SLOW_ENV_MS: f32 = 950.0;
    pub const DUCK: f32 = 0.91;
    pub const DUCK_MS: f32 = 80.0;
    pub const PUNCH_LIMIT: f32 = 1.00;
    pub const RMS_LIMIT: f32 = 0.78;
    pub const RES_ATTACK_MS: f32 = 8.0;
    pub const RES_RELEASE_MS: f32 = 120.0;
    pub const CARRIER_MORPH_MS: f32 = 12.0;
    pub const SHARP_GATE_HZ: f32 = 4800.0;
    pub const SHARP_GATE_THR: f32 = 0.22;
    pub const LOW_PUNCH_SUPP: f32 = 0.94;
    pub const NOTCH_HZ: f32 = 100.0;
    pub const NOTCH_Q: f32 = 2.0;
    pub const NOTCH_DEPTH: f32 = 0.80;
    pub const DYN_MIN_DEPTH: f32 = 0.05;
    pub const DYN_START_LEVEL: f32 = 0.10;
    pub const DYN_FULL_LEVEL: f32 = 0.32;
    pub const DYN_ATTACK_MS: f32 = 12.0;
    pub const DYN_RELEASE_MS: f32 = 140.0;
    pub const LAYERED: bool = false;       // 默认走精简 7 带版
    pub const TR_ENABLED: bool = true;
    pub const PUNCH_PHASE_RESET: bool = true;
}

/// D 层参数。字段语义对齐原版 layered；由预设字段在 dsp.rs 里映射。
#[derive(Debug, Clone, Copy)]
pub struct DParams {
    /// 算法总强度 0..=100（缩放 input_gain/punch 输出）。0 = 整层旁路。
    pub punch_pct: u32,
    /// 背景封顶强度 0..=100：100=原版 bg_mix(0.12) 全压制，0=不压背景。
    pub background_suppress_pct: u32,
    /// true = 7 频带版（multiband）；false = 单带 envelope 版。
    pub multiband: bool,
    /// 固定正弦载波 Hz；0 = 用每带表内载波（原版 multiband）；>0 = 覆盖（envelope）。
    pub carrier_hz: u32,
    /// 瞬态放大倍数（原版 tr_gain=5.0）；预设可调：低=柔和，高=猛冲击。
    pub tr_gain: f32,
    /// 背景封顶比例（原版 bg_mix=0.12）；预设可调：小=压得更狠（更干净）。
    pub bg_mix: f32,
    /// 额外 BGM 门控 0..1（本项目 C 模式 HPSS/REPET；默认档=0 不用，忠实原版）。
    pub bgm_gate: f32,
}

impl Default for DParams {
    fn default() -> Self {
        Self {
            punch_pct: 70,
            background_suppress_pct: 100, // 默认档：原版全压制
            multiband: true,
            carrier_hz: 0,
            tr_gain: original_defaults::TR_GAIN,
            bg_mix: original_defaults::BG_MIX,
            bgm_gate: 0.0,
        }
    }
}

impl DParams {
    /// ★从 EngineParams（预设应用后的值）推导 D 算法档位。
    ///
    /// 默认档 Xbox 均衡（punch_pct=100, music_mask=45）= 原版精确默认值：
    /// `tr_gain=5.0`、`bg_mix=0.12`。其余档按预设字段连续映射，用户切预设即切算法：
    /// - `punch_pct`（打击对比度 100=中性）→ tr_gain 瞬态放大倍数（越大越猛）；
    /// - `music_mask_pct`（BGM 压制 45=原版基准）→ bg_mix 背景封顶（越大压越狠）；
    /// - `multiband=false` → envelope 单带 + 固定载波（对应「D 包络饱满」）。
    pub fn from_engine(
        punch_pct: u32,
        music_mask_pct: u32,
        multiband: bool,
        bgm_gate: f32,
    ) -> Self {
        // punch_pct=100 → tr_gain=5.0；用平方缩放让"冲击档"明显更猛。
        let ratio = (punch_pct.min(200) as f32 / 100.0).max(0.1);
        let tr_gain = (original_defaults::TR_GAIN * ratio * ratio).clamp(0.5, 30.0);
        // music_mask=45 → bg_mix=0.12；压制越强 bg_mix 越小（背景封顶越低）。
        let mask = music_mask_pct.min(100) as f32;
        let bg_mix = (original_defaults::BG_MIX * (100.0 - mask) / 55.0).clamp(0.02, 0.40);
        Self {
            punch_pct: 100, // 强度旋钮由 c_upgrade 在 dsp 里覆盖
            background_suppress_pct: 100,
            multiband,
            carrier_hz: if !multiband { 34 } else { 0 },
            tr_gain,
            bg_mix,
            bgm_gate,
        }
    }
}

/// D 层一帧融合输出。
#[derive(Debug, Clone, Copy)]
pub struct DOut {
    pub active: bool,
    pub target_l: f32,
    pub target_r: f32,
    /// 本帧瞬态冲击强度（遥测）。
    pub punch: f32,
    /// 本帧背景层电平（遥测）。
    pub background: f32,
}

impl Default for DOut {
    fn default() -> Self {
        Self { active: false, target_l: 0.0, target_r: 0.0, punch: 0.0, background: 0.0 }
    }
}

/// 单带状态：包络 + 载波相位。
#[derive(Debug, Clone, Copy, Default)]
struct BandState {
    env: f32,
    phase: f32,
}

/// D 模式状态（引擎线程独占，定长零堆分配）。
pub struct DMode {
    rate: f32,
    bands: [BandState; D_BANDS],
    /// 背景包络（原版 bg_env）。
    bg_env: f32,
    /// 瞬态冲击平滑值（原版 a1+884 punch_env）。
    punch_env: f32,
    /// 闪避因子（原版 a1+892 duck，1=不闪避）。
    duck: f32,
    /// 上一帧输出（carrier_morph 平滑）。
    prev_l: f32,
    prev_r: f32,
    warmed: bool,
}

impl DMode {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            bands: [BandState::default(); D_BANDS],
            bg_env: 0.0,
            punch_env: 0.0,
            duck: 1.0,
            prev_l: 0.0,
            prev_r: 0.0,
            warmed: false,
        }
    }

    pub fn reset(&mut self) {
        self.bands = [BandState::default(); D_BANDS];
        self.bg_env = 0.0;
        self.punch_env = 0.0;
        self.duck = 1.0;
        self.prev_l = 0.0;
        self.prev_r = 0.0;
        self.warmed = false;
    }

    #[inline]
    fn hop_ms(&self) -> f32 {
        if self.rate > 0.0 { 512.0 * 1000.0 / self.rate } else { 10.7 }
    }

    /// one-pole 包络系数：`coef = exp(-1/(ms·fs/1000))`（原版 expf 精确式）。
    #[inline]
    fn env_coef(&self, ms: f32) -> f32 {
        if self.rate <= 0.0 || ms <= 0.0 { return 0.0; }
        (-1.0 / (ms * self.rate / 1000.0)).exp()
    }

    /// 一帧融合：输入 B 目标 + 本帧 7 频带 RMS（int16 尺度）。
    /// 忠实原版 layered 链：硬噪声门 → 背景封顶 → 瞬态放大 → 相位重置 → 包络载波。
    pub fn fuse(&mut self, tl: f32, tr: f32, band_rms: [f32; D_BANDS], p: &DParams) -> DOut {
        if p.punch_pct == 0 {
            return DOut { active: false, target_l: tl, target_r: tr, ..Default::default() };
        }
        if !tl.is_finite() || !tr.is_finite() || band_rms.iter().any(|v| !v.is_finite()) {
            return DOut { active: false, target_l: tl.max(0.0), target_r: tr.max(0.0), ..Default::default() };
        }

        let dt = self.hop_ms();
        let strength = (p.punch_pct.min(100) as f32 / 100.0).clamp(0.0, 1.0);
        let input_gain = original_defaults::INPUT_GAIN * strength;
        let supp = (p.background_suppress_pct.min(100) as f32 / 100.0).clamp(0.0, 1.0);

        // ── ① 硬噪声门（原版 v34）：(|L|+|R|)/2 <= noise_gate ? 0 : 1 ──
        let l_rms = band_rms.iter().take(D_BANDS / 2).sum::<f32>() / XSCALE;
        let r_rms = band_rms.iter().skip(D_BANDS / 2).sum::<f32>() / XSCALE;
        let avg = (l_rms + r_rms) * 0.5;
        let gate = if avg <= original_defaults::NOISE_GATE { 0.0 } else { 1.0 };

        // ── ② 背景包络（原版 bg_env, a1+836）+ 背景高通差值（瞬态源）──
        let a_bg = 1.0 - self.env_coef(original_defaults::SLOW_ENV_MS);
        self.bg_env += (avg * gate - self.bg_env) * a_bg;
        let bg_hp = (avg * gate - self.bg_env).max(0.0);

        // ── ③ 瞬态放大（原版 v59）：tr_gain · (bg_hp - tr_threshold) ──
        // tr_threshold 按本工程能量量纲缩放（原版归一化域 0.82，这里用相对 bg 的倍数）。
        let tr_thr = original_defaults::TR_THRESHOLD * self.bg_env.max(0.02);
        let tr_raw = (bg_hp - tr_thr).max(0.0) * p.tr_gain * input_gain;
        let a_atk = 1.0 - self.env_coef(original_defaults::RES_ATTACK_MS);
        let a_rel = 1.0 - self.env_coef(original_defaults::RES_RELEASE_MS);
        let a_p = if tr_raw > self.punch_env { a_atk } else { a_rel };
        self.punch_env += (tr_raw.min(original_defaults::PUNCH_LIMIT) - self.punch_env) * a_p;

        // ── ④ punch_phase_reset（原版 v59>0 清全部带状态）──
        if tr_raw > 0.0 && original_defaults::PUNCH_PHASE_RESET {
            for b in self.bands.iter_mut() {
                b.env = 0.0;
                b.phase = 0.0;
            }
        }

        // ── ⑤ 每带：包络 + 噪声门 + 相位载波 + L/R 权重 ──
        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        let mut bg_layer = 0.0f32;
        for i in 0..D_BANDS {
            let spec = D_BAND_TABLE[i];
            let band_gate = spec[3] / 100.0 * 0.35;
            let x = (band_rms[i] / XSCALE * input_gain * gate).abs();
            let a_e = if x > self.bands[i].env {
                1.0 - self.env_coef(spec[4].max(0.1))
            } else {
                1.0 - self.env_coef(spec[5].max(1.0))
            };
            let mut env = (1.0 - a_e) * x + a_e * self.bands[i].env;
            if env <= band_gate { env = 0.0; }
            self.bands[i].env = env;

            let hz = if p.carrier_hz > 0 { p.carrier_hz.min(200) as f32 } else { spec[2] };
            if self.rate > 0.0 {
                let mut phase = self.bands[i].phase + hz / self.rate;
                if phase >= 1.0 { phase -= 1.0; }
                self.bands[i].phase = phase;
                let wave = (phase * std::f32::consts::TAU).sin();
                // 帧级幅度调制：0.65+0.35·|sin|（马达只能给正电平）。
                let v = env * (spec[6] / 100.0) * (0.65 + 0.35 * wave.abs());
                out_l += v * (spec[7] / 100.0);
                out_r += v * (spec[8] / 100.0);
            } else {
                out_l += env * (spec[6] / 100.0) * (spec[7] / 100.0);
                out_r += env * (spec[6] / 100.0) * (spec[8] / 100.0);
            }
        }

        // ── ⑥ 背景封顶（原版 v73）：bg = fminf(bg_mix, bg_gain·bg_env) · duck ──
        // 这是"BGM 被屏蔽"的核心：背景层被死死压到 bg_mix（默认 12%）。
        // 非 multiband（envelope）时左右取单带，不按 7 带权重分。
        if !p.multiband {
            let mono = (out_l + out_r) * 0.5;
            out_l = mono;
            out_r = mono;
        }
        // 背景封顶阈值（原版 bg_mix=0.12）：背景层最多只能占这么多 → BGM 被屏蔽的核心。
        let bg_cap = p.bg_mix * supp;

        // ── ⑦ duck 闪避（原版 LABEL_32）：瞬态时背景进一步让位 ──
        let a_duck = 1.0 - (-dt / original_defaults::DUCK_MS).exp();
        let duck_target = 1.0 - original_defaults::DUCK * self.punch_env.min(1.0);
        self.duck += (duck_target - self.duck) * a_duck;

        // ── ⑧ 合成（原版 v127）：背景层封顶 + 瞬态层放大，两路取较大者 ──
        // 原版把信号分成"背景包络层"和"瞬态冲击层"：背景被 bg_mix 封顶（默认 12%），
        // 瞬态被 tr_gain 放大 5 倍；合成时冲击压过背景 → 听感上像 BGM 被分离。
        // 这里 7 带包络输出(out_l/out_r)是背景代理，punch_env 是瞬态层，
        // 背景按 bg_mix 封顶 + duck 闪避 + 可选 C 模式 BGM 门控。
        let bgm_mult = 1.0 - p.bgm_gate.clamp(0.0, 1.0) * 0.85 * supp;
        let denom = 1.2f32;
        let punch = self.punch_env;
        let bg_l = (out_l.min(bg_cap)) * self.duck * bgm_mult;
        let bg_r = (out_r.min(bg_cap)) * self.duck * bgm_mult;
        bg_layer = (bg_l + bg_r) * 0.5; // 遥测用
        let mut dl = (punch.max(bg_l) / denom).clamp(0.0, 1.0);
        let mut dr = (punch.max(bg_r) / denom).clamp(0.0, 1.0);

        // carrier_morph 帧级平滑（原版 carrier_morph_ms），避免冷启动跳变。
        if !self.warmed {
            self.prev_l = dl;
            self.prev_r = dr;
            self.warmed = true;
        }
        let a_morph = (-dt / original_defaults::CARRIER_MORPH_MS.max(1.0)).exp();
        dl = self.prev_l * a_morph + dl * (1.0 - a_morph);
        dr = self.prev_r * a_morph + dr * (1.0 - a_morph);
        self.prev_l = dl;
        self.prev_r = dr;

        // 增强层：取 B 与本层较大者，不削弱 B。
        let out_l = tl.max(dl);
        let out_r = tr.max(dr);
        DOut {
            active: true,
            target_l: out_l.clamp(0.0, 1.0),
            target_r: out_r.clamp(0.0, 1.0),
            punch,
            background: bg_layer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seven(v: f32) -> [f32; D_BANDS] { [v; D_BANDS] }

    #[test]
    fn preset_mapping_default_is_original_algorithm() {
        // Xbox 均衡（punch=100, music_mask=45, multiband=true）= 原版精确默认值。
        let p = DParams::from_engine(100, 45, true, 0.0);
        assert!((p.tr_gain - original_defaults::TR_GAIN).abs() < 1e-4,
                "默认档 tr_gain 应=原版 5.0, 实际 {}", p.tr_gain);
        assert!((p.bg_mix - original_defaults::BG_MIX).abs() < 1e-4,
                "默认档 bg_mix 应=原版 0.12, 实际 {}", p.bg_mix);
        assert!(p.multiband && p.carrier_hz == 0, "默认档走 7 带表内载波");
        assert_eq!(p.bgm_gate, 0.0, "默认档忠实原版，不用 C 模式 BGM 门控");
    }

    #[test]
    fn preset_mapping_distinguishes_variants() {
        // Xbox 冲击 punch=135 → 瞬态放大更强；music_mask=65 → 背景压更狠。
        let punchy = DParams::from_engine(135, 65, true, 0.0);
        let balanced = DParams::from_engine(100, 45, true, 0.0);
        let soft = DParams::from_engine(82, 80, true, 0.0);
        assert!(punchy.tr_gain > balanced.tr_gain, "冲击档瞬态放大应更强");
        assert!(punchy.bg_mix < balanced.bg_mix, "冲击档背景应压更狠");
        assert!(soft.tr_gain < balanced.tr_gain, "持久档瞬态应更柔和");
        // D 包络饱满（multiband=false）→ 固定载波。
        let envelope = DParams::from_engine(95, 50, false, 0.0);
        assert_eq!(envelope.carrier_hz, 34);
        assert!(!envelope.multiband);
    }

    #[test]
    fn original_defaults_match_exe_factory() {
        // sub_14005FD20 的 IEEE754 位模式解码值（×0.01 后）。
        assert_eq!(original_defaults::INPUT_GAIN, 1.28);
        assert_eq!(original_defaults::NOISE_GATE, 0.10);
        assert_eq!(original_defaults::BG_MIX, 0.12);
        assert_eq!(original_defaults::TR_GAIN, 5.00);
        assert_eq!(original_defaults::TR_THRESHOLD, 0.82);
        assert_eq!(original_defaults::DUCK, 0.91);
        assert_eq!(original_defaults::SLOW_ENV_MS, 950.0);
        assert!(!original_defaults::LAYERED, "默认走精简 7 带版");
        assert_eq!(D_BAND_TABLE[0], [35.0, 140.0, 65.0, 56.0, 8.0, 120.0, 14.0, 28.0, 28.0]);
        assert_eq!(D_BAND_TABLE[6], [5200.0, 9500.0, 65.0, 1.0, 0.22, 18.0, 100.0, 100.0, 100.0]);
    }

    #[test]
    fn d_mode_bypass_when_punch_zero() {
        let mut d = DMode::new(48000.0);
        let out = d.fuse(0.31, 0.42, seven(100.0), &DParams { punch_pct: 0, ..Default::default() });
        assert!(!out.active);
        assert_eq!(out.target_l, 0.31);
        assert_eq!(out.target_r, 0.42);
    }

    #[test]
    fn noise_gate_suppresses_quiet() {
        let mut d = DMode::new(48000.0);
        let p = DParams::default();
        let mut out = DOut::default();
        for _ in 0..30 { out = d.fuse(0.0, 0.0, seven(1.0), &p); }
        assert!(out.background < 0.01, "噪声门+背景封顶应压制安静段, {}", out.background);
        assert!(out.target_l < 0.05 && out.target_r < 0.05);
    }

    #[test]
    fn transient_amplified_and_phase_reset() {
        let mut d = DMode::new(48000.0);
        let p = DParams::default();
        for _ in 0..20 { let _ = d.fuse(0.0, 0.0, seven(4000.0), &p); }
        let before = d.bands[0].phase;
        // 突强 → bg_hp 超阈值 → 瞬态放大 + 相位重置。
        let out = d.fuse(0.0, 0.0, seven(30000.0), &p);
        assert!(out.punch > 0.0, "瞬态应被放大, {}", out.punch);
        let expected = D_BAND_TABLE[0][2] / 48000.0;
        assert!(d.bands[0].phase < expected * 2.0,
                "瞬态命中应重置相位: before={} after={}", before, d.bands[0].phase);
    }

    #[test]
    fn bg_cap_limits_background() {
        let mut d = DMode::new(48000.0);
        // 低 bg_mix = 压得更狠；高 bg_mix = 保留更多背景。
        let p_low = DParams { bg_mix: 0.02, ..Default::default() };
        let p_high = DParams { bg_mix: 0.30, ..Default::default() };
        let mut a = DMode::new(48000.0);
        let mut b = DMode::new(48000.0);
        let mut oa = DOut::default();
        let mut ob = DOut::default();
        for _ in 0..30 {
            oa = a.fuse(0.0, 0.0, seven(3000.0), &p_low);
            ob = b.fuse(0.0, 0.0, seven(3000.0), &p_high);
        }
        assert!(oa.background <= ob.background,
                "bg_mix 越小背景压得越狠: low={} high={}", oa.background, ob.background);
    }

    #[test]
    fn envelope_coefficient_matches_formula() {
        let d = DMode::new(48000.0);
        let expected = (-1.0f32 / (120.0f32 * 48000.0f32 / 1000.0f32)).exp();
        assert!((d.env_coef(120.0) - expected).abs() < 1e-6);
    }

    #[test]
    fn non_multiband_is_left_right_symmetric() {
        let mut d = DMode::new(48000.0);
        let bands = [800.0, 300.0, 2500.0, 1800.0, 900.0, 400.0, 600.0];
        let p = DParams { multiband: false, carrier_hz: 0, ..Default::default() };
        let out = d.fuse(0.0, 0.0, bands, &p);
        assert!(out.active);
        assert!((out.target_l - out.target_r).abs() < 1e-5, "非 multiband 应左右对称");
    }

    #[test]
    fn reset_clears_all_state() {
        let mut d = DMode::new(48000.0);
        let _ = d.fuse(0.2, 0.2, seven(5000.0), &DParams::default());
        d.reset();
        assert!(!d.warmed);
        assert!(d.bands.iter().all(|b| b.env == 0.0 && b.phase == 0.0));
        assert_eq!(d.bg_env, 0.0);
        assert_eq!(d.punch_env, 0.0);
        assert_eq!(d.duck, 1.0);
    }
}
