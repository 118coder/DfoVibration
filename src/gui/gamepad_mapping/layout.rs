//! ★R2.22 手柄布局 (Layout) —— 三套手柄图形 + 各自的 24 槽位热点坐标。
//!
//! 设计: **槽位 id (0..23) 不变**, 只按手柄切换「坐标 / 标签 / 图形」。
//! 这样用户已保存的映射 (按 slot id 存) 在三套图形间通用, 不会丢配置。
//!
//! 坐标来源: 三套新 SVG (viewBox 600x720) 实际按钮中心, 见 resources/gamepad-*.svg。
//! 归一化方式: x/600, y/720; 半径按图片宽度归一化。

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

/// 三套 SVG 统一 viewBox 600x720 (竖版)。显示宽高比按此计算。
pub const SVG_W: f32 = 600.0;
pub const SVG_H: f32 = 720.0;

/// 归一化坐标辅助: SVG 绝对像素 → (0..1, 0..1).
#[inline]
const fn p(x: f32, y: f32) -> (f32, f32) {
    (x / SVG_W, y / SVG_H)
}

/// 生成某布局下 24 个槽位的坐标/标签。
/// id 与 `model::SLOTS` 一一对应, `kind/default_trigger` 沿用原表 (保证语义/配置兼容)。
pub fn slots_for(layout: PadLayout) -> Vec<GamepadSlot> {
    // 以原表为骨架, 只替换 pos / short / label
    super::model::SLOTS
        .iter()
        .copied()
        .map(|s| {
            let (pos, short, label) = slot_geometry(layout, s.id);
            GamepadSlot { pos, short, label, ..s }
        })
        .collect()
}

/// 每个槽位在三套手柄上的 (坐标, 短标签, 完整标签)。
/// 坐标来自 SVG 实测; 方向键/摇杆方向按其中心的四等分点推算。
fn slot_geometry(layout: PadLayout, id: usize) -> ((f32, f32), &'static str, &'static str) {
    match layout {
        PadLayout::Xbox => xbox_geometry(id),
        PadLayout::DualSense => ps5_geometry(id),
        PadLayout::SwitchPro => ns_geometry(id),
    }
}

/* ── Xbox 360 (新 SVG) ── 扳机/肩键/面键取实测中心, 十字/摇杆四方向按中心推算 ── */
fn xbox_geometry(id: usize) -> ((f32, f32), &'static str, &'static str) {
    match id {
        0 => (p(79.0, 47.0), "LT", "LT"),
        1 => (p(95.0, 115.0), "LB", "LB"),
        2 => (p(521.0, 47.0), "RT", "RT"),
        3 => (p(505.0, 115.0), "RB", "RB"),
        4 => (p(218.0, 324.0), "↑", "十字键·上"),
        5 => (p(218.0, 392.0), "↓", "十字键·下"),
        6 => (p(184.0, 358.0), "←", "十字键·左"),
        7 => (p(252.0, 358.0), "→", "十字键·右"),
        8 => (p(154.0, 242.0), "↑", "左摇杆·上"),
        9 => (p(154.0, 310.0), "↓", "左摇杆·下"),
        10 => (p(120.0, 276.0), "←", "左摇杆·左"),
        11 => (p(188.0, 276.0), "→", "左摇杆·右"),
        12 => (p(382.0, 324.0), "↑", "右摇杆·上"),
        13 => (p(382.0, 392.0), "↓", "右摇杆·下"),
        14 => (p(348.0, 358.0), "←", "右摇杆·左"),
        15 => (p(416.0, 358.0), "→", "右摇杆·右"),
        16 => (p(411.0, 276.0), "X", "X 键"),
        17 => (p(446.0, 241.0), "Y", "Y 键"),
        18 => (p(481.0, 276.0), "B", "B 键"),
        19 => (p(446.0, 311.0), "A", "A 键"),
        20 => (p(242.0, 268.0), "Back", "Back"),
        21 => (p(358.0, 268.0), "Start", "Start"),
        22 => (p(154.0, 276.0), "", "左摇杆·按下"),
        23 => (p(382.0, 358.0), "", "右摇杆·按下"),
        _ => (p(300.0, 360.0), "?", "?"),
    }
}

/* ── PS5 DualSense ── 面键 △○×□ 映射语义到 X/Y/B/A 槽位 ── */
fn ps5_geometry(id: usize) -> ((f32, f32), &'static str, &'static str) {
    match id {
        0 => (p(79.0, 47.0), "L2", "L2 扳机"),
        1 => (p(95.0, 115.0), "L1", "L1 肩键"),
        2 => (p(521.0, 47.0), "R2", "R2 扳机"),
        3 => (p(505.0, 115.0), "R1", "R1 肩键"),
        4 => (p(136.0, 244.0), "↑", "十字键·上"),
        5 => (p(136.0, 328.0), "↓", "十字键·下"),
        6 => (p(94.0, 286.0), "←", "十字键·左"),
        7 => (p(178.0, 286.0), "→", "十字键·右"),
        8 => (p(218.0, 314.0), "↑", "左摇杆·上"),
        9 => (p(218.0, 398.0), "↓", "左摇杆·下"),
        10 => (p(176.0, 356.0), "←", "左摇杆·左"),
        11 => (p(260.0, 356.0), "→", "左摇杆·右"),
        12 => (p(382.0, 314.0), "↑", "右摇杆·上"),
        13 => (p(382.0, 398.0), "↓", "右摇杆·下"),
        14 => (p(340.0, 356.0), "←", "右摇杆·左"),
        15 => (p(424.0, 356.0), "→", "右摇杆·右"),
        16 => (p(426.0, 286.0), "□", "方块键"),
        17 => (p(464.0, 248.0), "△", "三角键"),
        18 => (p(502.0, 286.0), "○", "圆圈键"),
        19 => (p(464.0, 324.0), "×", "叉键"),
        20 => (p(178.0, 228.0), "Create", "Create"),
        21 => (p(422.0, 228.0), "Options", "Options"),
        22 => (p(218.0, 356.0), "", "左摇杆·按下"),
        23 => (p(382.0, 356.0), "", "右摇杆·按下"),
        _ => (p(300.0, 360.0), "?", "?"),
    }
}

/* ── NS Pro ── ZL/L/ZR/R + 面键 A/B/X/Y (与 Xbox 位置互换) ── */
fn ns_geometry(id: usize) -> ((f32, f32), &'static str, &'static str) {
    match id {
        0 => (p(79.0, 47.0), "ZL", "ZL 扳机"),
        1 => (p(95.0, 115.0), "L", "L 肩键"),
        2 => (p(521.0, 47.0), "ZR", "ZR 扳机"),
        3 => (p(505.0, 115.0), "R", "R 肩键"),
        4 => (p(216.0, 322.0), "↑", "十字键·上"),
        5 => (p(216.0, 390.0), "↓", "十字键·下"),
        6 => (p(182.0, 356.0), "←", "十字键·左"),
        7 => (p(250.0, 356.0), "→", "十字键·右"),
        8 => (p(152.0, 242.0), "↑", "左摇杆·上"),
        9 => (p(152.0, 310.0), "↓", "左摇杆·下"),
        10 => (p(118.0, 276.0), "←", "左摇杆·左"),
        11 => (p(186.0, 276.0), "→", "左摇杆·右"),
        12 => (p(384.0, 322.0), "↑", "右摇杆·上"),
        13 => (p(384.0, 390.0), "↓", "右摇杆·下"),
        14 => (p(350.0, 356.0), "←", "右摇杆·左"),
        15 => (p(418.0, 356.0), "→", "右摇杆·右"),
        16 => (p(414.0, 276.0), "X", "X 键"),
        17 => (p(448.0, 242.0), "Y", "Y 键"),
        18 => (p(482.0, 276.0), "A", "A 键"),
        19 => (p(448.0, 310.0), "B", "B 键"),
        20 => (p(242.0, 240.0), "−", "Minus"),
        21 => (p(358.0, 240.0), "+", "Plus"),
        22 => (p(152.0, 276.0), "", "左摇杆·按下"),
        23 => (p(384.0, 356.0), "", "右摇杆·按下"),
        _ => (p(300.0, 360.0), "?", "?"),
    }
}

/// 槽位配色沿用 SlotKind::base_rgb() (明暗主题通用), 无需额外定义。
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
}
