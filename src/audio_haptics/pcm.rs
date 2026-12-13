//! 一个环回会话一对缓冲。WASAPI 写入字节，DSP 只在本 tick 借用归一化 PCM。
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SampleKind {
    F32,
    I16,
    I24Packed,
    I32,
}

pub(super) struct Packet {
    kind: SampleKind,
    frame_bytes: usize,
    pub bytes: VecDeque<u8>,
    decoded: Vec<f32>,
}

impl Packet {
    pub fn new(kind: SampleKind, rate: u32, channels: usize) -> Self {
        // 先留 20ms；遇到大包让容器扩容一次，以后沿用高水位。
        let size = match kind {
            SampleKind::I16 => 2,
            SampleKind::I24Packed => 3,
            _ => 4,
        };
        let samples = (rate as usize).div_ceil(50) * channels;
        Self {
            kind,
            frame_bytes: size * channels,
            bytes: VecDeque::with_capacity(samples * size),
            decoded: Vec::with_capacity(samples),
        }
    }

    /// 空包是 Some(&[])；None 表示声道/样本损坏，整包作废，不能先发布正确的前半包。
    pub fn decode(&mut self) -> Option<&[f32]> {
        let bytes = self.bytes.make_contiguous();
        let out = &mut self.decoded;
        out.clear();
        if self.frame_bytes == 0 || bytes.len() % self.frame_bytes != 0 {
            return None;
        }
        match self.kind {
            SampleKind::F32 => {
                for &c in bytes.as_chunks::<4>().0 {
                    let v = f32::from_le_bytes(c);
                    // 浮点混音可能稍过满幅，不削顶；拒绝离谱的幅度，避免功率溢出。
                    if !v.is_finite() || v.abs() > 64.0 {
                        out.clear();
                        return None;
                    }
                    out.push(v);
                }
            }
            SampleKind::I16 => out.extend(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&c| i16::from_le_bytes(c) as f32 / 32768.0),
            ),
            SampleKind::I24Packed => {
                out.extend(bytes.as_chunks::<3>().0.iter().map(|&[a, b, c]| {
                    // 把符号位放进 i32 的最高位，包含负满幅在内都和按 24 位符号扩展一致。
                    i32::from_le_bytes([0, a, b, c]) as f32 / 2_147_483_648.0
                }))
            }
            SampleKind::I32 => out.extend(
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&c| i32::from_le_bytes(c) as f32 / 2_147_483_648.0),
            ),
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_formats_and_over_full_scale_floats_decode_without_changing_storage() {
        for (kind, bytes, values) in [
            (
                SampleKind::F32,
                [(-0.5f32).to_le_bytes(), 1.02f32.to_le_bytes()].concat(),
                [-0.5, 1.02],
            ),
            (SampleKind::I16, vec![0, 128, 0, 64], [-1.0, 0.5]),
            (
                SampleKind::I24Packed,
                vec![0, 0, 128, 0, 0, 64],
                [-1.0, 0.5],
            ),
            (
                SampleKind::I32,
                vec![0, 0, 0, 128, 0, 0, 0, 64],
                [-1.0, 0.5],
            ),
        ] {
            let mut p = Packet::new(kind, 48_000, 2);
            let addr = p.decoded.as_ptr();
            let capacity = p.bytes.capacity();
            for _ in 0..100 {
                p.bytes.clear();
                p.bytes.extend(&bytes);
                assert_eq!(p.decode().unwrap(), values);
                assert_eq!(p.decoded.as_ptr(), addr);
                assert_eq!(p.bytes.capacity(), capacity);
            }
            p.bytes.clear();
            assert!(p.decode().unwrap().is_empty());
            p.bytes.push_back(0);
            assert!(p.decode().is_none());
        }
    }

    #[test]
    fn invalid_float_at_end_rejects_whole_packet_and_next_one_recovers() {
        let mut p = Packet::new(SampleKind::F32, 48_000, 1);
        for bad in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN, f32::MAX] {
            p.bytes.extend([0; 384 * 4]);
            p.bytes.extend(bad.to_le_bytes());
            assert!(p.decode().is_none());
            p.bytes.clear();
            p.bytes.extend(0.25f32.to_le_bytes());
            assert_eq!(p.decode().unwrap(), [0.25]);
            p.bytes.clear();
        }
    }
}
