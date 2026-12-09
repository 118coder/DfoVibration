//! 手柄身份识别 —— **纯数据层** (VID/PID 常量 + 判定函数), 零外部依赖。
//!
//! 为什么独立成模块 (★R2.24 DEBUG 解耦):
//! - 原来这些常量/判定函数住在 `native_haptics::report`, 导致 GUI 的手柄映射页
//!   为了"按 vid:pid 切换图形"而 `use crate::native_haptics::report`,
//!   表现层直接依赖了 HID 驱动层, 架构测试的 GUI 依赖白名单不得不为此开口子。
//! - 抽到这里后: GUI 与 native_haptics **都**只依赖这一层纯数据,
//!   两者之间不再有直接依赖; 且本模块不碰 hidapi / 系统 / 任何状态,
//!   可在任意 crate root (lib / main) 下编译, 不引入链接负担。
//!
//! 协议报告构造 (字节布局) 仍留在 `native_haptics::report`, 职责边界清晰:
//!   本模块回答"这是谁", report 回答"怎么给它发震动"。

/// Sony (PS5 DualSense)
pub const SONY: u16 = 0x054c;
pub const DUALSENSE: u16 = 0x0ce6;
pub const DUALSENSE_EDGE: u16 = 0x0df2;

/// Nintendo (Switch Pro)
pub const NINTENDO: u16 = 0x057e;
pub const SWITCH_PRO: u16 = 0x2009;

/// Valve (Steam 全系)
pub const VALVE: u16 = 0x28de;
pub const STEAM_CONTROLLER: u16 = 0x1102;
pub const STEAM_CONTROLLER_WIRELESS: u16 = 0x1142;
pub const STEAM_DECK: u16 = 0x1205;
pub const STEAM_CONTROLLER_IBEX: u16 = 0x1302;
pub const STEAM_CONTROLLER_IBEX_BLE: u16 = 0x1303;
pub const STEAM_CONTROLLER_PROTEUS: u16 = 0x1304;
pub const STEAM_CONTROLLER_NEREID: u16 = 0x1305;

/// 识别出的手柄家族 (与图形布局 / 震动报告风格一一对应)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadIdentity {
    /// 未识别 / Xbox 及兼容手柄 (走 XInput, 原生层不介入)
    Unknown,
    /// PS5 DualSense / DualSense Edge
    DualSense,
    /// Nintendo Switch Pro
    SwitchPro,
    /// Steam Controller 2015 / Steam Deck: feature report 0xEB
    SteamLegacy,
    /// Steam Controller 2 (Ibex 系): output report 0x80
    SteamIbex,
}

/// Steam 手柄的报告风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamStyle {
    Legacy,
    Ibex,
}

#[inline]
pub fn is_dualsense(vendor: u16, product: u16) -> bool {
    vendor == SONY && (product == DUALSENSE || product == DUALSENSE_EDGE)
}

#[inline]
pub fn is_switch_pro(vendor: u16, product: u16) -> bool {
    vendor == NINTENDO && product == SWITCH_PRO
}

#[inline]
pub fn is_steam(vendor: u16, product: u16) -> bool {
    vendor == VALVE
        && matches!(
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

#[inline]
pub fn steam_style(product: u16) -> SteamStyle {
    match product {
        STEAM_CONTROLLER_IBEX | STEAM_CONTROLLER_IBEX_BLE
        | STEAM_CONTROLLER_PROTEUS | STEAM_CONTROLLER_NEREID => SteamStyle::Ibex,
        _ => SteamStyle::Legacy,
    }
}

/// 统一的 vid:pid → 身份判定。GUI 图形切换与 HID 震动路由都调用它,
/// 保证"显示成什么手柄"和"按什么协议震动"永远一致。
pub fn detect(vendor: u16, product: u16) -> PadIdentity {
    if is_dualsense(vendor, product) {
        PadIdentity::DualSense
    } else if is_switch_pro(vendor, product) {
        PadIdentity::SwitchPro
    } else if is_steam(vendor, product) {
        if steam_style(product) == SteamStyle::Ibex {
            PadIdentity::SteamIbex
        } else {
            PadIdentity::SteamLegacy
        }
    } else {
        PadIdentity::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_supported_families() {
        assert_eq!(detect(SONY, DUALSENSE), PadIdentity::DualSense);
        assert_eq!(detect(SONY, DUALSENSE_EDGE), PadIdentity::DualSense);
        assert_eq!(detect(NINTENDO, SWITCH_PRO), PadIdentity::SwitchPro);
        assert_eq!(detect(VALVE, STEAM_DECK), PadIdentity::SteamLegacy);
        assert_eq!(detect(VALVE, STEAM_CONTROLLER), PadIdentity::SteamLegacy);
        assert_eq!(detect(VALVE, STEAM_CONTROLLER_IBEX), PadIdentity::SteamIbex);
        assert_eq!(detect(VALVE, STEAM_CONTROLLER_IBEX_BLE), PadIdentity::SteamIbex);
        assert_eq!(detect(VALVE, STEAM_CONTROLLER_PROTEUS), PadIdentity::SteamIbex);
        assert_eq!(detect(VALVE, STEAM_CONTROLLER_NEREID), PadIdentity::SteamIbex);
    }

    #[test]
    fn unknown_vendors_stay_unknown() {
        assert_eq!(detect(0x28de, 0x9999), PadIdentity::Unknown, "未知 Steam PID");
        assert_eq!(detect(0x045e, 0x02ea), PadIdentity::Unknown, "Xbox 手柄");
        assert_eq!(detect(SONY, 0x9999), PadIdentity::Unknown, "未知 Sony PID");
        assert!(!is_steam(SONY, DUALSENSE));
    }
}
