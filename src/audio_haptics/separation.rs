//! 可选的人声 / 音效能量分离。只传给震动映射，不重建或写回音频。
//!
//! 一个声道一份因果历史，B/C 取相邻 Hann 窗的中心 hop（无重复采样），
//! D 在重采样之后各看自己的 384 点。时间单位是样本，不依赖包长或墙钟。
//! 近 8 kHz 的预加重波形用归一化差分找周期；按该周期分别投影波形与
//! 高频细节。能被历史解释的类语音能量衰减，新出现的非周期分量保留。
//! 这不是语义识别：歌声、拟声和有谐波的乐器可能混淆。

const HISTORY: usize = 320; // 12 ms 比较窗 + 最长周期，在抽取后最高 12 kHz 下也够用
const MAX_HOP: usize = 512;
const FLOOR: f32 = 1e-10;

#[derive(Clone, Copy)]
pub(super) struct Residual {
    pub low: f32,
    pub detail: f32,
    pub full: f32,
    pub impact: f32,
}

impl Residual {
    const PASS: Self = Self {
        low: 1.0,
        detail: 1.0,
        full: 1.0,
        impact: 0.0,
    };
}

/// 仅实验 B/C 使用。长窗继续估计人声，短窗只报告前沿，不替换频谱、不等待下一包。
/// 能量和一阶差分同时观察，避免把低频元音或弱齿音当成宽带冲击。
pub(super) struct SpectralSplit {
    pub mask: Separator,
    width: usize,
    count: usize,
    prev: f32,
    energy: f32,
    edges: f32,
    background: f32,
    pending: f32,
}

impl SpectralSplit {
    pub fn new(rate: f32) -> Self {
        let mask = Separator::new(rate);
        Self {
            width: (mask.rate * 0.0025).round() as usize,
            mask,
            count: 0,
            prev: 0.0,
            energy: 0.0,
            edges: 0.0,
            background: 0.0,
            pending: 0.0,
        }
    }

    #[inline]
    pub fn push(&mut self, sample: f32) {
        self.energy += sample * sample;
        self.edges += (sample - self.prev).powi(2);
        self.prev = sample;
        self.count += 1;
        if self.count == self.width {
            self.finish_slice();
        }
    }

    fn finish_slice(&mut self) {
        let power = self.energy / self.width as f32;
        let bright = self.edges / self.width as f32 * (self.mask.rate / 48_000.0).powi(2);
        // 以最近的衰减峰为对照。稳态铺底即使很响也不反复补振。
        let novelty = rise(bright / (self.background + 0.0005), 1.8, 5.0);
        let gate =
            novelty * rise(bright, 0.0016, 0.010) * rise(bright / (power + FLOOR), 0.04, 0.16);
        // 对候选起振限幅：不超过短窗 RMS 的一半，也不能从低音量里放大出尖峰。
        let hit = 0.50 * power.min(2.0 * bright).sqrt() * gate;
        self.pending = self.pending.max(hit);
        self.background = bright.max(self.background * 0.78);
        self.count = 0;
        self.energy = 0.0;
        self.edges = 0.0;
    }

    pub fn take_hit(&mut self) -> f32 {
        std::mem::take(&mut self.pending)
    }
}

pub(super) struct Separator {
    stride: usize,
    rate: f32,
    analysis_rate: f32,
    // 均值抽取的余数必须跨 hop 留存（44.1kHz、512 点等并非整除）。
    sum: f32,
    count: usize,
    prev: f32,
    wave: [f32; HISTORY + MAX_HOP],
    edge: [f32; HISTORY + MAX_HOP],
    voice: f32,
    previous_bright: f32,
    previous_treble: f32,
    previous_lag: usize,
    new_detail: f32,
    pub last: Residual,
}

fn rise(x: f32, low: f32, high: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 独立累加，便于自动向量化。不在延迟搜索的内层分配、取模或做开方。
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sum = [0.0; 4];
    let (aa, ar) = a.as_chunks::<4>();
    let (bb, br) = b.as_chunks::<4>();
    for (x, y) in aa.iter().zip(bb) {
        for i in 0..4 {
            sum[i] += x[i] * y[i];
        }
    }
    sum.iter().sum::<f32>() + ar.iter().zip(br).map(|(x, y)| x * y).sum::<f32>()
}

/// 寻找 75..440 Hz 内的局部峰。2<x,y>/(||x||²+||y||²) 即 1 - 归一化差分。
/// 不把搜索区间的边界当峰，低频轰鸣的缓慢斜坡不是高音人声。
fn pitch(x: &[f32], rate: f32) -> (usize, f32) {
    let len = (rate * 0.012).round() as usize;
    let first = (rate / 440.0).floor() as usize;
    let last = (rate / 75.0).ceil() as usize;
    let end = x.len();
    let now = &x[end - len..];
    let energy = dot(now, now);
    if energy < FLOOR {
        return (first, 0.0);
    }
    let start = end - (first - 1);
    let mut prev_energy = dot(&x[start - len..start], &x[start - len..start]);
    let mut best = (first, 0.0);
    let (mut left, mut mid) = (0.0, 0.0);
    for lag in first - 1..=last + 1 {
        let j = end - lag;
        let right = 2.0 * dot(now, &x[j - len..j]) / (energy + prev_energy.max(0.0) + FLOOR);
        if lag > first && mid > left && mid >= right && mid > best.1 + 0.015 {
            best = (lag - 1, mid.min(1.0));
        }
        left = mid;
        mid = right;
        prev_energy += x[j - len - 1].powi(2) - x[j - 1].powi(2);
    }
    best
}

/// 最小二乘预测可解释的功率比例。只允许同相、有限增益的预测；
/// 比预测响得多的分量即使与人声同频也不全抹掉。
fn predictable(x: &[f32], n: usize, lag: usize) -> f32 {
    let now = &x[x.len() - n..];
    let old = &x[x.len() - n - lag..x.len() - lag];
    let cross = dot(now, old).max(0.0);
    let gain = (cross / (dot(old, old) + FLOOR)).min(1.6);
    (gain * cross / (dot(now, now) + FLOOR)).clamp(0.0, 1.0)
}

impl Separator {
    pub fn new(rate: f32) -> Self {
        let rate = if rate.is_finite() {
            rate.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        let stride = (rate / 8_000.0).round() as usize;
        Self {
            stride,
            rate,
            analysis_rate: rate / stride as f32,
            sum: 0.0,
            count: 0,
            prev: 0.0,
            wave: [0.0; HISTORY + MAX_HOP],
            edge: [0.0; HISTORY + MAX_HOP],
            voice: 0.0,
            previous_bright: 0.0,
            previous_treble: 0.0,
            previous_lag: 0,
            new_detail: 0.0,
            last: Residual::PASS,
        }
    }

    pub fn analyze(&mut self, samples: &[f32]) -> Residual {
        debug_assert!(samples.len() <= MAX_HOP);
        let mut power = 0.0;
        let mut bright = 0.0;
        let mut n = 0;
        let mut diff = 0.0;
        let mut curvature = 0.0;
        // ~1.25 ms 滑动均值，检查基音及低次谐波是否有支撑。两个高频提示音
        // 也可能凑出很完美的共同周期，不能仅据此当成对白。
        let width = (self.analysis_rate / 800.0).round() as usize;
        let mut base = self.wave[HISTORY - width..HISTORY].iter().sum::<f32>();
        let mut base_power = 0.0;
        for &s in samples {
            power += s * s;
            bright += (s - self.prev).powi(2);
            self.prev = s;
            self.sum += s;
            self.count += 1;
            if self.count == self.stride {
                let i = HISTORY + n;
                let x = self.sum / self.stride as f32;
                let y = self.wave[i - 1];
                self.wave[i] = x;
                base += x - self.wave[i - width];
                base_power += base * base;
                self.edge[i] = x - 0.78 * y;
                diff += (x - y).powi(2);
                curvature += (x - 2.0 * y + self.wave[i - 2]).powi(2);
                self.sum = 0.0;
                self.count = 0;
                n += 1;
            }
        }
        if n == 0 {
            return self.last;
        }
        if !power.is_finite() || !bright.is_finite() {
            *self = Self::new(self.rate);
            return self.last;
        }
        let end = HISTORY + n;
        let wave = &self.wave[..end];
        let edge = &self.edge[..end];
        let current = &wave[HISTORY..];
        let body = dot(current, current);
        let slope = diff / (body + FLOOR);
        // 单一正弦的二阶差分与一步差分之比近似相同。保护提示音/持续低音。
        let spread = (curvature / (diff + FLOOR) - slope).max(0.0);
        let mid = rise(slope * (self.analysis_rate / 8000.0).powi(2), 0.006, 0.033)
            * rise(spread, 0.003, 0.068);
        let (lag, clarity) = pitch(edge, self.analysis_rate);
        let tonal = predictable(wave, n, lag);
        let fine = predictable(edge, n, lag);
        // 原采样率的一阶差分保留抽取时会消失的高频。用相对能量和谱突变
        // 而非单一音量阈值，保住与元音同时出现的宽带破音、敲击和金属声。
        let treble = bright / (power + FLOOR) * (self.rate / 48_000.0).powi(2);
        let splash = rise(treble, 0.028, 0.105);
        let onset = rise(bright / (self.previous_bright + FLOOR), 1.4, 4.0);
        // 窄带新声可能很快“抢走”周期峰。先用上一音节的周期解释它，
        // 只保护声谱变亮、细节突增且旧音高预测不出的那部分，约两三帧释放。
        let dt = samples.len() as f32 / self.rate;
        let tilt = rise(treble / (self.previous_treble + 0.001), 1.15, 3.0);
        let novel = if self.voice > 0.1 && onset * tilt > 0.0 {
            1.0 - predictable(edge, n, self.previous_lag)
        } else {
            0.0
        };
        let detail =
            novel * onset * tilt * rise(treble, 0.005, 0.022) * rise(self.voice, 0.10, 0.65);
        self.new_detail = detail.max(self.new_detail * (-dt / 0.030).exp());
        self.previous_lag = lag;
        self.previous_treble = treble;
        self.previous_bright = bright;
        let burst = rise(treble, 0.035, 0.17) * onset;
        let confidence = rise(clarity, 0.40, 0.77);
        let support = base_power / ((width * width) as f32 * body + FLOOR);
        let shape = mid * rise(support, 0.006, 0.060) * (1.0 - splash);
        let history = self.voice * (-dt / 0.040).exp();
        self.voice = (shape * confidence).max(history);
        // 周期很弱时优先保留不确定的音效；新细节和旧周期不合拍就解除拖尾。
        let voiced =
            shape * confidence.max(history * rise(fine, 0.10, 0.55)) * (1.0 - self.new_detail);
        // 残余掩码只做衰减。预测差的频带保留更多，不能因某一带有人声整帧静音。
        let gain = |projected: f32| {
            let residual = 1.0 - voiced * (0.40 + 0.60 * projected);
            residual * residual
        };
        let impact = burst.max(self.last.impact * (-dt / 0.022).exp());
        self.last = Residual {
            low: gain(tonal),
            detail: gain(fine),
            full: gain(0.7 * tonal + 0.3 * fine),
            impact,
        };
        self.wave.copy_within(n..end, 0);
        self.edge.copy_within(n..end, 0);
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_bright_sound_is_not_a_sequence_of_hits() {
        for rate in [16_000., 44_100., 48_000., 96_000., 192_000.] {
            let mut split = SpectralSplit::new(rate);
            for i in 0..16 {
                for j in 0..split.width {
                    split.push(if j % 2 == 0 { 0.4 } else { -0.4 });
                }
                assert_eq!(split.take_hit() > 0.0, i == 0);
                assert_eq!(split.take_hit(), 0.0);
            }
        }
    }

    #[test]
    fn legal_sample_rates_silence_and_invalid_data_never_produce_invalid_masks() {
        for rate in [
            8000., 11999., 16000., 22050., 44100., 48000., 96000., 192000., 384000.,
        ] {
            let mut filter = Separator::new(rate);
            for i in 0..36 {
                let x = std::array::from_fn::<_, MAX_HOP, _>(|k| {
                    if i == 3 {
                        f32::NAN
                    } else if i > 4 {
                        ((i * MAX_HOP + k) as f32 * std::f32::consts::TAU * 173.0 / rate).sin()
                    } else {
                        0.0
                    }
                });
                let r = filter.analyze(&x);
                for g in [r.low, r.full, r.detail, r.impact] {
                    assert!((0.0..=1.0).contains(&g));
                }
            }
        }
    }
}
