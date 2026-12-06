//! ★D 模式（仿飞智系音频算法 / HapticsRouter multiband）—— 结构完整的 multiband 复刻。
//!
//! # 来源与边界（重要，勿冒充"逐字节移植"）
//! 参考对象：HapticsRouter v2.5（Gitee `violetpr/HapticsRouter_manual`，仓库描述"仅文档"，
//! 无源码）。2026-12-06 用 REA 7.0.0 + IDA 9.4 headless 二次逆向其发行版 exe
//! （SHA256 `2adde753…`），逐函数导出 Hex-Rays 伪代码，证据见：
//!   `研究文档/HapticsRouter_飞智算法_完整逆向与复刻评估_REA_20261206.md`
//!
//! **实证拿到的（本模块严格照做）**：
//! - `haptic_mode`: none=0 / lowpass=1 / envelope=2 / multiband=3（`sub_140060170`）。
//! - multiband 7 频带**硬编码表** `unk_1402261C0`（exe .data VA 0x1402261C0，
//!   每带 9 float）：[low Hz, high Hz, 载波 Hz, 噪声门%, 包络参数, release ms,
//!   载波增益%, L 权重%, R 权重%]，63 个 float 从原始字节读出（见 `D_BAND_TABLE`）。
//! - biquad 系数公式 Q=1.4142（`sub_1400633E0`）、one-pole 包络
//!   `coef=exp(-1/(ms·fs/1000))`（`sub_140063550`/`sub_1400643B0`）。
//! - 每带处理（`sub_1400653B0`）：带通 → |x| → 包络（attack/release）→ 噪声门 →
//!   独立相位累加 `phase += carrierHz/fs` → `sin(phase·2π)·env·gain` → L/R 权重累加。
//! - layered 完整版（`sub_1400643B0`）额外有：input_gain、瞬态检测/限幅、
//!   punch_phase_reset（瞬态命中清零全部带状态）、duck 背景闪避、动态陷波/sharp gate。
//!
//! **拿不到的（保持项目默认并显式标注，不猜数值）**：
//! - 各 `mb.*`/`xbox.*`/`apex.*` 参数默认值是 exe **运行期填充**的全局变量，静态不可读。
//! - 逐样本 IIR 波形输出 vs 本项目**帧级 FFT RMS + 每帧一个马达电平**——输出模型不同，
//!   做不到逐字节等价。本模块用 FFT 频域能量替代逐样本带通（稳态下数学等价：Parseval），
//!   载波以帧级相位累加做幅度调制。这是**结构复刻**，不是波形复刻。
//!
//! # 设计约束（与 A/B/C 一致）
//! - D 关闭（`punch_pct==0` / 非有限输入）时 `fuse` 原样返回 B 目标，A/B/C 逐字节不变；
//! - 纯逻辑 + 定长状态，热路径零堆分配；引擎线程独占；
//! - 量纲：输入 int16 尺度 RMS（`XSCALE`），内部除以 XSCALE 还原到原算法的归一化域。

use crate::audio_haptics::dsp::XSCALE;

/// 原项目 7 频带硬编码表 `unk_1402261C0`（63 float，逐项从 exe .data 读出）。
/// 每带：[low, high, carrier_hz, gate%, env_param, release_ms, gain%, L%, R%]。
/// 注意带 0/1、带 5/6 频率重叠——原设计是**叠加强化层**（不是互斥划分），
/// 所以 DSP 按每带 [low,high] 独立聚合能量，不做互斥分桶。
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

/// D 层参数（复用 C 的三个用户旋钮 + 载波推导；0 = 整层旁路，无损回 B）。
#[derive(Debug, Clone, Copy)]
pub struct DParams {
    /// 冲击增强强度 % 0..=100（映射 mb.input_gain / tr_gain / gain_mb）。0 = 旁路。
    pub punch_pct: u32,
    /// 背景抑制 % 0..=100（映射 mb.bg_gain / bg_mix / duck）。
    pub background_suppress_pct: u32,
    /// 多频带融合开关（false = 退化为单带 envelope 包络，对应 haptic_mode=envelope）。
    pub multiband: bool,
    /// 固定频率正弦载波 Hz（HapticsRouter `env_sine_hz`；0 = 用每带表内载波）。
    /// >0 时覆盖 7 带表载波（用于「包络饱满」类预设）。
    pub carrier_hz: u32,
    /// ★BGM 门控强度 0..1（复用 C 模式 HPSS+REPET 背景分离；0=无 BGM，1=持续 BGM）。
    /// 原版 HapticsRouter 无此能力（README 明言 layered"效果可能不好"），
    /// 这里用本项目已有的真 BGM 分离来压制背景层，语义与 C 的 g_sus 一致。
    pub bgm_gate: f32,
}

impl Default for DParams {
    fn default() -> Self {
        Self {
            punch_pct: 70,
            background_suppress_pct: 55,
            multiband: true,
            carrier_hz: 0,
            bgm_gate: 0.0,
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

// ── layered 增强链的常量（默认值静态不可得，取项目合理值并标注；非 exe 原值）──
/// 瞬态门限（相对背景包络的倍数，对应 mb.tr_threshold 语义）。
const TRANSIENT_THRESHOLD: f32 = 1.32;
/// 瞬态扩张比（mb.tr_ratio 语义）。
const TRANSIENT_RATIO: f32 = 1.7;
/// 瞬态/冲击限幅（mb.punch_limit 语义，归一化域）。
const PUNCH_LIMIT: f32 = 0.95;
/// 输出总限幅（mb.limiter / rms_limit 语义）。
const OUTPUT_LIMIT: f32 = 1.0;
/// 背景闪避时间常数 ms（mb.duck_ms 语义）。
const DUCK_MS: f32 = 120.0;
/// 背景包络时间常数 ms（mb.slow_env_ms 语义）。
const SLOW_ENV_MS: f32 = 240.0;
/// 帧级 morph 平滑 ms（mb.carrier_morph_ms 语义；避免帧间跳变咔哒声）。
const MORPH_MS: f32 = 60.0;

/// 单带状态：包络 + 载波相位（对齐 `sub_1400653B0` 每带的 52 字节状态结构，
/// 帧级版只保留包络/相位，IIR 历史由 DSP 的 FFT 频域能量替代）。
#[derive(Debug, Clone, Copy, Default)]
struct BandState {
    env: f32,
    phase: f32,
}

/// D 模式状态（引擎线程独占；构造期定长，热路径零堆分配）。
pub struct DMode {
    rate: f32,
    bands: [BandState; D_BANDS],
    /// 慢包络（背景层，layered 的 bg_env）。
    slow_env: f32,
    /// 瞬态冲击包络（layered 的 tr/punch 平滑）。
    punch_env: f32,
    /// 背景闪避因子（layered 的 duck，0..1，1=不闪避）。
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
            slow_env: 0.0,
            punch_env: 0.0,
            duck: 1.0,
            prev_l: 0.0,
            prev_r: 0.0,
            warmed: false,
        }
    }

    pub fn reset(&mut self) {
        self.bands = [BandState::default(); D_BANDS];
        self.slow_env = 0.0;
        self.punch_env = 0.0;
        self.duck = 1.0;
        self.prev_l = 0.0;
        self.prev_r = 0.0;
        self.warmed = false;
    }

    #[inline]
    fn hop_ms(&self) -> f32 {
        if self.rate > 0.0 {
            512.0 * 1000.0 / self.rate
        } else {
            10.7
        }
    }

    /// one-pole 包络系数：`coef = exp(-1/(ms·fs/1000))`（原版 expf 精确式）。
    #[inline]
    fn env_coef(&self, ms: f32) -> f32 {
        if self.rate <= 0.0 || ms <= 0.0 {
            return 0.0;
        }
        (-1.0 / (ms * self.rate / 1000.0)).exp()
    }

    /// 一帧融合：输入 B 层目标 + 本帧 7 频带 RMS（int16 尺度，由 DSP 按带独立聚合）。
    /// `punch_pct==0` 或非有限输入时原样返回 B 目标（A/B/C 零改动保证）。
    pub fn fuse(&mut self, tl: f32, tr: f32, band_rms: [f32; D_BANDS], p: &DParams) -> DOut {
        if p.punch_pct == 0 {
            return DOut { active: false, target_l: tl, target_r: tr, ..Default::default() };
        }
        if !tl.is_finite() || !tr.is_finite() || band_rms.iter().any(|v| !v.is_finite()) {
            return DOut { active: false, target_l: tl.max(0.0), target_r: tr.max(0.0), ..Default::default() };
        }

        let dt = self.hop_ms();
        let strength = (p.punch_pct.min(100) as f32 / 100.0).clamp(0.0, 1.0);
        let bg_sup = (p.background_suppress_pct.min(100) as f32 / 100.0).clamp(0.0, 1.0);
        // 原版 input_gain / gain_mb：强度缩放进入每带能量。
        let input_gain = strength;

        // 背景层（layered bg_env）：用低频带能量粗估，exp 精确包络。
        let a_slow = 1.0 - self.env_coef(SLOW_ENV_MS);
        let low_energy = (band_rms[0] + band_rms[1]) * 0.5 / XSCALE;
        self.slow_env += (low_energy - self.slow_env) * a_slow;

        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        let mut bg_sum = 0.0f32;
        let mut tr_sum = 0.0f32;

        // 瞬态检测（layered）：本帧总能量相对慢包络的超出量。
        let total = band_rms.iter().sum::<f32>() / XSCALE;
        let excess = (total - self.slow_env * TRANSIENT_THRESHOLD).max(0.0) * TRANSIENT_RATIO;
        let a_punch_up = 1.0 - self.env_coef(28.0); // 快 attack
        let a_punch_dn = 1.0 - self.env_coef(180.0); // 慢 release
        let a_punch = if excess > self.punch_env { a_punch_up } else { a_punch_dn };
        self.punch_env += (excess.min(PUNCH_LIMIT) - self.punch_env) * a_punch;

        // ★punch_phase_reset（layered `sub_1400643B0` 实证）：瞬态命中时清零所有带状态，
        // 让正弦载波相位重新起振——这是"冲击感/一下一下"的关键。
        // 用**本帧原始 excess** 判断（不是平滑后的 punch_env）：28ms attack 单帧只推进
        // ~0.07%，若等平滑值会漏掉单帧瞬态。原版 layered 也是先用瞬时门限触发重置、
        // 再做输出平滑（sub_1400643B0 的 v59>0 → 清状态的分支）。
        if excess > 0.15 {
            for b in self.bands.iter_mut() {
                b.env = 0.0;
                b.phase = 0.0;
            }
        }

        for i in 0..D_BANDS {
            let spec = D_BAND_TABLE[i];
            let gate = spec[3] / 100.0 * 0.35; // 门限按本工程能量量纲缩放（见评估§6）
            let attack_param = spec[4].max(0.1);
            let release_ms = spec[5].max(1.0);
            let gain = spec[6] / 100.0;
            let wl = spec[7] / 100.0;
            let wr = spec[8] / 100.0;

            // 归一化到原算法量纲（int16 幅度 → -1..1 域，这里取绝对能量）。
            let x = (band_rms[i] / XSCALE * input_gain).abs();

            // one-pole 包络：attack/release 用表内参数，exp 精确系数（实证）。
            let coef = if x > self.bands[i].env {
                self.env_coef(attack_param)
            } else {
                self.env_coef(release_ms)
            };
            let mut env = (1.0 - coef) * x + coef * self.bands[i].env;
            // 噪声门（实证）：env <= gate → 0。
            if env <= gate {
                env = 0.0;
            }
            self.bands[i].env = env;

            // 独立相位累加载波（实证）：phase += carrierHz/fs；>=1 回绕；sin(phase·2π)·env·gain。
            let carrier_hz = if p.carrier_hz > 0 { p.carrier_hz.min(200) as f32 } else { spec[2] };
            if self.rate > 0.0 {
                let mut phase = self.bands[i].phase + carrier_hz / self.rate;
                if phase >= 1.0 { phase -= 1.0; }
                self.bands[i].phase = phase;
                let wave = (phase * std::f32::consts::TAU).sin();
                // 帧级幅度调制：用 sin 的绝对值做包络纹理（马达只能给正电平，
                // 逐样本正弦波形在 XInput 上无法表达，见模块头"波形复刻"边界）。
                let modulated = env * gain * (0.65 + 0.35 * wave.abs());
                out_l += modulated * wl;
                out_r += modulated * wr;
            } else {
                out_l += env * gain * wl;
                out_r += env * gain * wr;
            }

            bg_sum += env * gain;
            tr_sum += env * gain * wl.max(wr);
        }

        // 背景闪避 duck：瞬态强时压低背景（layered 语义）+ ★BGM 持续段压制。
        // BGM 门控来自 C 模式的 HPSS+REPET 真分离（原版 HapticsRouter 无此能力）：
        // gate→1 且持续时把背景压到 (1-bg_sup·BGM_DUCK)，冲击层保留 —— 这正是
        // 用户要的"屏蔽背景音乐、只留音效/人声冲击"。两个来源取较大者，不叠加过头。
        let a_duck = 1.0 - (-dt / DUCK_MS).exp();
        let transient_duck = 0.45 * self.punch_env.min(1.0);
        let bgm_duck = 0.85 * p.bgm_gate.clamp(0.0, 1.0);
        let duck_amount = transient_duck.max(bgm_duck);
        let duck_target = 1.0 - (bg_sup * duck_amount).min(0.92);
        self.duck += (duck_target - self.duck) * a_duck;

        // 非 multiband（=envelope）：左右取同一加权和，不按带分 L/R。
        if !p.multiband {
            let mono = (out_l + out_r) * 0.5;
            out_l = mono;
            out_r = mono;
        }

        // 叠加瞬态冲击层 + 背景闪避，归一到 0..1 马达电平。
        let denom = 1.2f32;
        let mut dl = ((out_l * self.duck + self.punch_env * 0.5) / denom).clamp(0.0, OUTPUT_LIMIT);
        let mut dr = ((out_r * self.duck + self.punch_env * 0.5) / denom).clamp(0.0, OUTPUT_LIMIT);
        let _ = tr_sum; // 遥测备用；当前 punch 用 punch_env 统一表达。

        // carrier_morph 平滑（帧级；避免冷启动跳变与帧间咔哒）。
        if !self.warmed {
            self.prev_l = dl;
            self.prev_r = dr;
            self.warmed = true;
        }
        let a_morph = (-dt / MORPH_MS).exp();
        dl = self.prev_l * a_morph + dl * (1.0 - a_morph);
        dr = self.prev_r * a_morph + dr * (1.0 - a_morph);
        self.prev_l = dl;
        self.prev_r = dr;

        // D 层是"增强层"：取 B 目标与本层目标的较大者，保证不削弱 B 的手感。
        let out_l = tl.max(dl);
        let out_r = tr.max(dr);

        DOut {
            active: true,
            target_l: out_l.clamp(0.0, OUTPUT_LIMIT),
            target_r: out_r.clamp(0.0, OUTPUT_LIMIT),
            punch: self.punch_env,
            background: bg_sum / denom,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seven(v: f32) -> [f32; D_BANDS] { [v; D_BANDS] }

    #[test]
    fn band_table_matches_reverse_engineered_values() {
        // exe .data VA 0x1402261C0 的真实 63 float（REA + PE 映射读出）。
        assert_eq!(D_BANDS, 7);
        assert_eq!(D_BAND_TABLE[0], [35.0, 140.0, 65.0, 56.0, 8.0, 120.0, 14.0, 28.0, 28.0]);
        assert_eq!(D_BAND_TABLE[6], [5200.0, 9500.0, 65.0, 1.0, 0.22, 18.0, 100.0, 100.0, 100.0]);
        // 带 0/1 与带 5/6 频率重叠 = 原设计的叠加强化层。
        assert!(D_BAND_TABLE[0][0] < D_BAND_TABLE[1][1] && D_BAND_TABLE[1][0] < D_BAND_TABLE[0][1]);
        assert!(D_BAND_TABLE[5][0] < D_BAND_TABLE[6][1] && D_BAND_TABLE[6][0] < D_BAND_TABLE[5][1]);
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
    fn d_mode_never_weakens_b() {
        let mut d = DMode::new(48000.0);
        // 低能量输入（低于门限）→ D 层不产生额外输出，但也不得削弱 B。
        let out = d.fuse(0.55, 0.60, seven(20.0), &DParams::default());
        assert!(out.active);
        assert!(out.target_l >= 0.55, "D 层不得削弱 B 左");
        assert!(out.target_r >= 0.60, "D 层不得削弱 B 右");
    }

    #[test]
    fn noise_gate_suppresses_below_threshold() {
        let mut d = DMode::new(48000.0);
        let p = DParams::default();
        // 极小能量喂多帧：所有带被门限压到 0，D 层输出应仅等于 B（无增强）。
        let mut out = DOut::default();
        for _ in 0..30 { out = d.fuse(0.0, 0.0, seven(1.0), &p); }
        assert!(out.background < 0.01, "噪声门应压制背景, 实际 {}", out.background);
        assert!(out.target_l < 0.01 && out.target_r < 0.01);
    }

    #[test]
    fn bgm_gate_suppresses_background_but_keeps_impact() {
        // 稳定中等能量（模拟持续 BGM）：门控=0 时背景正常输出，门控=1 时背景被压低。
        // 冲击层（punch_env）不应被 BGM 门控抹掉——否则技能音效也听不见了。
        let bands = seven(6000.0);
        let mut d_off = DMode::new(48000.0);
        let mut d_on = DMode::new(48000.0);
        let p_off = DParams { bgm_gate: 0.0, ..Default::default() };
        let p_on = DParams { bgm_gate: 1.0, ..Default::default() };
        let mut out_off = DOut::default();
        let mut out_on = DOut::default();
        for _ in 0..40 {
            out_off = d_off.fuse(0.0, 0.0, bands, &p_off);
            out_on = d_on.fuse(0.0, 0.0, bands, &p_on);
        }
        // 直接比 duck 背景闪避因子（输出里还混了不受 duck 影响的 punch 冲击项，
        // 用 target 比会把冲击的那部分算进来，引起误判）。
        assert!(d_on.duck < d_off.duck * 0.7,
                "BGM 门控应明显压低背景因子: on={} off={}", d_on.duck, d_off.duck);
        assert!(out_on.target_l < out_off.target_l,
                "BGM 门控应压低最终背景输出: on={} off={}", out_on.target_l, out_off.target_l);
        // 冲击仍在：瞬态瞬间两边都应有输出（punch 层不走 duck）。
        let spike = seven(30000.0);
        let hit_on = d_on.fuse(0.0, 0.0, spike, &p_on);
        assert!(hit_on.punch > out_on.punch, "BGM 门控不应抹掉冲击层");
    }

    #[test]
    fn envelope_coefficient_matches_formula() {
        let d = DMode::new(48000.0);
        // exp(-1/(ms·fs/1000))：120ms@48k → exp(-1/(120*48))
        let expected = (-1.0f32 / (120.0f32 * 48000.0f32 / 1000.0f32)).exp();
        assert!((d.env_coef(120.0) - expected).abs() < 1e-6);
    }

    #[test]
    fn non_multiband_is_left_right_symmetric() {
        let mut d = DMode::new(48000.0);
        let bands = [800.0, 300.0, 2500.0, 1800.0, 900.0, 400.0, 600.0];
        let p = DParams { punch_pct: 60, background_suppress_pct: 40, multiband: false, carrier_hz: 0, ..Default::default() };
        let out = d.fuse(0.0, 0.0, bands, &p);
        assert!(out.active);
        assert!((out.target_l - out.target_r).abs() < 1e-5, "非 multiband 应左右对称");
    }

    #[test]
    fn phase_reset_on_transient() {
        let mut d = DMode::new(48000.0);
        let p = DParams::default();
        // 先喂稳定信号积累相位与慢包络。
        for _ in 0..20 { let _ = d.fuse(0.0, 0.0, seven(2000.0), &p); }
        // 突加强瞬态：本帧 excess 触发相位重置（不依赖慢速平滑的 punch_env）。
        let _ = d.fuse(0.0, 0.0, seven(30000.0), &p);
        // 重置后相位从 0 起算 = 一个载波的相位步进（65Hz@48k ≈ 0.00135）。
        let expected_phase = D_BAND_TABLE[0][2] / 48000.0;
        assert!(d.bands[0].phase < expected_phase * 2.0,
                "瞬态命中应重置相位, 实际 {}", d.bands[0].phase);
        // punch_env 是平滑值，单帧只上升一点，但应 > 0。
        assert!(d.punch_env > 0.0, "瞬态应推进 punch_env");
    }

    #[test]
    fn reset_clears_all_state() {
        let mut d = DMode::new(48000.0);
        let _ = d.fuse(0.2, 0.2, seven(5000.0), &DParams::default());
        d.reset();
        assert!(!d.warmed);
        assert!(d.bands.iter().all(|b| b.env == 0.0 && b.phase == 0.0));
        assert_eq!(d.slow_env, 0.0);
        assert_eq!(d.punch_env, 0.0);
        assert_eq!(d.duck, 1.0);
    }
}
