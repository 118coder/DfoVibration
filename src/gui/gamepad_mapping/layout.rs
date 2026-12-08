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
}

impl PadLayout {
    pub fn key(self) -> &'static str {
        match self {
            PadLayout::Xbox => "xbox",
            PadLayout::DualSense => "ps5",
            PadLayout::SwitchPro => "ns",
        }
    }

    /// 按 VID:PID 判断布局; 未知手柄一律 Xbox (保持旧行为)。
    pub fn from_vid_pid(vid: u16, pid: u16) -> Self {
        if crate::native_haptics::report::is_dualsense(vid, pid) {
            PadLayout::DualSense
        } else if crate::native_haptics::report::is_switch_pro(vid, pid) {
            PadLayout::SwitchPro
        } else {
            PadLayout::Xbox
        }
    }

    /// 图形资源名 (含主题后缀).
    pub fn svg_name(self, dark: bool) -> &'static str {
        match (self, dark) {
            (PadLayout::Xbox, true) => "gamepad-xbox360.svg",
            (PadLayout::Xbox, false) => "gamepad-xbox360-light.svg",
            (PadLayout::DualSense, true) => "gamepad-ps5.svg",
            (PadLayout::DualSense, false) => "gamepad-ps5-light.svg",
            (PadLayout::SwitchPro, true) => "gamepad-ns.svg",
            (PadLayout::SwitchPro, false) => "gamepad-ns-light.svg",
        }
    }
}

/// 三套 SVG 统一 viewBox "22 135 545 401" (横版, 与原版一致)。
pub const SVG_W: f32 = 545.0;
pub const SVG_H: f32 = 401.0;

/// 生成某布局下 24 个槽位。
/// 坐标 / 半径 / kind / default_trigger 一律沿用原表 (保证语义与配置兼容),
/// 只按手柄替换标签文字 (PS5 的 △○×□ / NS 的 A B 对调)。
pub fn slots_for(layout: PadLayout) -> Vec<GamepadSlot> {
    super::model::SLOTS
        .iter()
        .copied()
        .map(|s| {
            let (short, label) = relabel(layout, s.id, s.short, s.label);
            GamepadSlot { short, label, ..s }
        })
        .collect()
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
        (PadLayout::SwitchPro, 16) => ("X", "X 键"),
        (PadLayout::SwitchPro, 17) => ("Y", "Y 键"),
        (PadLayout::SwitchPro, 18) => ("A", "A 键"),
        (PadLayout::SwitchPro, 19) => ("B", "B 键"),
        (PadLayout::SwitchPro, 20) => ("−", "Minus"),
        (PadLayout::SwitchPro, 21) => ("+", "Plus"),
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
    }

    #[test]
    fn all_layouts_have_24_slots_in_range() {
        for layout in [PadLayout::Xbox, PadLayout::DualSense, PadLayout::SwitchPro] {
            let slots = slots_for(layout);
            assert_eq!(slots.len(), 24);
            for s in slots {
                assert!(s.pos.0 >= 0.0 && s.pos.0 <= 1.0, "x 越界: {}", s.pos.0);
                assert!(s.pos.1 >= 0.0 && s.pos.1 <= 1.0, "y 越界: {}", s.pos.1);
            }
        }
    }

    #[test]
    fn slot_ids_stable_across_layouts() {
        for layout in [PadLayout::Xbox, PadLayout::DualSense, PadLayout::SwitchPro] {
            let slots = slots_for(layout);
            for (i, s) in slots.iter().enumerate() {
                assert_eq!(s.id, i, "槽位 id 必须稳定 (配置兼容)");
            }
        }
    }

    #[test]
    fn coordinates_identical_across_layouts() {
        // 三套图形共用横版底图, 坐标必须完全一致 (只有标签不同)
        let xbox = slots_for(PadLayout::Xbox);
        for layout in [PadLayout::DualSense, PadLayout::SwitchPro] {
            let slots = slots_for(layout);
            for (a, b) in xbox.iter().zip(slots.iter()) {
                assert_eq!(a.pos, b.pos, "槽位 {} 坐标必须一致", a.id);
                assert_eq!(a.radius, b.radius);
            }
        }
    }
}
