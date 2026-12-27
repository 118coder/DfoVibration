//! ★R2.22 手柄布局 (Layout) —— 三套手柄图形 + 各自的按键标签。
//!
//! 设计: **槽位 id / 坐标完全不变** (复用 `model::SLOTS`, 与原版横版底图一致),
//! 只按手柄切换「图形 / 标签」。用户已保存的映射 (按 slot id 存) 在三套图形间通用。
//!
//! 三套 SVG 均为横版 `viewBox "22 135 545 401"`, 只画机身轮廓 + 区分性装饰;
//! 所有按键位置由程序叠加的彩色热点圆圈表示 (即 `model::SLOTS` 的 24 个坐标)。

use super::model::{GamepadSlot, SlotKind};

/// 手柄产品系列 (按 VID:PID 识别)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PadLayout {
    /// Xbox 360 / Xbox 兼容手柄 (含默认)
    #[default]
    Xbox,
    /// PS5 DualSense
    DualSense,
    /// Nintendo Switch Pro
    SwitchPro,
    /// Steam Deck 掌机
    SteamDeck,
    /// Steam Controller 2 (2026 / Ibex)
    SteamController2,
    /// Valve Steam Controller (2015)
    SteamController,
}

impl PadLayout {
    pub fn key(self) -> &'static str {
        match self {
            PadLayout::Xbox => "xbox",
            PadLayout::DualSense => "ps5",
            PadLayout::SwitchPro => "ns",
            PadLayout::SteamDeck => "steam_deck",
            PadLayout::SteamController2 => "steam_controller_2",
            PadLayout::SteamController => "steam_controller",
        }
    }

    /// 按 VID:PID 判断布局; 未知手柄一律 Xbox (保持旧行为)。
    ///
    /// ★R2.24 解耦: 身份判定统一走纯数据模块 `pad_identity`,
    /// GUI 不再依赖 HID 驱动层 `native_haptics` (架构白名单已相应收紧)。
    pub fn from_vid_pid(vid: u16, pid: u16) -> Self {
        use crate::pad_identity::{self, PadIdentity};
        match pad_identity::detect(vid, pid) {
            PadIdentity::DualSense => PadLayout::DualSense,
            PadIdentity::SwitchPro => PadLayout::SwitchPro,
            PadIdentity::SteamLegacy if pid == pad_identity::STEAM_DECK => PadLayout::SteamDeck,
            PadIdentity::SteamLegacy => PadLayout::SteamController,
            PadIdentity::SteamIbex => PadLayout::SteamController2,
            PadIdentity::Unknown => PadLayout::Xbox,
        }
    }

    /// 图形资源名 (含主题后缀).
    pub fn svg_name(self, dark: bool) -> &'static str {
        match (self, dark) {
            // ★回归发版样式: 与 svg.rs 一致, Xbox 用原版 gamepad*.svg
            (PadLayout::Xbox, true) => "gamepad.svg",
            (PadLayout::Xbox, false) => "gamepad-light.svg",
            (PadLayout::DualSense, true) => "gamepad-ps5.svg",
            (PadLayout::DualSense, false) => "gamepad-ps5-light.svg",
            (PadLayout::SwitchPro, true) => "gamepad-ns.svg",
            (PadLayout::SwitchPro, false) => "gamepad-ns-light.svg",
            (PadLayout::SteamDeck, true) => "gamepad-steam-deck.svg",
            (PadLayout::SteamDeck, false) => "gamepad-steam-deck-light.svg",
            (PadLayout::SteamController2, true) => "gamepad-steam-controller-2.svg",
            (PadLayout::SteamController2, false) => "gamepad-steam-controller-2-light.svg",
            (PadLayout::SteamController, true) => "gamepad-steam-controller.svg",
            (PadLayout::SteamController, false) => "gamepad-steam-controller-light.svg",
        }
    }
}

/// 三套 SVG 统一 viewBox "22 135 545 401" (横版, 与原版一致)。
pub const SVG_W: f32 = 545.0;
pub const SVG_H: f32 = 401.0;

/// 生成某布局下 24 个槽位。
/// 坐标按各手柄 SVG 内部按钮实测位置标定 (viewBox 22 135 545 401),
/// kind / 半径 / default_trigger / id 沿用原表 (保证语义与配置兼容),
/// 标签按手柄替换 (PS5 的 △○×□ / NS 的 A B 对调)。
pub fn slots_for(layout: PadLayout) -> Vec<GamepadSlot> {
    super::model::SLOTS
        .iter()
        .copied()
        .map(|s| {
            let (short, label) = relabel(layout, s.id, s.short, s.label);
            let pos = position_for(layout, s.id, s.pos);
            GamepadSlot { pos, short, label, ..s }
        })
        .collect()
}

/// 各手柄按钮中心 (归一化, viewBox 22 135 545 401)。来自 SVG 内部按钮实测坐标。
/// id 0..3 为扳机/肩键 (上方筐筐已删, 沿用原表肩线位置); id 22/23 摇杆按下 = 摇杆中心。
/// ★回归发版样式: Xbox 底图换回原版 gamepad*.svg, 坐标同步用回 `model::SLOTS`
/// (那套坐标本就是按 gamepad.svg 标定的), 不能用 12-09 迭代版 SVG 的实测坐标, 否则热点圈错位。
fn position_for(layout: PadLayout, id: usize, default: (f32, f32)) -> (f32, f32) {
    // (nx, ny) 由 (x-22)/545, (y-135)/401 得出
    let xy = match layout {
        PadLayout::Xbox => default,
        PadLayout::DualSense => match id {
            4 => (0.2092, 0.2818), 5 => (0.2092, 0.4713), 6 => (0.1394, 0.3766), 7 => (0.2789, 0.3766),
            8 => (0.3596, 0.4564), 9 => (0.3596, 0.6459), 10 => (0.2899, 0.5511), 11 => (0.4294, 0.5511),
            12 => (0.6606, 0.4564), 13 => (0.6606, 0.6459), 14 => (0.5908, 0.5511), 15 => (0.7303, 0.5511),
            16 => (0.7413, 0.3766), 17 => (0.8110, 0.2818), 18 => (0.8807, 0.3766), 19 => (0.8110, 0.4713),
            20 => (0.2862, 0.2319), 21 => (0.7339, 0.2319),
            22 => (0.3596, 0.5511), 23 => (0.6606, 0.5511),
            _ => default,
        },
        PadLayout::SwitchPro => match id {
            4 => (0.3560, 0.4663), 5 => (0.3560, 0.6359), 6 => (0.2936, 0.5511), 7 => (0.4183, 0.5511),
            8 => (0.2385, 0.2668), 9 => (0.2385, 0.4364), 10 => (0.1761, 0.3516), 11 => (0.3009, 0.3516),
            12 => (0.6642, 0.4663), 13 => (0.6642, 0.6359), 14 => (0.6018, 0.5511), 15 => (0.7266, 0.5511),
            16 => (0.7193, 0.3516), 17 => (0.7817, 0.2668), 18 => (0.8440, 0.3516), 19 => (0.7817, 0.4364),
            20 => (0.4037, 0.2618), 21 => (0.6165, 0.2618),
            22 => (0.2385, 0.3516), 23 => (0.6642, 0.5511),
            _ => default,
        },
        // Steam Deck: 握持居中, 左手区(十字/摇杆/触控板)在左端, 右手区(面键/摇杆/触控板)在右端
        PadLayout::SteamDeck => match id {
            4 => (0.0624, 0.3317), 5 => (0.0624, 0.4414), 6 => (0.0220, 0.3865), 7 => (0.1028, 0.3865),
            8 => (0.1688, 0.3367), 9 => (0.1688, 0.4464), 10 => (0.1284, 0.3915), 11 => (0.2092, 0.3915),
            12 => (0.8514, 0.3367), 13 => (0.8514, 0.4464), 14 => (0.8110, 0.3915), 15 => (0.8917, 0.3915),
            16 => (0.9193, 0.3865), 17 => (0.9578, 0.3342), 18 => (0.9963, 0.3865), 19 => (0.9578, 0.4389),
            20 => (0.2018, 0.2968), 21 => (0.8183, 0.2968),
            22 => (0.1523, 0.5736), 23 => (0.8679, 0.5736), // 22/23 映射到左右触控板中心
            _ => default,
        },
        PadLayout::SteamController2 => match id {
            4 => (0.1615, 0.2868), 5 => (0.1615, 0.4065), 6 => (0.1174, 0.3466), 7 => (0.2055, 0.3466),
            8 => (0.3376, 0.3117), 9 => (0.3376, 0.4214), 10 => (0.2972, 0.3666), 11 => (0.3780, 0.3666),
            12 => (0.6826, 0.3117), 13 => (0.6826, 0.4214), 14 => (0.6422, 0.3666), 15 => (0.7229, 0.3666),
            16 => (0.8128, 0.3466), 17 => (0.8587, 0.2843), 18 => (0.9046, 0.3466), 19 => (0.8587, 0.4090),
            20 => (0.2972, 0.2219), 21 => (0.7229, 0.2219),
            22 => (0.4624, 0.3666), 23 => (0.5578, 0.3666), // Steam / QAM 键
            _ => default,
        },
        PadLayout::SteamController => match id {
            4 => (0.2239, 0.3766), 5 => (0.2239, 0.3766), 6 => (0.2239, 0.3766), 7 => (0.2239, 0.3766), // 左侧触控板 (无十字键)
            8 => (0.3560, 0.5461), 9 => (0.3560, 0.6559), 10 => (0.3156, 0.6010), 11 => (0.3963, 0.6010),
            12 => (0.6642, 0.5387), 13 => (0.6642, 0.6633), 14 => (0.6183, 0.6010), 15 => (0.7101, 0.6010),
            16 => (0.6183, 0.6010), 17 => (0.6642, 0.5387), 18 => (0.7101, 0.6010), 19 => (0.6642, 0.6633),
            20 => (0.4147, 0.3466), 21 => (0.6055, 0.3466),
            22 => (0.2239, 0.3766), 23 => (0.7963, 0.3766), // 左右触控板
            _ => default,
        },
    };
    xy
}

/// 仅替换显示文字。查找和保存配置始终用原始槽位，不改变旧映射标识。
pub(super) fn label(layout: PadLayout, slot: &GamepadSlot) -> &'static str {
    relabel(layout, slot.id, slot.short, slot.label).1
}

/// 按手柄系列替换按键标签; 未在表内的槽位沿用原版标签。
fn relabel(
    layout: PadLayout,
    id: usize,
    default_short: &'static str,
    default_label: &'static str,
) -> (&'static str, &'static str) {
    match (layout, id) {
        // PS5: 扳机/肩键 L2 L1 R2 R1; 面键 △○×□ 对应上位/右位/下位/左位; 系统键 Create/Options
        (PadLayout::DualSense, 0) => ("L2", "L2 扳机"),
        (PadLayout::DualSense, 1) => ("L1", "L1 肩键"),
        (PadLayout::DualSense, 2) => ("R2", "R2 扳机"),
        (PadLayout::DualSense, 3) => ("R1", "R1 肩键"),
        (PadLayout::DualSense, 16) => ("□", "方块键"),
        (PadLayout::DualSense, 17) => ("△", "三角键"),
        (PadLayout::DualSense, 18) => ("○", "圆圈键"),
        (PadLayout::DualSense, 19) => ("×", "叉键"),
        (PadLayout::DualSense, 20) => ("Create", "Create"),
        (PadLayout::DualSense, 21) => ("Options", "Options"),
        // NS Pro: ZL L ZR R; 面键 A/B 与 Xbox 位置互换; 系统键 −/+
        (PadLayout::SwitchPro, 0) => ("ZL", "ZL 扳机"),
        (PadLayout::SwitchPro, 1) => ("L", "L 肩键"),
        (PadLayout::SwitchPro, 2) => ("ZR", "ZR 扳机"),
        (PadLayout::SwitchPro, 3) => ("R", "R 肩键"),
        (PadLayout::SwitchPro, 16) => ("Y", "Y 键"),
        (PadLayout::SwitchPro, 17) => ("X", "X 键"),
        (PadLayout::SwitchPro, 18) => ("A", "A 键"),
        (PadLayout::SwitchPro, 19) => ("B", "B 键"),
        (PadLayout::SwitchPro, 20) => ("−", "Minus"),
        (PadLayout::SwitchPro, 21) => ("+", "Plus"),
        // Steam 系: 用 Steam 语义标签; 面键沿用 ABXY; QAM/Steam 键映射到系统键槽
        (PadLayout::SteamDeck, 0) => ("L2", "L2 扳机"),
        (PadLayout::SteamDeck, 1) => ("L1", "L1 肩键"),
        (PadLayout::SteamDeck, 2) => ("R2", "R2 扳机"),
        (PadLayout::SteamDeck, 3) => ("R1", "R1 肩键"),
        (PadLayout::SteamDeck, 20) => ("◉", "View"),
        (PadLayout::SteamDeck, 21) => ("☰", "Menu"),
        (PadLayout::SteamDeck, 22) => ("▣", "左触控板"),
        (PadLayout::SteamDeck, 23) => ("▣", "右触控板"),
        (PadLayout::SteamController2, 0) => ("L2", "L2 扳机"),
        (PadLayout::SteamController2, 1) => ("L1", "L1 肩键"),
        (PadLayout::SteamController2, 2) => ("R2", "R2 扳机"),
        (PadLayout::SteamController2, 3) => ("R1", "R1 肩键"),
        (PadLayout::SteamController2, 20) => ("◉", "View"),
        (PadLayout::SteamController2, 21) => ("☰", "Menu"),
        (PadLayout::SteamController2, 22) => ("◆", "Steam 键"),
        (PadLayout::SteamController2, 23) => ("▣", "QAM 键"),
        (PadLayout::SteamController, 0) => ("L2", "L2 扳机"),
        (PadLayout::SteamController, 1) => ("L1", "L1 肩键"),
        (PadLayout::SteamController, 2) => ("R2", "R2 扳机"),
        (PadLayout::SteamController, 3) => ("R1", "R1 肩键"),
        (PadLayout::SteamController, 20) => ("◉", "Back"),
        (PadLayout::SteamController, 21) => ("☰", "Start"),
        (PadLayout::SteamController, 22) => ("▣", "左触控板"),
        (PadLayout::SteamController, 23) => ("▣", "右触控板"),
        _ => (default_short, default_label),
    }
}

#[allow(dead_code)]
fn _kind_reference(k: SlotKind) -> (u8, u8, u8) {
    k.base_rgb()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vid_pid_classification() {
        assert_eq!(PadLayout::from_vid_pid(0x054c, 0x0ce6), PadLayout::DualSense);
        assert_eq!(PadLayout::from_vid_pid(0x057e, 0x2009), PadLayout::SwitchPro);
        assert_eq!(PadLayout::from_vid_pid(0x045e, 0x02ea), PadLayout::Xbox);
        assert_eq!(PadLayout::from_vid_pid(0x20bc, 0x5159), PadLayout::Xbox);
        // Steam 系 (VID 28de)
        assert_eq!(PadLayout::from_vid_pid(0x28de, 0x1205), PadLayout::SteamDeck);
        assert_eq!(PadLayout::from_vid_pid(0x28de, 0x1302), PadLayout::SteamController2);
        assert_eq!(PadLayout::from_vid_pid(0x28de, 0x1102), PadLayout::SteamController);
        assert_eq!(PadLayout::from_vid_pid(0x28de, 0x1142), PadLayout::SteamController);
    }

    #[test]
    fn all_layouts_have_24_slots_in_range() {
        for layout in [PadLayout::Xbox, PadLayout::DualSense, PadLayout::SwitchPro, PadLayout::SteamDeck, PadLayout::SteamController2, PadLayout::SteamController] {
            let slots = slots_for(layout);
            assert_eq!(slots.len(), 24);
            for s in slots {
                assert!(s.pos.0 >= 0.0 && s.pos.0 <= 1.0, "x 越界: {}", s.pos.0);
                assert!(s.pos.1 >= 0.0 && s.pos.1 <= 1.0, "y 越界: {}", s.pos.1);
            }
        }
    }

    #[test]
    fn switch_labels_follow_left_top_right_bottom() {
        let slots = slots_for(PadLayout::SwitchPro);
        assert_eq!([16, 17, 18, 19].map(|i| slots[i].short), ["Y", "X", "A", "B"]);
        assert_eq!(label(PadLayout::SwitchPro, &slots[16]), "Y 键");
    }

    #[test]
    fn slot_ids_stable_across_layouts() {
        for layout in [PadLayout::Xbox, PadLayout::DualSense, PadLayout::SwitchPro, PadLayout::SteamDeck, PadLayout::SteamController2, PadLayout::SteamController] {
            let slots = slots_for(layout);
            for (i, s) in slots.iter().enumerate() {
                assert_eq!(s.id, i, "槽位 id 必须稳定 (配置兼容)");
            }
        }
    }

    #[test]
    fn coordinates_match_each_svg_buttons() {
        // 三套手柄按钮位置不同: 坐标按各自 SVG 内部按钮实测标定, 都须落在图内
        for layout in [PadLayout::Xbox, PadLayout::DualSense, PadLayout::SwitchPro, PadLayout::SteamDeck, PadLayout::SteamController2, PadLayout::SteamController] {
            let slots = slots_for(layout);
            assert_eq!(slots.len(), 24);
            for s in &slots {
                assert!(s.pos.0 > 0.0 && s.pos.0 < 1.0, "{} x 越界: {}", s.label, s.pos.0);
                assert!(s.pos.1 > 0.0 && s.pos.1 < 1.0, "{} y 越界: {}", s.label, s.pos.1);
            }
        }
        // 至少面键的 x 坐标在三套间不同 (证明不是同一套坐标)
        let ax = slots_for(PadLayout::Xbox)[19].pos;
        let bx = slots_for(PadLayout::DualSense)[19].pos;
        assert_ne!(ax, bx, "PS5 与 Xbox 面键坐标应不同");
    }
}
