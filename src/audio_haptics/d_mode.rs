//! ★D 模式 —— 原版 Xbox 音频震动路径的薄封装。
//!
//! 真正的逐句算法在 [`crate::audio_haptics::xbox_original`]（`sub_140074240` 直译）；
//! 本文件只负责：
//! - 把原始 PCM 按声道累计成 `48 * period_ms`（48kHz / 8ms = 384）样本块的线性 RMS；
//! - 每块调用一次 `XboxChannel::step(rms, rate=125Hz, &XboxParams)`；
//! - 按 `EngineParams` 的现有预设指纹选择 [`XboxProfile`]。
//!
//! 重要边界：
//! - D 不走 B/C 的频带/FFT/Smart/公共 gamma/公共 attack-release/deadzone；
//! - D 不做左右 max 合并，`finish_tick` 接收逐块回调并提交统一输出仲裁；
//! - `master/low/high` 是输出端用户倍率，在 `finish_tick` 只乘一次，不在本文件内乘；
//! - RMS 累加/除法/sqrt 使用 f32，和原版 caller 的 SSE float 运算顺序一致；
//! - 非 48kHz 输入按原版 `sub_14005BCE0` 的整数相位线性插值到 48kHz，始终每 384 样本一步；
//!   重采样已按汇编恢复并通过分包/块长测试，尚未对原版采集函数做机器码动态差分。

use super::separation::Separator;
use crate::audio_haptics::mapping::EngineParams;
use crate::audio_haptics::xbox_original::{XboxChannel, XboxParams};

/// 原版 Xbox 路径的更新周期（`xbox.period_ms` 默认 8ms）。
pub const D_PERIOD_MS: u32 = 8;
/// 原版控制环频率：1000 / period_ms。
pub const D_RATE_HZ: f32 = 1000.0 / D_PERIOD_MS as f32;

/// 现有七档预设的指纹标识。只读 `EngineParams`，不新增 serde/运行态字段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XboxProfile {
    /// Xbox 均衡：原版 `default.conf` 精确值（100/45/45/14, dual=true）。
    Balanced,
    /// Xbox 冲击：135/65/62/8。
    Impact,
    /// Xbox 持久：82/80/38/22。
    Sustain,
    /// D 低通柔和：70/60/35/20。
    Soft,
    /// D 包络饱满：95/50/25/30，dual=false。
    Full,
    /// D 多频厚重：120/70/58/12。
    Heavy,
    /// D 干净利落：115/75/68/6。
    Crisp,
    /// 旧通用预设/自定义：不命中任何 Xbox 变体，回落原版均衡。
    Custom,
}

/// 按 `EngineParams` 的现有预设字段匹配变体。
pub fn profile_for_engine(p: &EngineParams) -> XboxProfile {
    match p.d_profile_id {
        0 => return XboxProfile::Balanced,
        1 => return XboxProfile::Impact,
        2 => return XboxProfile::Sustain,
        3 => return XboxProfile::Soft,
        4 => return XboxProfile::Full,
        5 => return XboxProfile::Heavy,
        6 => return XboxProfile::Crisp,
        _ => {}
    }
    // 只为尚未迁移的旧配置保留指纹解析。
    match (
        p.punch_pct,
        p.music_mask_pct,
        p.attack_pct,
        p.release_pct,
        p.dual_motor,
    ) {
        (100, 45, 45, 14, true) => XboxProfile::Balanced,
        (135, 65, 62, 8, true) => XboxProfile::Impact,
        (82, 80, 38, 22, true) => XboxProfile::Sustain,
        (70, 60, 35, 20, true) => XboxProfile::Soft,
        (95, 50, 25, 30, false) => XboxProfile::Full,
        (120, 70, 58, 12, true) => XboxProfile::Heavy,
        (115, 75, 68, 6, true) => XboxProfile::Crisp,
        _ => XboxProfile::Custom,
    }
}

/// 预设指纹 → Xbox 参数。
///
/// 只有「Xbox 均衡」有逐项原版证据，严格返回 `XboxParams::default()`。
/// 其余六档是用户允许的产品变体（非原版等价），由固定 `XboxParams` 常量给出，
/// 不从旧 `mb.*`/载波参数推导；未命中指纹的旧通用预设回落原版均衡。
pub fn params_for_engine(p: &EngineParams) -> XboxParams {
    if p.d_profile_revision == 1 {
        return calibrated_params(profile_for_engine(p));
    }
    let d = XboxParams::default();
    match profile_for_engine(p) {
        XboxProfile::Balanced | XboxProfile::Custom => d,
        XboxProfile::Impact => XboxParams {
            gain: 1.65,
            gamma: 1.4,
            kick: 190,
            kick_ms: 8.0,
            release_ms: 16.0,
            background_protect: 0.25,
            ..d
        },
        XboxProfile::Sustain => XboxParams {
            gain: 1.2,
            kick: 140,
            max_output: 190,
            fatigue_protect: 0.50,
            background_protect: 0.30,
            ..d
        },
        XboxProfile::Soft => XboxParams {
            gain: 1.1,
            kick: 125,
            max_output: 170,
            attack_ms: 6.0,
            release_ms: 30.0,
            ..d
        },
        XboxProfile::Full => XboxParams {
            gain: 1.5,
            kick: 165,
            attack_ms: 6.0,
            release_ms: 45.0,
            ..d
        },
        XboxProfile::Heavy => XboxParams {
            gain: 1.65,
            kick: 190,
            max_output: 235,
            release_ms: 28.0,
            ..d
        },
        XboxProfile::Crisp => XboxParams {
            gain: 1.5,
            gamma: 1.4,
            kick: 180,
            kick_ms: 8.0,
            attack_ms: 2.0,
            release_ms: 12.0,
            background_protect: 0.30,
            ..d
        },
    }
}

/// 校准版仅在明确选择新版内置档时启用，旧配置 revision=0 保留原参数。
/// 证据：d_presets_20261207，固定音频/脉冲样本下测量最终倍率后的输出。
pub fn calibrated_params(profile: XboxProfile) -> XboxParams {
    let d = XboxParams::default();
    match profile {
        XboxProfile::Balanced | XboxProfile::Custom => d,
        XboxProfile::Impact => XboxParams {
            gain: 1.8, gamma: 1.15, release_ms: 16.0,
            kick: 230, kick_ms: 24.0, max_output: 240, ..d
        },
        XboxProfile::Sustain => XboxParams {
            gain: 1.15, kick: 130, fatigue_protect: 0.8,
            background_protect: 0.65, max_output: 185, ..d
        },
        XboxProfile::Soft => XboxParams {
            gain: 1.1, output_gate: 20, attack_ms: 32.0, release_ms: 50.0,
            kick: 0, transient_focus: 0.18, max_output: 150, ..d
        },
        XboxProfile::Full => XboxParams {
            output_gate: 25, attack_ms: 6.0, release_ms: 120.0,
            kick: 155, max_output: 215, ..d
        },
        XboxProfile::Heavy => XboxParams {
            gain: 1.65, gamma: 1.15, release_ms: 40.0,
            kick: 195, max_output: 210, ..d
        },
        XboxProfile::Crisp => XboxParams {
            gain: 1.65, deadzone: 0.12, output_gate: 75, gamma: 1.4,
            attack_ms: 2.0, release_ms: 8.0, kick_ms: 8.0,
            adaptive_floor: 0.35, transient_focus: 0.55,
            fatigue_protect: 0.45, background_protect: 0.65, max_output: 225, ..d
        },
    }
}

/// D 模式状态：左右各一条原版 `XboxChannel` + 8ms 块累计。
pub struct DMode {
    split: Option<Box<TestChannels>>,
    left: XboxChannel,
    right: XboxChannel,
    /// 原版 caller 是 SSE float：v345/v346 用 f32 逐次累加。
    sum_l: f32,
    sum_r: f32,
    count: u32,
    source_rate: u32,
    resample_phase: u64,
    previous: Option<(f32, f32)>,
    last_l: f32,
    last_r: f32,
}

// 只有勾选 D 实验开关时才保留逐声道 PCM 和周期历史。窗口严格对齐原版 step。
const BLOCK: usize = 48 * D_PERIOD_MS as usize;
struct TestChannels {
    samples: [[f32; BLOCK]; 2],
    filters: [Separator; 2],
}

impl TestChannels {
    fn new() -> Self {
        Self {
            samples: [[0.0; BLOCK]; 2],
            filters: std::array::from_fn(|_| Separator::new(48_000.0)),
        }
    }
}

impl DMode {
    pub fn new(sample_rate: f32) -> Self {
        Self::with_test(sample_rate, false)
    }

    pub(super) fn with_test(sample_rate: f32, test: bool) -> Self {
        let rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let source_rate = rate.round().max(1.0) as u32;
        Self {
            split: test.then(|| Box::new(TestChannels::new())),
            left: XboxChannel::default(),
            right: XboxChannel::default(),
            sum_l: 0.0,
            sum_r: 0.0,
            count: 0,
            source_rate,
            resample_phase: 0,
            previous: None,
            last_l: 0.0,
            last_r: 0.0,
        }
    }

    pub fn reset(&mut self) {
        if let Some(split) = &mut self.split {
            **split = TestChannels::new();
        }
        self.left.reset();
        self.right.reset();
        self.sum_l = 0.0;
        self.sum_r = 0.0;
        self.count = 0;
        self.resample_phase = 0;
        self.previous = None;
        self.last_l = 0.0;
        self.last_r = 0.0;
    }

    /// 当前最新输出（0..1）。不足一个完整 8ms 块时沿用上一块。
    pub fn last_output(&self) -> (f32, f32) {
        (self.last_l, self.last_r)
    }

    /// 丢弃尚未凑满 8ms 的部分块（切源/空包时避免旧 PCM 能量混入下一块）。
    pub fn clear_partial(&mut self) {
        self.sum_l = 0.0;
        self.sum_r = 0.0;
        self.count = 0;
    }

    /// 直接吃原始交错 PCM（归一化 f32，[-1,1]），累计满一个 8ms 块后 step。
    ///
    /// 兼容末值查询；生产输出使用 `push_pcm_with_callback` 保留每个窗口。
    pub fn push_pcm(
        &mut self,
        data: &[f32],
        channels: usize,
        p: &XboxParams,
    ) -> (f32, f32) {
        self.push_pcm_with_callback(data, channels, p, &mut |_, _| {})
    }

    /// ★逐块输出：每个完整窗口立即回调，包括连续相同值；残块不产生输出。
    pub fn push_pcm_with_callback<F: FnMut(f32, f32)>(
        &mut self,
        data: &[f32],
        channels: usize,
        p: &XboxParams,
        on_block: &mut F,
    ) -> (f32, f32) {
        if channels == 0 {
            return self.last_output();
        }
        // 发布前验证整个包，避免先发出正常前半包、随后才发现非有限采样。
        if data.chunks_exact(channels).any(|frame| {
            !frame[0].is_finite() || (channels >= 2 && !frame[1].is_finite())
        }) {
            self.reset();
            return (0.0, 0.0);
        }
        for frame in data.chunks_exact(channels) {
            let l = frame[0];
            let r = if channels >= 2 { frame[1] } else { frame[0] };
            if self.source_rate == 48_000 {
                self.push_48k(l, r, p, on_block);
            } else {
                // 原版 sub_14005BCE0：整数相位，余数除以目标率；首帧以自身初始化。
                self.resample_phase += 48_000;
                let (prev_l, prev_r) = self.previous.unwrap_or((l, r));
                while self.resample_phase >= self.source_rate as u64 {
                    self.resample_phase -= self.source_rate as u64;
                    let weight = 1.0 - self.resample_phase as f32 / 48_000.0;
                    self.push_48k(
                        prev_l + (l - prev_l) * weight,
                        prev_r + (r - prev_r) * weight,
                        p,
                        on_block,
                    );
                }
                self.previous = Some((l, r));
            }
        }
        self.last_output()
    }

    /// 空队列（无新 packet）：原版第一 tick 立即输出 0/0 一次，之后保持；
    /// 不 reset、不喂 0、不推进 core/partial 状态。正常 PCM 全零仍走 `push_pcm`。
    pub fn idle_output(&self) -> (f32, f32) {
        (0.0, 0.0)
    }

    fn push_48k<F: FnMut(f32, f32)>(
        &mut self, l: f32, r: f32, p: &XboxParams, on_block: &mut F,
    ) {
        if let Some(split) = &mut self.split {
            split.samples[0][self.count as usize] = l;
            split.samples[1][self.count as usize] = r;
        }
        self.sum_l += l * l;
        self.sum_r += r * r;
        self.count += 1;
        if self.count == 48 * D_PERIOD_MS {
            self.finish_block(p);
            on_block(self.last_l, self.last_r);
        }
    }

    fn finish_block(&mut self, p: &XboxParams) {
        if self.count == 0 {
            return;
        }
        let n = self.count as f32;
        let rms_l = (self.sum_l / n).sqrt();
        let rms_r = (self.sum_r / n).sqrt();
        self.clear_partial();
        if let Some(split) = &mut self.split {
            let l = split.filters[0].analyze(&split.samples[0]).full;
            let r = split.filters[1].analyze(&split.samples[1]).full;
            self.finish_block_with_rms(rms_l * l, rms_r * r, p);
        } else {
            self.finish_block_with_rms(rms_l, rms_r, p);
        }
    }

    fn finish_block_with_rms(&mut self, rms_l: f32, rms_r: f32, p: &XboxParams) {
        let l = self.left.step(rms_l, D_RATE_HZ, p);
        let r = self.right.step(rms_r, D_RATE_HZ, p);
        self.last_l = l as f32 / 255.0;
        self.last_r = r as f32 / 255.0;
    }
}
