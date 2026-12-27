//! Switch Pro: 只在第一次有震动请求时启用。握手仅在 HID 线程运行。
use super::report;
use hidapi::HidDevice;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ack {
    Usb,
    Vibration,
}

impl Ack {
    /// 普通输入、其他子命令和短包都不是本次应答。匹配的 NACK 立即失败。
    fn check(self, data: &[u8]) -> Option<bool> {
        match self {
            Self::Usb if data.starts_with(&[0x81, 2]) => Some(true),
            Self::Vibration if data.len() >= 15 && data[0] == 0x21 && data[14] == 0x48 => {
                Some(data[13] & 0x80 != 0)
            }
            _ => None,
        }
    }

    fn wait(self, device: &HidDevice, active: &impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_millis(250);
        let mut buf = [0; 64];
        while active() && Instant::now() < deadline {
            let Ok(n) = device.read_timeout(&mut buf, 10) else {
                return false;
            };
            if let Some(ok) = self.check(&buf[..n]) {
                return ok && active();
            }
        }
        false
    }
}

/// 使用默认波特率，不需要 80 03 和第二次握手。80 04 没有 ACK。
/// USB 设为不超时后，任何退出路径（含 NACK、取消、写失败）都恢复超时。
#[derive(Default)]
pub(super) struct Session {
    pub ready: bool,
    forced_usb: bool,
}

impl Session {
    pub fn enable(
        &mut self,
        device: &HidDevice,
        bluetooth: bool,
        active: impl Fn() -> bool,
    ) -> bool {
        if !bluetooth {
            if device.write(&[0x80, 2]).is_err() || !Ack::Usb.wait(device, &active) {
                return false;
            }
            self.forced_usb = true;
            if device.write(&[0x80, 4]).is_err() {
                return false;
            }
        }
        self.ready = active()
            && device.write(&report::ns_enable(0)).is_ok()
            && Ack::Vibration.wait(device, &active);
        self.ready
    }

    pub fn release(&mut self, device: &HidDevice) {
        if std::mem::take(&mut self.forced_usb) {
            let _ = device.write(&[0x80, 5]);
        }
        self.ready = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_ack_can_start_switch_rumble() {
        assert_eq!(Ack::Usb.check(&[0x81, 2]), Some(true));
        assert_eq!(Ack::Usb.check(&[0x81, 1]), None);
        let mut input = [0u8; 15];
        input[13..].copy_from_slice(&[0x80, 0x48]);
        assert_eq!(Ack::Vibration.check(&input), None);
        input[0] = 0x21;
        assert_eq!(Ack::Vibration.check(&input[..14]), None);
        assert_eq!(Ack::Vibration.check(&input), Some(true));
        input[13] = 0;
        assert_eq!(Ack::Vibration.check(&input), Some(false));
        input[14] = 0x03;
        assert_eq!(Ack::Vibration.check(&input), None);
    }
}
