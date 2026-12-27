//! 已核对的 PS5 / NS Pro 输入。只翻译稳定字段，不把时钟、IMU 或电量当按键。
//! 不调用 HID、不持久化：同一视图供激活、录键、运行时和语义映射使用。
use super::{DUALSENSE_EDGE, is_dualsense, is_switch_pro};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pad {
    pub buttons: u32, // bit 0 = usage 1
    pub dpad: u8,     // 0 中立，1..8 顺时针从上开始
    pub ls: u8,       // 左、右、上、下
    pub rs: u8,
    pub lt: bool,
    pub rt: bool,
    sony: bool,
}

fn hat(value: u8) -> u8 {
    if value < 8 { value + 1 } else { 0 }
}

// 两轴先统一为 0..255，Y 正方向朝下；与通用路径相同的 30% 半程死区。
fn stick(x: u8, y: u8) -> u8 {
    let axis = |v: u8| match v {
        0..=90 => 1,
        166..=255 => 2,
        _ => 0,
    };
    axis(x) | (axis(y) << 2)
}

fn switch_stick(b: &[u8]) -> u8 {
    // 两个 12 位小端数共用中间字节；取各自高 8 位。完整模式的 Y 正方向朝上。
    stick((b[0] >> 4) | (b[1] << 4), !b[2])
}

fn sony_offset(d: &[u8]) -> Option<usize> {
    match (d.first()?, d.len()) {
        (1, 64) => Some(8),      // USB
        (1, 10 | 78) => Some(5), // 蓝牙简报，Windows 可补齐至最长输入报告
        (0x31, 78) => Some(9),   // 蓝牙增强，公共块前多一字节
        _ => None,
    }
}

pub(crate) fn decode(vid: u16, pid: u16, d: &[u8]) -> Option<Pad> {
    if is_dualsense(vid, pid) {
        let b = sony_offset(d)?;
        let xy = if b == 9 { 2 } else { 1 };
        let triggers = if b == 5 { 8 } else { xy + 4 };
        let mask = if b == 5 {
            3
        } else if pid == DUALSENSE_EDGE {
            0xf7
        } else {
            7
        };
        let buttons =
            (d[b] >> 4) as u32 | ((d[b + 1] as u32) << 4) | (((d[b + 2] & mask) as u32) << 12);
        return Some(Pad {
            buttons,
            sony: true,
            dpad: hat(d[b] & 15),
            ls: stick(d[xy], d[xy + 1]),
            rs: stick(d[xy + 2], d[xy + 3]),
            lt: d[triggers] >= 128 || (d[triggers] == 0 && buttons & 0x40 != 0),
            rt: d[triggers + 1] >= 128 || (d[triggers + 1] == 0 && buttons & 0x80 != 0),
        });
    }
    if !is_switch_pro(vid, pid) || d.len() < 12 {
        return None;
    }
    // 统一为 3F 按钮次序：B A Y X L R ZL ZR / - + L3 R3 Home Capture。
    let (low, high, dpad, ls, rs) = match d[0] {
        0x3f => (
            d[1] | (d[2] & 0x80),
            d[2] & 0x3f,
            hat(d[3] & 15),
            stick(d[5], d[7]),
            stick(d[9], d[11]),
        ),
        0x30 | 0x31 => {
            let (r, m, l) = (d[3], d[4], d[5]);
            let low = ((r & 12) >> 2)
                | ((r & 3) << 2)
                | ((l & 0x40) >> 2)
                | ((r & 0x40) >> 1)
                | ((l & 0x80) >> 1)
                | (r & 0x80);
            let high = (m & 0x33) | ((m & 4) << 1) | ((m & 8) >> 1);
            let dpad = match l & 15 {
                2 => 1,
                6 => 2,
                4 => 3,
                5 => 4,
                1 => 5,
                9 => 6,
                8 => 7,
                10 => 8,
                _ => 0,
            };
            (
                low,
                high,
                dpad,
                switch_stick(&d[6..9]),
                switch_stick(&d[9..12]),
            )
        }
        _ => return None, // 0x21 子命令应答、0x81 握手等不是可映射的输入
    };
    Some(Pad {
        buttons: u16::from_le_bytes([low, high]) as u32,
        sony: false,
        dpad,
        ls,
        rs,
        lt: low & 0x40 != 0,
        rt: low & 0x80 != 0,
    })
}

pub(crate) const IDLE: [u8; 14] = [0; 14];

impl Pad {
    /// 稳定的相对按键位，沿用原 hash 的字节坐标。保留已有 PS 基线的按钮位置，
    /// 即使开启震动后简报切到 31，也不会换键。NS 左侧保留完整报告的第 5 字节。
    pub fn keys(self, saved: &[u8]) -> [u8; 14] {
        let mut keys = IDLE;
        if self.sony {
            let pos = sony_offset(saved).unwrap_or(8);
            keys[pos] = (self.buttons as u8) << 4;
            if self.dpad != 0 {
                keys[pos] |= (self.dpad - 1) ^ 8;
            }
            keys[pos + 1] = (self.buttons >> 4) as u8;
            keys[pos + 2] = (self.buttons >> 12) as u8;
            // 模拟量即使无对应数字位也能识别；压力变化不改变同一按键的 hash。
            if self.lt {
                keys[pos + 1] |= 4;
            }
            if self.rt {
                keys[pos + 1] |= 8;
            }
        } else {
            let low = self.buttons as u8;
            keys[5] = [0, 2, 6, 4, 5, 1, 9, 8, 10][self.dpad as usize]
                | ((low & 0x10) << 2)
                | ((low & 0x40) << 1);
            keys[6] = low & 0xaf;
            keys[7] = (self.buttons >> 8) as u8;
        }
        keys[12] = self.ls;
        keys[13] = self.rs;
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ds(d: &[u8]) -> Pad {
        decode(0x054c, 0x0ce6, d).unwrap()
    }
    fn ns(d: &[u8]) -> Pad {
        decode(0x057e, 0x2009, d).unwrap()
    }

    #[test]
    fn dualsense_described_usb_simple_bt_and_enhanced_bt_are_equivalent() {
        let mut usb = [0; 64];
        usb[..11].copy_from_slice(&[1, 126, 129, 132, 132, 0, 0, 75, 8, 0, 0]);
        let mut simple = [1, 125, 126, 131, 130, 8, 0, 0, 0, 0];
        let mut bt = [0; 78];
        bt[0] = 0x31;
        bt[2..12].copy_from_slice(&usb[1..11]);
        assert_eq!(ds(&usb).keys(&usb), IDLE);
        for n in 0..=255 {
            usb[7] = n;
            usb[11..].fill(n);
            bt[1] = n;
            bt[8] = n;
            bt[12..].fill(n);
            simple[7] = n & !3;
            for pad in [ds(&usb), ds(&bt), ds(&simple)] {
                assert_eq!(pad.keys(&usb), IDLE);
            }
        }
        for value in 0..=8 {
            usb[8] = value | 0x20;
            bt[9] = usb[8];
            simple[5] = usb[8];
            for pad in [ds(&usb), ds(&bt), ds(&simple)] {
                assert_eq!(pad.dpad, if value == 8 { 0 } else { value + 1 });
                assert_eq!(pad.buttons, 2);
                assert_eq!(pad.keys(&simple)[5], usb[8] ^ 8);
            }
        }
        usb[3] = 255;
        assert_eq!(ds(&usb).rs, 2);
        assert!(!ds(&usb).lt);
        usb[3] = 128;
        usb[5] = 255;
        assert!(ds(&usb).lt);
        assert_eq!(ds(&usb).rs, 0);
        simple[9] = 255;
        assert!(ds(&simple).rt);
        assert_eq!(ds(&simple).rs, 0);
        bt[5] = 0;
        assert_eq!(ds(&bt).rs, 4);
        assert!(!ds(&bt).rt);
        let mut padded = [0; 78];
        padded[..10].copy_from_slice(&simple);
        assert_eq!(ds(&padded), ds(&simple));
    }

    #[test]
    fn pro_controller_all_fourteen_buttons_and_eight_directions_survive_mode_change() {
        let mut simple = [0x3f, 0, 0, 8, 0, 128, 0, 128, 0, 128, 0, 128];
        let mut full = [0x30, 79, 0x81, 0, 0, 0, 0, 8, 128, 0, 8, 128, 0x70];
        assert_eq!(ns(&full).keys(&full), IDLE);
        let map = [
            (3, 4),
            (3, 8),
            (3, 1),
            (3, 2),
            (5, 64),
            (3, 64),
            (5, 128),
            (3, 128),
            (4, 1),
            (4, 2),
            (4, 8),
            (4, 4),
            (4, 16),
            (4, 32),
        ];
        let mut seen = std::collections::HashSet::new();
        for (i, (at, mask)) in map.into_iter().enumerate() {
            simple[1 + i / 8] = 1 << (i % 8);
            full[at] = mask;
            assert_eq!(ns(&simple), ns(&full));
            assert_eq!(ns(&full).buttons, 1 << i);
            assert!(seen.insert(ns(&full).keys(&simple)));
            full[at] = 0;
            simple[1 + i / 8] = 0;
        }
        for (i, m) in [2, 6, 4, 5, 1, 9, 8, 10, 0].into_iter().enumerate() {
            simple[3] = i as u8;
            full[5] = m;
            assert_eq!(ns(&simple), ns(&full));
            assert_eq!(ns(&full).keys(&simple)[5], m);
        }
        full[11] = 255;
        assert_eq!(ns(&full).rs, 4);
        assert!(!ns(&full).rt);
        simple[11] = 0;
        assert_eq!(ns(&simple).rs, 4);
        assert!(!ns(&simple).rt);
        full[1] = 0;
        full[2] = 0;
        full[12] = 0;
        assert_eq!(ns(&simple), ns(&full));
    }

    #[test]
    fn ignore_short_packets_replies_and_unrelated_devices() {
        for d in [&[0x21; 64][..], &[0x81; 64], &[0x3f; 11], &[0x30; 9], &[]] {
            assert!(decode(0x057e, 0x2009, d).is_none());
        }
        assert!(decode(0x054c, 0x0ce6, &[1; 9]).is_none());
        assert!(decode(0x054c, 0x0ce6, &[0x31; 64]).is_none());
        assert!(decode(0x045e, 0x2009, &[0x3f; 64]).is_none());
        assert!(decode(0x057e, 0x2006, &[0x30; 64]).is_none());
    }
}
