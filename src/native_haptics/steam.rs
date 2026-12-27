//! Valve 复合设备：仅选择手柄接口，不修改键鼠模拟、配对或 Steam Input 设置。
use crate::pad_identity::*;
use hidapi::HidDevice;

pub(super) fn interface(pid: u16, mi: i32, page: u16, usage: u16) -> bool {
    // Windows 读不到 MI_ 时可能返回 -1 或 0。不能靠 VID/PID 选键鼠或底座触点。
    let vendor = page >= 0xff00;
    let missing = matches!(mi, -1 | 0) && vendor;
    if (page == 1 && !matches!(usage, 4 | 5 | 8))
        || (page == 0xff00 && usage == 2 && steam_style(pid) == SteamStyle::Ibex)
    {
        return false;
    }
    match pid {
        STEAM_CONTROLLER | STEAM_DECK => mi == 2 || missing,
        STEAM_CONTROLLER_WIRELESS => (1..=4).contains(&mi) || missing,
        STEAM_CONTROLLER_PROTEUS | STEAM_CONTROLLER_NEREID => (2..=5).contains(&mi) || missing,
        STEAM_CONTROLLER_IBEX | STEAM_CONTROLLER_IBEX_BLE => vendor || page == 1,
        _ => false,
    }
}

/// 接收器即使空槽也能成功打开和写入。查询连接状态，不盲选第一个槽。
pub(super) fn connected(pid: u16, device: &HidDevice) -> bool {
    let id = match pid {
        STEAM_CONTROLLER_WIRELESS => 0,
        STEAM_CONTROLLER_PROTEUS | STEAM_CONTROLLER_NEREID => 2,
        _ => return true,
    };
    let mut buf = [0; 65];
    if device.send_feature_report(&[id, 0xb4]).is_ok() {
        buf[0] = id;
        let length = if id == 0 { 65 } else { 64 };
        if let Ok(n) = device.get_feature_report(&mut buf[..length]) {
            if let [rid, 0xb4, 1..=255, state, ..] = &buf[..n.min(65)] {
                if *rid == id {
                    return *state == 2;
                }
            }
        }
    }
    // 部分接收器以异步输入报告答复查询，也可以由有效状态报告确认。
    for _ in 0..4 {
        let Ok(n) = device.read_timeout(&mut buf, 8) else {
            break;
        };
        match (id, &buf[..n]) {
            (0, [1, 0, 3, 1..=255, state, ..]) | (2, [0x46 | 0x79, state, ..]) => return *state == 2,
            (0, [1, 0, 1, ..]) | (2, [0x42 | 0x45 | 0x47, ..]) if n >= 16 => return true,
            (_, []) => break,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_receiver_has_its_own_slots_and_no_keyboard_or_pogo() {
        for mi in 0..=6 {
            assert_eq!(interface(0x1142, mi, 1, 5), (1..=4).contains(&mi));
            for pid in [0x1304, 0x1305] {
                assert_eq!(interface(pid, mi, 1, 5), (2..=5).contains(&mi));
                assert!(!interface(pid, mi, 0xff00, 2));
            }
            for pid in [0x1102, 0x1142, 0x1205, 0x1302, 0x1303, 0x1304, 0x1305] {
                for usage in [2, 6] {
                    assert!(!interface(pid, mi, 1, usage));
                }
            }
        }
        assert!(interface(0x1102, 2, 0xffff, 1));
        assert!(interface(0x1303, -1, 0xff00, 1));
    }
}
