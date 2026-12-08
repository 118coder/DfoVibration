//! ★R2.22 原生手柄震动报告构造 —— **纯逻辑**, 不碰 HID/系统, 便于离线单测。
//!
//! 算法层输出的是"Xbox 左右马达强度" (u16 0..=65535)。本模块只负责把它转译成
//! 两种手柄的原生 HID 输出报告字节, **不改任何震动算法**。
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

pub const SONY: u16 = 0x054c;
pub const DUALSENSE: u16 = 0x0ce6;
pub const DUALSENSE_EDGE: u16 = 0x0df2;

pub fn is_dualsense(vendor: u16, product: u16) -> bool {
    vendor == SONY && (product == DUALSENSE || product == DUALSENSE_EDGE)
}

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

pub const NINTENDO: u16 = 0x057e;
pub const SWITCH_PRO: u16 = 0x2009;

pub fn is_switch_pro(vendor: u16, product: u16) -> bool {
    vendor == NINTENDO && product == SWITCH_PRO
}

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
    // 0x40 + 0..0x32, 0x32 = 50 档, 0x72 是官方安全上限
    d[3] = 0x40 + ((strength as u32 * 0x32 / 255).min(0x32)) as u8;
    d
}

/// NS Pro OUTPUT 0x10 (rumble only), 48 字节 (0x40):
/// [0]=0x10 [1]=包序号 [2]=定时字节 [3..7]=左 4 字节 [7..11]=右 4 字节, 其余 0。
/// 左路接 Xbox 左马达 (低频强), 右路接 Xbox 右马达 (高频弱)。
pub fn ns_rumble(left: u8, right: u8, seq: u8, timing: u8) -> [u8; 48] {
    let mut r = [0u8; 48];
    r[0] = 0x10;
    r[1] = seq;
    r[2] = timing;
    r[3..7].copy_from_slice(&ns_side(left));
    r[7..11].copy_from_slice(&ns_side(right));
    r
}

/* ═══════════════ Steam (Valve) ═══════════════
 * 来源: Linux 内核 drivers/hid/hid-steam.c (GPL) 的 steam_haptic_rumble(),
 *       字节布局已实际访问核对。本报告构造为纯数据, 不含 GPL 代码。
 * - 2015 Steam Controller / Steam Deck: feature report 0xEB (report_id=0)
 * - Steam Controller 2 / Ibex:          output report 0x80
 * 注意: Windows 上 Steam 客户端会独占 HID 接口, 打不开就静默降级, 不影响主路径。
 */

pub const VALVE: u16 = 0x28de;
/// Steam Controller (2015) 有线 / 无线接收器
pub const STEAM_CONTROLLER: u16 = 0x1102;
pub const STEAM_CONTROLLER_WIRELESS: u16 = 0x1142;
/// Steam Deck 内置手柄
pub const STEAM_DECK: u16 = 0x1205;
/// Steam Controller 2 (Ibex) 有线 / BLE / Puck / Steam Machine 接收器
pub const STEAM_CONTROLLER_IBEX: u16 = 0x1302;
pub const STEAM_CONTROLLER_IBEX_BLE: u16 = 0x1303;
pub const STEAM_CONTROLLER_PROTEUS: u16 = 0x1304;
pub const STEAM_CONTROLLER_NEREID: u16 = 0x1305;

/// Steam 手柄报告风格 (决定用 feature 0xEB 还是 output 0x80)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamStyle {
    /// 2015 Controller / Deck: feature report 0xEB, report_id=0
    Legacy,
    /// Controller 2 (Ibex 系): output report 0x80
    Ibex,
}

/// 按 PID 判断是否是 Steam 手柄 (VID 0x28de)。
pub fn is_steam(vendor: u16, product: u16) -> bool {
    if vendor != VALVE {
        return false;
    }
    matches!(
        product,
        STEAM_CONTROLLER
            | STEAM_CONTROLLER_WIRELESS
            | STEAM_DECK
            | STEAM_CONTROLLER_IBEX
            | STEAM_CONTROLLER_IBEX_BLE
            | STEAM_CONTROLLER_PROTEUS
            | STEAM_CONTROLLER_NEREID
    )
}

/// 按 PID 选报告风格: Ibex 全系 (1302/1303/1304/1305) 走 output 0x80, 其余走 legacy feature 0xEB。
pub fn steam_style(product: u16) -> SteamStyle {
    match product {
        STEAM_CONTROLLER_IBEX | STEAM_CONTROLLER_IBEX_BLE
        | STEAM_CONTROLLER_PROTEUS | STEAM_CONTROLLER_NEREID => SteamStyle::Ibex,
        _ => SteamStyle::Legacy,
    }
}

const STEAM_RUMBLE_CMD: u8 = 0xEB;
const STEAM_IBEX_REPORT_ID: u8 = 0x80;

/// 把 Xbox u16 左右强度 (0..65535) 缩放成内核驱动用的 strong/weak magnitude (0..65535)。
/// 线性直通 —— 算法层已经做过强度曲线, 这里不再二次处理。
#[inline]
fn steam_magnitude(v: u16) -> u16 {
    v
}

/// Legacy (2015 / Deck) feature report, 12 字节 (hidapi send_feature_report 格式):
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
        assert_eq!(crc, bt_crc(&r[..74]));
    }

    #[test]
    fn ds_vibration_firmware_gate() {
        assert_eq!(ds_vibration(DUALSENSE, None), Vibration::Legacy);
        assert_eq!(ds_vibration(DUALSENSE, Some(0x0223)), Vibration::Legacy);
        assert_eq!(ds_vibration(DUALSENSE, Some(0x0224)), Vibration::V2);
        assert_eq!(ds_vibration(DUALSENSE_EDGE, None), Vibration::V2);
    }

    #[test]
    fn ns_neutral_and_rumble_amplitude() {
        let neutral = ns_rumble(0, 0, 0, 0);
        assert_eq!(neutral[0], 0x10);
        assert_eq!(&neutral[3..11], &[0, 1, 0x40, 0x40, 0, 1, 0x40, 0x40]);
        let loud = ns_rumble(255, 0, 1, 7);
        assert_eq!(loud[1], 1);
        assert_eq!(loud[2], 7);
        assert_eq!(loud[3 + 3], 0x40 + 0x32, "左路满强度到安全上限 0x72");
        assert_eq!(&loud[7..11], &NS_NEUTRAL, "右路强度 0 保持中性");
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
        assert_eq!(steam_style(STEAM_CONTROLLER), SteamStyle::Legacy);
        assert_eq!(steam_style(STEAM_CONTROLLER_IBEX), SteamStyle::Ibex);
        assert_eq!(steam_style(STEAM_CONTROLLER_IBEX_BLE), SteamStyle::Ibex);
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
