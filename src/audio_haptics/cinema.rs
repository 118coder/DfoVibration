//! 2026-12-30 E 影音。只估计触觉能量，不改扬声器信号。
//! 固定音频时间步长。一个复数 FFT 同时分析左右声道，保留各频点的方向。
//! 共同的中高频通常是对白，低频效果另取。偏置人声再用已有周期估计衰减。
//! 这只能估计声音的空间位置和周期，无法从混音中识别所有台词。

use super::dsp::{FrameOut, XSCALE, hann};
use super::mapping::{MODE_NORMAL, MODE_QUIET};
use super::separation::Separator;
use rustfft::{Fft, FftPlanner, num_complex::Complex};
use std::sync::Arc;

const N: usize = 1024;
const MAX_RATE: u32 = 24_000;
const MAX_STEP: usize = (MAX_RATE / 100) as usize;
const SCALE: f32 = 1.0 / (0.433_012_7 * N as f32);
const SIDE_SURROUND_GAIN: f32 = 0.88;
const BED_SURROUND_GAIN: f32 = std::f32::consts::FRAC_1_SQRT_2;
type Bin = Complex<f32>;

/// E 影音模式的三条独立频段轨道。增益在功率合成前应用，拖动滑杆后
/// 下一次分析窗直接读取新值，不需要重建 Cinema。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CinemaTrackGains {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
}

impl CinemaTrackGains {
    pub(super) const fn unity() -> Self {
        Self { low: 1., mid: 1., high: 1. }
    }

    pub(super) fn from_pct(low: u32, mid: u32, high: u32) -> Self {
        Self {
            low: low.min(200) as f32 / 100.,
            mid: mid.min(200) as f32 / 100.,
            high: high.min(200) as f32 / 100.,
        }
    }

    fn power(self) -> [f32; 3] {
        [self.low * self.low, self.mid * self.mid, self.high * self.high]
    }

}

impl Default for CinemaTrackGains {
    fn default() -> Self {
        Self::from_pct(
            crate::config::DEFAULT_CINEMA_LOW_GAIN_PCT,
            crate::config::DEFAULT_CINEMA_MID_GAIN_PCT,
            crate::config::DEFAULT_CINEMA_HIGH_GAIN_PCT,
        )
    }
}

/// 根据 WAVEFORMATEXTENSIBLE 的置位顺序只在打开设备时决定路由。
/// 未知布局保守地取前两路，不猜第 3/4 路是否为中置或 LFE。
enum Layout {
    Mono,
    Stereo,
    Surround {
        sides: Vec<(usize, usize, f32)>,
        lfe: Option<usize>,
    },
}
impl Layout {
    fn new(ch: usize, mask: u32) -> Self {
        if ch == 1 {
            return Self::Mono;
        }
        if ch == 2 || mask.count_ones() as usize != ch || mask & 3 != 3 {
            return Self::Stereo;
        }
        let mut sides = vec![];
        let mut lfe = None;
        for (i, bit) in (0..32).filter(|&b| mask & (1u32 << b) != 0).enumerate() {
            match bit {
                0 | 1 => sides.push((i, bit as usize, 1.)),
                3 => lfe = Some(i),
                // 5.1(side) 的 SL/SR 是杜比片中最主要的移动声道，保留更多侧向能量。
                9 => sides.push((i, 0, SIDE_SURROUND_GAIN)),
                10 => sides.push((i, 1, SIDE_SURROUND_GAIN)),
                4 | 6 | 12 | 15 => sides.push((i, 0, BED_SURROUND_GAIN)),
                5 | 7 | 14 | 17 => sides.push((i, 1, BED_SURROUND_GAIN)),
                // 前中置多为对白，其他无左右归属的声道也不参与定位。
                _ => {}
            }
        }
        Self::Surround { sides, lfe }
    }
    #[inline]
    fn read(&self, frame: &[f32]) -> ([f32; 2], f32) {
        match self {
            Self::Mono => ([frame[0]; 2], 0.),
            Self::Stereo => ([frame[0], frame[1]], 0.),
            Self::Surround { sides, lfe } => {
                let mut lr = [0.; 2];
                for &(i, side, weight) in sides {
                    lr[side] += weight * frame[i];
                }
                (lr, lfe.map_or(0., |i| frame[i]))
            }
        }
    }
}

/// 记录窗尾的极短冲击，防止 Hann 窗尾接近零、下一跳又静音时整次漏掉。
/// 使用未抽取的输入，纯中置的对白左右差为零。连续的声音交给频谱处理。
#[derive(Default)]
struct Impact {
    power: [f32; 2],
    side: f32,
    peak: f32,
    active_samples: usize,
}
impl Impact {
    #[inline]
    fn add(&mut self, [l, r]: [f32; 2]) {
        self.power[0] += l * l;
        self.power[1] += r * r;
        let d = (l - r).powi(2);
        self.side += d;
        self.peak = self.peak.max(d);
        self.active_samples += usize::from(d > 0.015_f32.powi(2));
    }
    fn estimate(&self, n: f32) -> [f32; 2] {
        let mean = self.side / n;
        if self.active_samples as f32 > n * 0.25
            || self.peak < 0.20_f32.powi(2)
            || mean > 0.18 * self.peak
        {
            return [0.; 2];
        }
        // 只给占优势的一侧补冲击。共同成分和持续语音不能靠这条支路放大。
        let diff = (self.power[0] - self.power[1]) / n;
        [
            diff.max(0.).min(mean) * 0.25,
            (-diff).max(0.).min(mean) * 0.25,
        ]
    }
}

pub(super) struct Cinema {
    layout: Layout,
    channels: usize,
    stride: usize,
    rate: f32,
    source_rate: usize,
    phase: usize,
    hop: usize,
    impact: Impact,
    pending: usize,
    sum: [f32; 2],
    lfe_power: f32,
    previous_sub: [f32; 2],
    active: bool,
    // 镜像环形缓冲使最新一窗及其末尾一跳都连续，无需挪动历史。
    history: [Vec<f32>; 2],
    cursor: usize,
    collected: usize,
    voice: Separator,
    speech_hold: f32,
    fft: Arc<dyn Fft<f32>>,
    spectrum: Vec<Bin>,
    scratch: Vec<Bin>,
    window: Vec<f32>,
    bins: Vec<f32>,
    last: FrameOut,
}

impl Cinema {
    pub(super) fn new(rate: u32, channels: usize, mask: u32) -> Self {
        // 分组均值抽取到 8–24 kHz，限制高采样率设备的每秒分析量。
        let source_rate = rate as usize;
        let stride = rate.div_ceil(MAX_RATE) as usize;
        let rate = rate as f32 / stride as f32;
        let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
        Self {
            layout: Layout::new(channels, mask),
            channels,
            stride,
            rate,
            source_rate,
            phase: source_rate % (stride * 100),
            hop: source_rate / (stride * 100),
            impact: Impact::default(),
            pending: 0,
            sum: [0.; 2],
            lfe_power: 0.,
            previous_sub: [0.; 2],
            active: false,
            history: std::array::from_fn(|_| vec![0.; 2 * N]),
            cursor: 0,
            collected: 0,
            voice: Separator::new(rate),
            speech_hold: 0.,
            scratch: vec![Bin::default(); fft.get_inplace_scratch_len()],
            spectrum: vec![Bin::default(); N],
            fft,
            window: (0..N).map(|i| hann(i, N)).collect(),
            bins: (0..N / 2).map(|i| i as f32 * rate / N as f32).collect(),
            last: FrameOut::default(),
        }
    }

    pub(super) fn reset(&mut self) {
        self.pending = 0;
        self.sum = [0.; 2];
        self.lfe_power = 0.;
        self.phase = self.source_rate % (self.stride * 100);
        self.hop = self.source_rate / (self.stride * 100);
        self.impact = Impact::default();
        self.collected = 0;
        self.active = false;
        self.clear_history();
    }

    fn clear_history(&mut self) {
        self.previous_sub = [0.; 2];
        self.cursor = 0;
        for channel in &mut self.history {
            channel.fill(0.);
        }
        self.voice = Separator::new(self.rate);
        self.speech_hold = 0.;
        self.last = FrameOut {
            mode: MODE_QUIET,
            ..Default::default()
        };
    }

    /// 整包有限性和对齐由 Packet::decode 保证。每个完整时间窗恰好回调一次。
    pub(super) fn push(
        &mut self,
        data: &[f32],
        threshold: u32,
        tracks: CinemaTrackGains,
        emit: &mut impl FnMut(f32, f32),
    ) -> (FrameOut, bool) {
        let mut signal = false;
        for frame in data.chunks_exact(self.channels) {
            let (lr, lfe) = self.layout.read(frame);
            let audible = lr[0].abs().max(lr[1].abs()).max(lfe.abs()) > 1e-5;
            signal |= audible;
            self.active |= audible;
            self.lfe_power += lfe * lfe;
            self.impact.add(lr);
            self.sum[0] += lr[0];
            self.sum[1] += lr[1];
            self.pending += 1;
            if self.pending < self.stride {
                continue;
            }
            for (channel, sum) in self.history.iter_mut().zip(self.sum) {
                let x = sum / self.stride as f32;
                channel[self.cursor] = x;
                channel[self.cursor + N] = x;
            }
            self.cursor = (self.cursor + 1) % N;
            self.pending = 0;
            self.sum = [0.; 2];
            self.collected += 1;
            if self.collected == self.hop {
                if self.active {
                    self.analyze(threshold, tracks);
                } else if self.last.mode != MODE_QUIET {
                    // 一整跳静音即停，不把上次的窗尾带进恢复后的第一个声音。
                    self.clear_history();
                }
                emit(self.last.level_l, self.last.level_r);
                // 整数相位跨包保留，44.1 kHz 交替使用 220/221 个抽取样本，静音也推进。
                let next = self.phase + self.source_rate;
                self.hop = next / (self.stride * 100);
                self.phase = next % (self.stride * 100);
                self.impact = Impact::default();
                self.active = false;
                self.collected = 0;
                self.lfe_power = 0.;
            }
        }
        (self.last.clone(), signal)
    }

    fn analyze(&mut self, threshold: u32, tracks: CinemaTrackGains) {
        let [l, r] = self
            .history
            .each_ref()
            .map(|x| &x[self.cursor..self.cursor + N]);
        // 只在差分信号上找偏置人声。用原声道判断会把同侧叠加的特效也压掉。
        // 方向仍由下方每个频点的双声道功率决定。
        let mut side_samples = [0.; MAX_STEP];
        for (i, s) in side_samples[..self.hop].iter_mut().enumerate() {
            let j = N - self.hop + i;
            *s = l[j] - r[j];
        }
        let split = self.voice.analyze(&side_samples[..self.hop]);
        // 延续偏置语音的抑制，避免音节之间反复起振。突发的新细节允许立即通过。
        self.speech_hold = (self.speech_hold * 0.88).max(1. - split.full);
        let residual = split.full.min(1. - self.speech_hold * (1. - split.impact));
        for (((z, &w), &a), &b) in self.spectrum.iter_mut().zip(&self.window).zip(l).zip(r) {
            *z = Bin::new(a * w, b * w);
        }
        self.fft
            .process_with_scratch(&mut self.spectrum, &mut self.scratch);
        let mut directional_low = [0.; 2];
        let mut directional_mid = [0.; 2];
        let mut directional_high = [0.; 2];
        let mut deep = [0.; 2];
        let mut body = [0.; 2];
        let mut upper = [0.; 2];
        for i in 1..N / 2 {
            let hz = self.bins[i];
            if hz < 18. {
                continue;
            }
            // X=L+iR，利用实序列的共轭对称性从同一变换中取回 L、R。
            let x = self.spectrum[i];
            let y = self.spectrum[N - i].conj();
            let a = (x + y) * 0.5;
            let b = Bin::new(x.im - y.im, y.re - x.re) * 0.5;
            let power = [a.norm_sqr(), b.norm_sqr()];
            let total = power[0] + power[1];
            if hz < 62. {
                for k in 0..2 {
                    deep[k] += power[k];
                }
                continue;
            }
            let background = if hz < 270. { &mut body } else { &mut upper };
            for k in 0..2 {
                background[k] += power[k];
            }
            let common = (a.re * b.re + a.im * b.im).max(0.);
            let side = (a - b).norm_sqr();
            // 很小的左右电平误差仍视作居中。绝不直接把 L-R 同时送给两侧。
            let contrast = ((side / (total + 1e-12) - 0.008) * 8.).clamp(0., 1.);
            let (directional, weight) = if hz < 250. {
                (&mut directional_low, 1.)
            } else if hz < 4500. {
                (&mut directional_mid, 0.56)
            } else {
                (&mut directional_high, 0.32)
            };
            for k in 0..2 {
                directional[k] += (power[k] - common).clamp(0., side) * contrast * weight;
            }
        }
        let count = (self.stride * self.hop) as f32;
        let lfe = self.lfe_power / count;
        let impact = self.impact.estimate(count);
        let [low_gain, mid_gain, high_gain] = tracks.power();
        let residual_power = (residual * SCALE).powi(2);
        let floor = threshold.min(1200) as f32 / XSCALE;
        let prev = [self.last.level_l, self.last.level_r];
        let levels: [f32; 2] = std::array::from_fn(|k| {
            // 强基音的窗泄漏不应使低男声变成轰鸣。独立 LFE 不吃此门控。
            let low = (deep[k] - 0.45 * body[k] - 0.02 * upper[k]).max(0.) * SCALE * SCALE;
            // 弱低频等待相邻一跳确认，滤掉辅音瞬间的谱泄漏。强冲击、环绕音效和 LFE 不等待。
            let sub = if low > 0.04_f32.powi(2) {
                low
            } else {
                low.min(self.previous_sub[k])
            };
            self.previous_sub[k] = low;
            let sub = if sub > (2. * floor).powi(2) { sub } else { 0. };
            // 低频轨包含深低频、方向性低频和独立 LFE。中高频各自保留独立
            // 功率，避免一个总增益把三条轨道重新混在一起。
            let low_energy = (sub + directional_low[k] * residual_power + lfe) * low_gain;
            let mid_energy = directional_mid[k] * residual_power * mid_gain;
            let high_energy = directional_high[k] * residual_power * high_gain;
            // 窗尾冲击没有独立频谱包，但当前窗的方向性频带仍能说明它属于
            // 哪条轨。这样把某条轨调到 0 时，短促音效也不会从冲击保底支路漏出。
            let mut impact_gain = (if directional_low[k] > 1e-10 { low_gain } else { 0. })
                .max(if directional_mid[k] > 1e-10 { mid_gain } else { 0. })
                .max(if directional_high[k] > 1e-10 { high_gain } else { 0. });
            if impact_gain == 0. {
                // 没有稳定频谱时，短促冲击按低/高两条效果轨保底。中频
                // 仍不会单独把没有频谱归属的对白冲击重新放大。
                impact_gain = low_gain.max(high_gain);
            }
            let energy = (low_energy + mid_energy + high_energy).max(impact[k] * impact_gain);
            let rms = energy.sqrt();
            let target = ((rms - floor).max(0.) / 0.22).min(1.).sqrt();
            let level = if target > prev[k] {
                prev[k] + 0.78 * (target - prev[k])
            } else {
                prev[k] * 0.58 + target * 0.42
            };
            if level < 0.025 { 0. } else { level }
        });
        self.last = FrameOut {
            level_l: levels[0],
            level_r: levels[1],
            prev_l: prev[0],
            prev_r: prev[1],
            threshold_eff: threshold as f32,
            mode: MODE_NORMAL,
            ..Default::default()
        };
    }
}

#[cfg(test)]
mod tests;
