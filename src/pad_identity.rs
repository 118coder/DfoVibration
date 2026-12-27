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

/// 只用于界面名称。不能用品牌推断 XInput 槽位、扳机能力或写入协议。
pub mod brands;
pub(crate) mod input;

/// Sony (PS5 DualSense)
pub const SONY: u16 = 0x054c;
pub const DUALSENSE: u16 = 0x0ce6;
pub const DUALSENSE_EDGE: u16 = 0x0df2;

/// Nintendo (Switch Pro)
pub const NINTENDO: u16 = 0x057e;
pub const SWITCH_PRO: u16 = 0x2009;

/// 北通 (BETOP) —— 北通70 系列带力反馈扳机的手柄走 XInput, 但 HID 层可拿到真实 VID/PID。
/// `0x20BC` 是鲲鹏系列当前使用的 VID; `0x11C0` 是早期北通手柄的 VID, 一并识别。
pub const BETOP: u16 = 0x20bc;
pub const BETOP_LEGACY: u16 = 0x11c0;

/// 北通70 系列"带力反馈扳机"的 PID 清单。只有这些型号支持扳机阻力反馈,
/// 其余北通手柄(Vid 相同但 PID 不在表内)按普通 XInput 手柄处理。
pub const BETOP_FORCE_TRIGGER_PIDS: [u16; 16] = [
    0x512f, 0x5130, // KP70A 旗舰
    0x515f, 0x5160, // KP70B 智控旗舰
    0x516d, 0x516e, // KP70A1 午马限定
    0x5173, 0x5174, // KP70C 6D 升级
    0x518a, 0x518b, // KP70C1 异环联名·薄荷
    0x518c, 0x518d, // KP70C2 异环联名·安魂曲
    0x519b, 0x519c, // KP70C3 异环联名·娜娜莉
    0x519d, 0x519e, // KP70C4 异环联名·小吱
];

/// 北通"原生扳机震动 / 线性震动"型号 PID（鲲鹏20/40/50 + 盘古 + KP40E 精英版）。
/// 这些手柄支持扳机震动（区别于 KP70 的"力反馈扳机"）——扳机震动页据此识别。
pub const BETOP_LINEAR_TRIGGER_PIDS: [u16; 28] = [
    // 共享扳机的线性震动型号
    0x5158, 0x5159, 0x5169, 0x516f, 0x5170, 0x5150, 0x5154, 0x5164,
    0x5155, 0x5165, 0x515b, 0x515c, 0x515d, 0x515e, 0x516a, 0x519a,
    0x5163, 0x5153, 0x5166, 0x5196, 0x5151, 0x5161, 0x5152, 0x5162,
    0x5177, 0x5197,
    // KP40E 精英版（线性效果）
    0x5194, 0x5195,
];

/// 北通手柄的扳机能力等级。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BetopTriggerCapability {
    /// 非北通 / 不支持扳机震动
    None,
    /// 原生扳机震动（线性/共享扳机）——KP20/40/50、盘古等
    LinearTrigger,
    /// 力反馈扳机（阻力）——KP70 全系
    ForceTrigger,
}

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
    /// Steam Controller 2015 / Steam Deck: 同组界面，分别用 0x8F / 0xEB
    SteamLegacy,
    /// Steam Controller 2 (Ibex 系): output report 0x80
    SteamIbex,
}

/// Steam 手柄的报告风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamStyle {
    Pulse, // 初代触控板，非双马达
    Legacy, // Deck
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

/// 是不是北通手柄 (新旧两种 VID 都算)。
#[inline]
pub fn is_betop(vendor: u16) -> bool {
    vendor == BETOP || vendor == BETOP_LEGACY
}

/// 是不是带力反馈扳机的北通70 型号。必须 VID 是北通且 PID 在力反馈清单里。
#[inline]
pub fn is_betop_force_trigger(vendor: u16, product: u16) -> bool {
    is_betop(vendor) && BETOP_FORCE_TRIGGER_PIDS.contains(&product)
}

/// 是不是支持原生扳机震动（线性/共享扳机）的北通型号。
#[inline]
pub fn is_betop_linear_trigger(vendor: u16, product: u16) -> bool {
    is_betop(vendor) && BETOP_LINEAR_TRIGGER_PIDS.contains(&product)
}

/// 北通手柄的扳机能力判定：力反馈优先于线性震动（KP70 也有扳机但走力反馈路线）。
#[inline]
pub fn betop_trigger_capability(vendor: u16, product: u16) -> BetopTriggerCapability {
    if !is_betop(vendor) {
        return BetopTriggerCapability::None;
    }
    if BETOP_FORCE_TRIGGER_PIDS.contains(&product) {
        BetopTriggerCapability::ForceTrigger
    } else if BETOP_LINEAR_TRIGGER_PIDS.contains(&product) {
        BetopTriggerCapability::LinearTrigger
    } else {
        BetopTriggerCapability::None
    }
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
        STEAM_CONTROLLER | STEAM_CONTROLLER_WIRELESS => SteamStyle::Pulse,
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
    fn detects_betop_force_trigger_pids() {
        // 16 个力反馈型号全部识别; 同厂但不在清单里的 PID 不算力反馈扳机。
        for pid in BETOP_FORCE_TRIGGER_PIDS {
            assert!(is_betop_force_trigger(BETOP, pid), "北通力反馈 PID {pid:#06x} 应识别");
        }
        assert!(is_betop(BETOP));
        assert!(is_betop(BETOP_LEGACY));
        assert!(!is_betop_force_trigger(BETOP, 0x5159), "共享扳机型号不是力反馈扳机");
        // 其它厂同号 PID 不能误判成北通。
        assert!(!is_betop_force_trigger(SONY, BETOP_FORCE_TRIGGER_PIDS[0]));
        // XInput 伪装身份 (微软 VID) 不算北通。
        assert!(!is_betop(0x045e));
    }

    #[test]
    fn classifies_betop_native_trigger_vs_force_trigger() {
        // 线性震动型号 → 原生扳机震动（扳机震动页识别）
        for pid in BETOP_LINEAR_TRIGGER_PIDS {
            assert!(is_betop_linear_trigger(BETOP, pid));
            assert_eq!(
                betop_trigger_capability(BETOP, pid),
                BetopTriggerCapability::LinearTrigger,
                "PID {pid:#06x} 应为原生扳机震动"
            );
        }
        // 力反馈型号 → 力反馈扳机页识别（优先于线性）
        for pid in BETOP_FORCE_TRIGGER_PIDS {
            assert_eq!(
                betop_trigger_capability(BETOP, pid),
                BetopTriggerCapability::ForceTrigger,
                "PID {pid:#06x} 应为力反馈扳机"
            );
        }
        // 非能力型号 / 非北通 → 无
        assert_eq!(betop_trigger_capability(BETOP, 0x5126), BetopTriggerCapability::None);
        assert_eq!(betop_trigger_capability(SONY, DUALSENSE), BetopTriggerCapability::None);
    }

    #[test]
    fn unknown_vendors_stay_unknown() {
        assert_eq!(detect(0x28de, 0x9999), PadIdentity::Unknown, "未知 Steam PID");
        assert_eq!(detect(0x045e, 0x02ea), PadIdentity::Unknown, "Xbox 手柄");
        assert_eq!(detect(SONY, 0x9999), PadIdentity::Unknown, "未知 Sony PID");
        assert!(!is_steam(SONY, DUALSENSE));
    }
}
