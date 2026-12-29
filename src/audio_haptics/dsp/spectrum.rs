//! A/B/C 频谱工作区与分带统计，提取自 dsp.rs 的 Spectrum 和 Analyzer::process（2026-12-30）。
//! 频带都是连续半开区间。采样率固定时只在调音后更新可变边界，逐帧保持升序 f32 累加。

use rustfft::{FftPlanner, num_complex::Complex};
use std::collections::VecDeque;

use super::c_mode::{CFrameInput, CMode, GROUP_HI_HZ, GROUP_LO_HZ, N_GROUPS};
use super::{BAND_EDGES, EngineParams, FFT_SIZE, NUM_BANDS, RMS_NORM, XSCALE, hann};

const HALF: usize = FFT_SIZE / 2;

pub(super) struct Levels {
    pub total: f32,
    pub bass: f32,
    pub high: f32,
    pub vocal: f32,
    /// 各带功率和开方，显示和 C 事件层复用，随后各按原来的分母归一化。
    pub display: [f32; NUM_BANDS],
}

pub(super) struct Spectrum {
    fft: std::sync::Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    frame: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    power: Vec<f32>,
    rate: f32,
    display_edges: [usize; NUM_BANDS + 1],
    high_end: usize,
    tuning: Option<([u32; 3], [usize; 3])>,
    group_edges: Option<[usize; N_GROUPS + 1]>,
}

/// 取第一个频率 >= hz 的 bin。沿用旧实现的运算顺序，避免取整改变正好落在边界的频点。
/// DC 和 Nyquist 始终不参与计算。空频段的两端自然落到同一个下标。
fn first_bin(rate: f32, hz: f32) -> usize {
    let (mut lo, mut hi) = (1, HALF);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if mid as f32 * rate / (FFT_SIZE as f32) < hz {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn energy(bins: &[f32]) -> f32 {
    bins.iter().fold(0.0, |sum, &x| sum + x)
}

impl Spectrum {
    pub(super) fn new(rate: f32) -> Self {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        Self {
            frame: vec![Complex::default(); FFT_SIZE],
            scratch: vec![Complex::default(); fft.get_inplace_scratch_len()],
            window: (0..FFT_SIZE).map(|i| hann(i, FFT_SIZE)).collect(),
            fft,
            power: vec![0.0; HALF],
            rate,
            display_edges: BAND_EDGES.map(|hz| first_bin(rate, hz)),
            high_end: first_bin(rate, 16_000.0),
            tuning: None,
            group_edges: None,
        }
    }

    fn cutoffs(&mut self, p: &EngineParams) -> [usize; 3] {
        let key = [p.bass_high_hz, p.vocal_low_hz, p.vocal_high_hz];
        if let Some((old, edges)) = self.tuning {
            if old == key {
                return edges;
            }
        }
        let bass_hi = p.bass_high_hz.clamp(20, 4000) as f32;
        let voc_lo = p.vocal_low_hz.clamp(20, 8000) as f32;
        let voc_hi = (p.vocal_high_hz as f32).clamp(voc_lo + 100.0, 16000.0);
        let edges = [bass_hi, voc_lo, voc_hi].map(|hz| first_bin(self.rate, hz));
        self.tuning = Some((key, edges));
        edges
    }

    fn group_power(&mut self) -> [f32; N_GROUPS] {
        let rate = self.rate;
        let edges = self.group_edges.get_or_insert_with(|| {
            std::array::from_fn(|g| {
                let hz = GROUP_LO_HZ * (GROUP_HI_HZ / GROUP_LO_HZ).powf(g as f32 / N_GROUPS as f32);
                first_bin(rate, hz)
            })
        });
        std::array::from_fn(|i| energy(&self.power[edges[i]..edges[i + 1]]))
    }

    /// 只读队列前 1024 点。即使窗横跨队尾，也直接写入 FFT 工作区，不移动其余待处理样本。
    fn transform(&mut self, input: &VecDeque<f32>) -> f32 {
        let (a, b) = input.as_slices();
        let n = a.len().min(FFT_SIZE);
        let mut sq = 0.0;
        for (start, raw) in [(0, &a[..n]), (n, &b[..FFT_SIZE - n])] {
            for ((z, &w), &s) in self.frame[start..]
                .iter_mut()
                .zip(&self.window[start..])
                .zip(raw)
            {
                sq += s * s;
                *z = Complex { re: s * w, im: 0.0 };
            }
        }
        self.fft
            .process_with_scratch(&mut self.frame, &mut self.scratch);
        (sq / FFT_SIZE as f32).sqrt() * XSCALE
    }

    pub(super) fn analyze(
        &mut self,
        input: &VecDeque<f32>,
        p: &EngineParams,
        c: Option<&mut CMode>,
        previous_mode: u8,
    ) -> Levels {
        let total = self.transform(input);
        let [bass_end, vocal_start, vocal_end] = self.cutoffs(p);
        // 只有 C 的平坦度和谐波分析读取整个半谱。A/B 无需计算 24 kHz 以上的功率。
        let limit = if c.is_some() {
            HALF
        } else {
            self.display_edges[NUM_BANDS]
        };
        for (dst, z) in self.power[1..limit].iter_mut().zip(&self.frame[1..limit]) {
            *dst = z.norm_sqr();
        }
        let edges = &self.display_edges;
        let levels = Levels {
            total,
            bass: energy(&self.power[1..bass_end]).sqrt() / RMS_NORM * XSCALE,
            high: energy(&self.power[bass_end..self.high_end]).sqrt() / RMS_NORM * XSCALE,
            vocal: energy(&self.power[vocal_start..vocal_end]).sqrt() / RMS_NORM * XSCALE,
            display: std::array::from_fn(|i| energy(&self.power[edges[i]..edges[i + 1]]).sqrt()),
        };
        if let Some(layer) = c {
            let groups = self.group_power();
            layer.push_frame(&CFrameInput {
                band_rms: levels.display.map(|x| x / RMS_NORM * XSCALE),
                group_power: &groups,
                power: &self.power,
                total_rms: total,
                vocal_rms: levels.vocal,
                mode_b: previous_mode,
            });
        }
        levels
    }
}

#[cfg(test)]
mod tests {
    use super::super::{band_of_bin, tests::default_params};
    use super::*;

    // 一整个环形队列，窗后还有未消费的样本。首段从 1 个点到不跨界均覆盖。
    fn input(first: usize) -> VecDeque<f32> {
        let mut samples = VecDeque::with_capacity(2 * FFT_SIZE);
        samples.extend((0..samples.capacity()).map(|i| ((i * 83 % 257) as f32 - 128.0) / 127.0));
        samples.rotate_right(first);
        assert_eq!(samples.as_slices().0.len(), first);
        samples
    }

    /// 沿用拆分前逐个频点判断的参考算法，对比各条后续算法实际读取的输入。
    #[test]
    fn ranges_and_wrapped_windows_match_binwise_reference() {
        for rate in [8_000.0, 44_100.0, 48_000.0, 96_000.0, 192_000.0, 384_000.0] {
            let mut fft = Spectrum::new(rate);
            let mut layer = CMode::new(rate);
            let mut p = default_params();
            let group_hz: [f32; N_GROUPS + 1] = std::array::from_fn(|g| {
                GROUP_LO_HZ * (GROUP_HI_HZ / GROUP_LO_HZ).powf(g as f32 / N_GROUPS as f32)
            });
            for (first, bass_hz, lo, hi) in [
                (1, 750, 600, 4200),
                (275, 750, 600, 4200),
                (512, 0, 0, 0),
                (1023, 1234, 8000, 400),
                (1024, 10000, 9000, 18000),
            ] {
                p.bass_high_hz = bass_hz;
                p.vocal_low_hz = lo;
                p.vocal_high_hz = hi;
                let samples = input(first);
                let mut sq = 0.0;
                let mut frame: Vec<_> = samples
                    .iter()
                    .take(FFT_SIZE)
                    .enumerate()
                    .map(|(i, &s)| {
                        sq += s * s;
                        Complex::new(s * hann(i, FFT_SIZE), 0.0)
                    })
                    .collect();
                fft.fft.process(&mut frame);
                let mut groups = [0.0; N_GROUPS];
                let mut display = [0.0; NUM_BANDS];
                let (mut bass, mut high, mut vocal) = (0.0, 0.0, 0.0);
                let voc_lo = lo.clamp(20, 8000) as f32;
                let voc_hi = (hi as f32).clamp(voc_lo + 100.0, 16000.0);
                for bin in 1..HALF {
                    let hz = bin as f32 * rate / FFT_SIZE as f32;
                    let m2 = frame[bin].norm_sqr();
                    if hz < bass_hz.clamp(20, 4000) as f32 {
                        bass += m2;
                    } else if hz < 16000.0 {
                        high += m2;
                    }
                    if hz >= voc_lo && hz < voc_hi {
                        vocal += m2;
                    }
                    if let Some(i) = band_of_bin(bin, rate, FFT_SIZE) {
                        display[i] += m2;
                    }
                    if let Some(i) = group_hz.windows(2).position(|w| hz >= w[0] && hz < w[1]) {
                        groups[i] += m2;
                    }
                }
                for c_on in [false, true] {
                    let got = fft.analyze(&samples, &p, c_on.then_some(&mut layer), 0);
                    assert_eq!(got.total, (sq / FFT_SIZE as f32).sqrt() * XSCALE);
                    assert_eq!(got.bass, bass.sqrt() / RMS_NORM * XSCALE);
                    assert_eq!(got.high, high.sqrt() / RMS_NORM * XSCALE);
                    assert_eq!(got.vocal, vocal.sqrt() / RMS_NORM * XSCALE);
                    assert_eq!(got.display, display.map(f32::sqrt));
                    if c_on {
                        assert_eq!(fft.group_power(), groups);
                        assert_eq!(fft.power[0], 0.0);
                        for bin in 1..HALF {
                            assert_eq!(fft.power[bin], frame[bin].norm_sqr());
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn high_rate_ab_skip_unused_bins_and_c_reuses_the_same_storage() {
        let mut fft = Spectrum::new(192_000.0);
        let power = fft.power.as_ptr();
        let samples = input(17);
        let p = default_params();
        fft.power[1..].fill(-1.0);
        fft.analyze(&samples, &p, None, 0);
        assert!(fft.group_edges.is_none());
        // 192 kHz 下 bin 128 即 24 kHz，A/B 只求 1..=127 的功率。
        assert!(fft.power[1..128].iter().all(|&x| x >= 0.0));
        assert!(fft.power[128..].iter().all(|&x| x == -1.0));
        fft.analyze(&samples, &p, Some(&mut CMode::new(192_000.0)), 0);
        assert!(fft.group_edges.is_some());
        assert!(fft.power.iter().all(|&x| x >= 0.0));
        assert_eq!(fft.power.as_ptr(), power);
    }
}
