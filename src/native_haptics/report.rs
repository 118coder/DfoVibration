//! ★R2.22 原生手柄震动报告构造 —— **纯逻辑**, 不碰 HID/系统, 便于离线单测。
//!
//! 算法层输出的是"Xbox 左右马达强度" (u16 0..=65535)。本模块只负责把它转译成
//! 各手柄的原生 HID 输出报告字节, **不改任何震动算法**。
//!
//! 参考 (均已实际访问):
//! - DualSense: LionSpacer/horizon `crates/horizon-dualsense/src/lib.rs` (MIT),
//!   字节布局源自 SDL `SDL_hidapi_ps5.c` 与 Linux `hid-playstation.c`。
//! - NS Pro: dekuNukem Nintendo_Switch_Reverse_Engineering `bluetooth_hid_notes.md`
//!   的 OUTPUT 0x10 (rumble only) + rumble data 编码。

/// Xbox u16 马达强度 (0..65535) → 手柄用的 0..255。
#[inline]
pub fn xbox_to_byte(v: u16) -> u8 {
    (v / 257) as u8 // 65535/257 = 255
}

/* ═══════════════ DualSense (PS5) ═══════════════ */

// ★R2.24: VID/PID 常量与身份判定统一由 pad_identity 提供 (唯一真相);
// 这里 re-export 保持 report::* 旧 API 不变, report 的字节级单测照常可用。
pub use crate::pad_identity::{DUALSENSE, DUALSENSE_EDGE, SONY, is_dualsense};

const DS_USB_REPORT_ID: u8 = 0x02;
const DS_BT_REPORT_ID: u8 = 0x31;
const DS_BT_TAG: u8 = 0x10;
const DS_BT_CRC_SEED: u8 = 0xa2;
const DS_COMMON_LEN: usize = 47;
const DS_BT_REPORT_LEN: usize = 78;

// 47 字节共用块内的偏移 (与 horizon-dualsense 一致)
const DS_FLAGS0: usize = 0;
const DS_FLAGS2: usize = 38;
const DS_MOTOR_RIGHT: usize = 2;
const DS_MOTOR_LEFT: usize = 3;
const DS_ATTENUATION: usize = 36;

const DS_FLAG0_COMPATIBLE_VIBRATION: u8 = 1 << 0;
const DS_FLAG0_HAPTICS_SELECT: u8 = 1 << 1;
const DS_FLAG1_ATTENUATION: u8 = 1 << 6;
const DS_FLAG2_VIBRATION_V2: u8 = 1 << 2;

/// 震动仿真模式: 新固件 V2 (更好) 与 legacy (所有固件可用, 老 emulate 约强 2 倍需减半)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vibration {
    Legacy,
    V2,
}

/// 由产品/固件版本决定仿真模式。固件版本来自 feature report 0x20 的 update version;
/// 读不到时用 Legacy (保守, 兼容性最好)。Edge 恒 V2。门槛取 SDL 的 0x0224。
pub fn ds_vibration(product: u16, update_version: Option<u16>) -> Vibration {
    if product == DUALSENSE_EDGE || update_version.is_some_and(|v| v >= 0x0224) {
        Vibration::V2
    } else {
        Vibration::Legacy
    }
}

/// 0x20 的 update version 在报告起点 +44，不能把硬件版本当成固件版本。
pub(super) fn ds_update_version(feature: &[u8]) -> Option<u16> {
    (feature.first() == Some(&0x20) && feature.len() >= 46)
        .then(|| u16::from_le_bytes([feature[44], feature[45]]))
}

/// 构造 DualSense 47 字节共用块。只设置震动相关字段, 其余保持 0 (不动灯条/扳机)。
/// `full_power=true` 时清除别的主机 (PS5) 遗留的马达衰减, 保证强度不被悄悄缩小。
pub fn ds_common(left: u8, right: u8, vib: Vibration, full_power: bool) -> [u8; DS_COMMON_LEN] {
    let mut c = [0u8; DS_COMMON_LEN];
    if left != 0 || right != 0 {
        // 经典马达 (不是音频驱动的 haptics)。每份报告都要带这两个 flag:
        // 不带时手柄结束 emulation 并把执行器交还音频 haptics (SDL 的行为)。
        c[DS_FLAGS0] |= DS_FLAG0_HAPTICS_SELECT;
        let (l, r) = match vib {
            Vibration::V2 => {
                c[DS_FLAGS2] |= DS_FLAG2_VIBRATION_V2;
                (left, right)
            }
            Vibration::Legacy => {
                c[DS_FLAGS0] |= DS_FLAG0_COMPATIBLE_VIBRATION;
                (left >> 1, right >> 1) // 老 emulate 约强一倍, SDL 减半
            }
        };
        c[DS_MOTOR_LEFT] = l;
        c[DS_MOTOR_RIGHT] = r;
    }
    if full_power {
        c[1] |= DS_FLAG1_ATTENUATION;
        c[DS_ATTENUATION] = 0;
    }
    c
}

/// USB 输出报告 0x02: [0x02][47 字节共用块] = 48 字节。
pub fn ds_usb(left: u8, right: u8, vib: Vibration, full_power: bool) -> [u8; 48] {
    let mut r = [0u8; 48];
    r[0] = DS_USB_REPORT_ID;
    r[1..].copy_from_slice(&ds_common(left, right, vib, full_power));
    r
}

/// 蓝牙输出报告 0x31: seq 高半字节 + tag + 47 字节块 + CRC32 = 78 字节。
pub fn ds_bluetooth(
    left: u8,
    right: u8,
    vib: Vibration,
    full_power: bool,
    seq: u8,
) -> [u8; DS_BT_REPORT_LEN] {
    let mut r = [0u8; DS_BT_REPORT_LEN];
    r[0] = DS_BT_REPORT_ID;
    r[1] = (seq & 0x0f) << 4;
    r[2] = DS_BT_TAG;
    r[3..3 + DS_COMMON_LEN].copy_from_slice(&ds_common(left, right, vib, full_power));
    let crc = bt_crc(&r[..DS_BT_REPORT_LEN - 4]);
    r[DS_BT_REPORT_LEN - 4..].copy_from_slice(&crc.to_le_bytes());
    r
}

/// 蓝牙报告末尾 CRC32: 以 0xA2 为种子, 覆盖 seed + 报告前 74 字节 (zlib 多项式)。
pub fn bt_crc(report: &[u8]) -> u32 {
    !report
        .iter()
        .fold(crc32_update(!0, DS_BT_CRC_SEED), |crc, b| crc32_update(crc, *b))
}

fn crc32_update(crc: u32, byte: u8) -> u32 {
    let mut crc = crc ^ u32::from(byte);
    for _ in 0..8 {
        crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
    }
    crc
}

/* ═══════════════ NS Pro (HD rumble) ═══════════════ */

pub use crate::pad_identity::{NINTENDO, SWITCH_PRO, is_switch_pro};

/// NS Pro 中性 rumble data: 320Hz 0.0f / 160Hz 0.0f (dekuNukem 原文)。
const NS_NEUTRAL: [u8; 4] = [0x00, 0x01, 0x40, 0x40];

/// 生成一侧的 4 字节 rumble data。
/// 采用固定频率 (低频 0x40≈160Hz)、只调幅度的稳妥方案 —— 不碰高频带,
/// 避免误用真实最大幅度损伤线性马达 (原文明确警告 safe max LF amp = 0x72)。
///
/// LF 幅度: 0x40 (静) .. 0x72 (约 1.0)。强度 0 时返回中性值。
fn ns_side(strength: u8) -> [u8; 4] {
    if strength == 0 {
        return NS_NEUTRAL;
    }
    let mut d = NS_NEUTRAL;
    // 0x40 + 0..0x32, 0x32 = 50 档, 0x72 为本实现的保守上限
    d[3] = 0x40 + ((strength as u32 * 0x32 / 255).min(0x32)) as u8;
    d
}

/// NS Pro: HID 报告头后直接接左右两组数据，序号仅低 4 位。
/// Windows hidapi 根据描述符补到对应传输的 OutputReportByteLength。
pub fn ns_rumble(left: u8, right: u8, seq: u8) -> [u8; 49] {
    let mut r = [0; 49];
    r[0] = 0x10;
    r[1] = seq & 15;
    r[2..6].copy_from_slice(&ns_side(left));
    r[6..10].copy_from_slice(&ns_side(right));
    r
}

/// 0x01 子命令与纯震动共享序号和两个中性块；不改输入模式、IMU 或灯。
pub(super) fn ns_enable(seq: u8) -> [u8; 49] {
    let mut r = ns_rumble(0, 0, seq);
    r[0] = 0x01;
    r[10..12].copy_from_slice(&[0x48, 1]);
    r
}

/* ═══════════════ Steam (Valve) ═══════════════
 * 来源: Linux 内核 drivers/hid/hid-steam.c (GPL) 的 steam_haptic_rumble(),
 *       字节布局已实际访问核对。本报告构造为纯数据, 不含 GPL 代码。
 * - 初代触控板: feature 0x8F；Deck: feature 0xEB (report_id=0)
 * - Steam Controller 2 / Ibex:          output report 0x80
 * 注意: Windows 上 Steam 客户端会独占 HID 接口, 打不开就静默降级, 不影响主路径。
 */

pub use crate::pad_identity::{
    is_steam, steam_style, STEAM_CONTROLLER, STEAM_CONTROLLER_IBEX,
    STEAM_CONTROLLER_IBEX_BLE, STEAM_CONTROLLER_NEREID, STEAM_CONTROLLER_PROTEUS,
    STEAM_CONTROLLER_WIRELESS, STEAM_DECK, SteamStyle, VALVE,
};

const STEAM_RUMBLE_CMD: u8 = 0xEB;
const STEAM_IBEX_REPORT_ID: u8 = 0x80;

/// 把 Xbox u16 左右强度 (0..65535) 缩放成内核驱动用的 strong/weak magnitude (0..65535)。
/// 线性直通 —— 算法层已经做过强度曲线, 这里不再二次处理。
#[inline]
fn steam_magnitude(v: u16) -> u16 {
    v
}

/// 初代 Steam Controller 是触控板脉冲，非 Deck 双马达。0x8F 的左侧编号为 1。
/// 每次最多 8 × 4ms，零值不触发；蓝牙使用单片首尾标志、去掉 USB 报告号。
pub(super) fn steam_pulse(left: bool, level: u16, bluetooth: bool) -> Option<[u8; 20]> {
    if level == 0 {
        return None;
    }
    let on = 1 + (level as u32 * 499 / 65535) as u16;
    let mut buf = [0; 20];
    let pos = if bluetooth {
        buf[..2].copy_from_slice(&[3, 0xc0]);
        2
    } else {
        1
    };
    let cmd = &mut buf[pos..];
    cmd[..3].copy_from_slice(&[0x8f, 8, left as u8]);
    cmd[3..5].copy_from_slice(&on.to_le_bytes());
    cmd[5..7].copy_from_slice(&(4000 - on).to_le_bytes());
    cmd[7] = 8;
    Some(buf)
}

/// Steam Deck feature report, 12 字节 (hidapi send_feature_report 格式):
/// [0]=0x00(report id) [1]=0xEB [2]=0x09(len) [3]=0x00 [4..6]=intensity
/// [6..8]=left [8..10]=right [10]=left_gain(2) [11]=right_gain(0)
/// 内核驱动实际传入 intensity=0, gain L=2/R=0, left=strong, right=weak。
pub fn steam_legacy_rumble(left: u16, right: u16) -> [u8; 12] {
    let l = steam_magnitude(left);
    let r = steam_magnitude(right);
    [
        0x00, // report id (非 Ibex 固定 0)
        STEAM_RUMBLE_CMD,
        0x09,
        0x00,
        0x00, // intensity lo
        0x00, // intensity hi
        (l & 0xff) as u8,
        (l >> 8) as u8,
        (r & 0xff) as u8,
        (r >> 8) as u8,
        0x02, // left_gain
        0x00, // right_gain
    ]
}

/// Ibex (Controller 2) output report, 10 字节 (hidapi write 格式):
/// [0]=0x80(report id) [1]=type(0) [2..4]=intensity [4..6]=left.speed [6]=left.gain(2)
/// [7..9]=right.speed [9]=right.gain(0)
pub fn steam_ibex_rumble(left: u16, right: u16) -> [u8; 10] {
    let l = steam_magnitude(left);
    let r = steam_magnitude(right);
    [
        STEAM_IBEX_REPORT_ID,
        0x00, // type
        0x00, // intensity lo
        0x00, // intensity hi
        (l & 0xff) as u8,
        (l >> 8) as u8,
        0x02, // left.gain
        (r & 0xff) as u8,
        (r >> 8) as u8,
        0x00, // right.gain
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xbox_u16_maps_full_range_to_byte() {
        assert_eq!(xbox_to_byte(0), 0);
        assert_eq!(xbox_to_byte(65535), 255);
        assert_eq!(xbox_to_byte(32768), 127);
    }

    #[test]
    fn ds_usb_report_layout() {
        let r = ds_usb(200, 100, Vibration::V2, true);
        assert_eq!(r[0], 0x02);
        assert_eq!(r[1] & DS_FLAG0_HAPTICS_SELECT, DS_FLAG0_HAPTICS_SELECT);
        assert_eq!(r[1 + DS_MOTOR_LEFT], 200, "V2 左马达不减半");
        assert_eq!(r[1 + DS_MOTOR_RIGHT], 100);
        assert_eq!(r[1 + DS_FLAGS2] & DS_FLAG2_VIBRATION_V2, DS_FLAG2_VIBRATION_V2);
        assert_eq!(r[1] & DS_FLAG0_COMPATIBLE_VIBRATION, 0, "V2 不带 legacy flag");
        assert_eq!(r[1 + 36], 0, "full_power 清衰减");
    }

    #[test]
    fn ds_legacy_halves_motors_and_sets_compatible_flag() {
        let r = ds_usb(200, 100, Vibration::Legacy, false);
        assert_eq!(r[1] & DS_FLAG0_COMPATIBLE_VIBRATION, DS_FLAG0_COMPATIBLE_VIBRATION);
        assert_eq!(r[1 + DS_MOTOR_LEFT], 100);
        assert_eq!(r[1 + DS_MOTOR_RIGHT], 50);
        assert_eq!(r[1 + DS_FLAGS2] & DS_FLAG2_VIBRATION_V2, 0);
    }

    #[test]
    fn ds_stop_clears_rumble_flags() {
        let r = ds_usb(0, 0, Vibration::V2, false);
        assert_eq!(r[1] & DS_FLAG0_HAPTICS_SELECT, 0, "零震动必须清 flag 交还 haptics");
        assert_eq!(r[1 + DS_MOTOR_LEFT], 0);
        assert_eq!(r[1 + DS_MOTOR_RIGHT], 0);
    }

    #[test]
    fn ds_bluetooth_crc_matches_zlib_seed() {
        let r = ds_bluetooth(128, 64, Vibration::V2, false, 3);
        assert_eq!(r[0], 0x31);
        assert_eq!(r[1], 0x30, "seq=3 → 高半字节");
        assert_eq!(r[2], 0x10);
        let crc = u32::from_le_bytes(r[74..78].try_into().unwrap());
        // zlib.crc32([0xA2] + r[..74])
        assert_eq!(crc, 0xa1cf_f317); // 独立用 Python zlib 计算，非同源自校验
    }

    #[test]
    fn ds_vibration_firmware_gate() {
        let mut info = [0; 64];
        info[44..46].copy_from_slice(&[0x24, 2]);
        assert_eq!(ds_update_version(&info), None);
        info[0] = 0x20;
        assert_eq!(ds_update_version(&info[..45]), None);
        assert_eq!(ds_update_version(&info), Some(0x0224));
        assert_eq!(ds_vibration(DUALSENSE, None), Vibration::Legacy);
        assert_eq!(ds_vibration(DUALSENSE, Some(0x0223)), Vibration::Legacy);
        assert_eq!(ds_vibration(DUALSENSE, Some(0x0224)), Vibration::V2);
        assert_eq!(ds_vibration(DUALSENSE_EDGE, None), Vibration::V2);
    }

    #[test]
    fn ns_neutral_and_rumble_amplitude() {
        // 固定协议样本，不以编码器自己的常量为预期值。
        assert_eq!(&ns_rumble(0, 0, 0)[..10], &[16, 0, 0, 1, 64, 64, 0, 1, 64, 64]);
        assert_eq!(&ns_rumble(255, 0, 17)[..10], &[16, 1, 0, 1, 64, 114, 0, 1, 64, 64]);
        assert_eq!(&ns_rumble(0, 255, 15)[..10], &[16, 15, 0, 1, 64, 64, 0, 1, 64, 114]);
        assert_eq!(&ns_enable(16)[..12], &[1, 0, 0, 1, 64, 64, 0, 1, 64, 64, 0x48, 1]);
        for n in 0..=255 {
            let p = ns_rumble(n, 255 - n, n);
            assert!(p[5] <= 0x72 && p[9] <= 0x72 && p[10..].iter().all(|v| *v == 0));
        }
    }

    #[test]
    fn steam_vid_pid_detection() {
        assert!(is_steam(VALVE, STEAM_CONTROLLER));
        assert!(is_steam(VALVE, STEAM_CONTROLLER_WIRELESS));
        assert!(is_steam(VALVE, STEAM_DECK));
        assert!(is_steam(VALVE, STEAM_CONTROLLER_IBEX));
        assert!(is_steam(VALVE, STEAM_CONTROLLER_IBEX_BLE));
        assert!(is_steam(VALVE, STEAM_CONTROLLER_PROTEUS));
        assert!(is_steam(VALVE, STEAM_CONTROLLER_NEREID));
        assert!(!is_steam(SONY, DUALSENSE), "PS5 不算 Steam");
        assert!(!is_steam(0x045e, 0x02ea), "Xbox 不算 Steam");
        assert_eq!(steam_style(STEAM_DECK), SteamStyle::Legacy);
        assert_eq!(steam_style(STEAM_CONTROLLER), SteamStyle::Pulse);
        assert_eq!(steam_style(STEAM_CONTROLLER_WIRELESS), SteamStyle::Pulse);
        assert_eq!(steam_style(STEAM_CONTROLLER_IBEX), SteamStyle::Ibex);
        assert_eq!(steam_style(STEAM_CONTROLLER_IBEX_BLE), SteamStyle::Ibex);
    }

    #[test]
    fn steam_controller_pulses_are_finite_and_use_the_correct_side_and_transport() {
        assert!(steam_pulse(true, 0, false).is_none());
        let left = steam_pulse(true, u16::MAX, false).unwrap();
        let right = steam_pulse(false, u16::MAX, true).unwrap();
        assert_eq!(&left[..11], &[0, 0x8f, 8, 1, 244, 1, 172, 13, 8, 0, 0]);
        assert_eq!(&right[..12], &[3, 0xc0, 0x8f, 8, 0, 244, 1, 172, 13, 8, 0, 0]);
    }

    #[test]
    fn steam_legacy_report_layout() {
        let r = steam_legacy_rumble(0x1234, 0x5678);
        assert_eq!(r[0], 0x00, "report id=0");
        assert_eq!(r[1], 0xEB);
        assert_eq!(r[2], 0x09, "payload len = 9");
        assert_eq!(r[3], 0x00);
        assert_eq!(&r[4..6], &[0, 0], "intensity 固定 0");
        assert_eq!(&r[6..8], &[0x34, 0x12], "left 小端");
        assert_eq!(&r[8..10], &[0x78, 0x56], "right 小端");
        assert_eq!(r[10], 0x02, "left_gain=2");
        assert_eq!(r[11], 0x00, "right_gain=0");
        // 停震: 左右都 0
        let stop = steam_legacy_rumble(0, 0);
        assert_eq!(&stop[6..10], &[0, 0, 0, 0]);
    }

    #[test]
    fn steam_ibex_report_layout() {
        let r = steam_ibex_rumble(0x1234, 0x5678);
        assert_eq!(r[0], 0x80);
        assert_eq!(r[1], 0x00, "type=0");
        assert_eq!(&r[2..4], &[0, 0], "intensity=0");
        assert_eq!(&r[4..6], &[0x34, 0x12], "left.speed 小端");
        assert_eq!(r[6], 0x02, "left.gain=2");
        assert_eq!(&r[7..9], &[0x78, 0x56], "right.speed 小端");
        assert_eq!(r[9], 0x00, "right.gain=0");
    }
}
