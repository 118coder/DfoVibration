//! 手柄 SVG 光栅化与热点几何 (★v24.36 后台预热/无字体扫描) —— 原 18-23 常量 + 627-676, C3 归位。

use eframe::egui;
use super::*;

/// SVG 渲染倍率 (2x 保证 HiDPI 下不模糊)。
pub(super) const SVG_RENDER_SCALE: f32 = 2.0;

/// SVG 原始尺寸 (viewBox), 用于计算显示宽高比。
/// 三套手柄均为横版 "22 135 545 401" (与原版一致), 显示大小不放大。
pub(super) const SVG_SIZE: egui::Vec2 = egui::vec2(super::layout::SVG_W, super::layout::SVG_H);


/// ★v24.36 光栅化手柄 SVG → egui 图像 (纯 CPU, **可在后台线程执行**)。
/// 手柄 SVG 不含 `<text>` (纯几何路径), 因此**不需要** `load_system_fonts()`。
/// ★R2.22: 按传入的布局+主题选对应的内嵌 SVG。
pub(crate) fn gamepad_color_image_for(
    layout: super::layout::PadLayout,
    dark: bool,
) -> Option<egui::ColorImage> {
    let svg_data: &[u8] = match (layout, dark) {
        // ★回归发版样式: Xbox 用原版 gamepad*.svg (黑底彩字面键/宽机身), 不再用 12-09 迭代的空壳版
        (super::layout::PadLayout::Xbox, true) => include_bytes!("../../../resources/gamepad.svg"),
        (super::layout::PadLayout::Xbox, false) => include_bytes!("../../../resources/gamepad-light.svg"),
        (super::layout::PadLayout::DualSense, true) => include_bytes!("../../../resources/gamepad-ps5.svg"),
        (super::layout::PadLayout::DualSense, false) => include_bytes!("../../../resources/gamepad-ps5-light.svg"),
        (super::layout::PadLayout::SwitchPro, true) => include_bytes!("../../../resources/gamepad-ns.svg"),
        (super::layout::PadLayout::SwitchPro, false) => include_bytes!("../../../resources/gamepad-ns-light.svg"),
        (super::layout::PadLayout::SteamDeck, true) => include_bytes!("../../../resources/gamepad-steam-deck.svg"),
        (super::layout::PadLayout::SteamDeck, false) => include_bytes!("../../../resources/gamepad-steam-deck-light.svg"),
        (super::layout::PadLayout::SteamController2, true) => include_bytes!("../../../resources/gamepad-steam-controller-2.svg"),
        (super::layout::PadLayout::SteamController2, false) => include_bytes!("../../../resources/gamepad-steam-controller-2-light.svg"),
        (super::layout::PadLayout::SteamController, true) => include_bytes!("../../../resources/gamepad-steam-controller.svg"),
        (super::layout::PadLayout::SteamController, false) => include_bytes!("../../../resources/gamepad-steam-controller-light.svg"),
    };
    gamepad_color_image_from_data(svg_data)
}

/// 保留旧签名 (默认 Xbox 布局), 供可能存在的旧调用点/测试使用。
pub(crate) fn gamepad_color_image(dark: bool) -> Option<egui::ColorImage> {
    gamepad_color_image_for(super::layout::PadLayout::Xbox, dark)
}

fn gamepad_color_image_from_data(svg_data: &[u8]) -> Option<egui::ColorImage> {

    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(svg_data, &opt).ok()?;

    let size = tree.size().to_int_size();
    let scale = SVG_RENDER_SCALE;
    let width = (size.width() as f32 * scale) as u32;
    let height = (size.height() as f32 * scale) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    let transform =
        resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let image_size = [pixmap.width() as usize, pixmap.height() as usize];
    /* ★v24.36 性能: tiny_skia 输出即预乘 RGBA, 直通避免逐像素反预乘 */
    Some(egui::ColorImage::from_rgba_premultiplied(
        image_size,
        pixmap.data(),
    ))
}

/// 使用 resvg 将内嵌手柄 SVG 渲染为 egui 纹理 (2x 超采样, HiDPI 清晰)。
pub fn load_gamepad_texture(ctx: &egui::Context, dark: bool) -> Option<egui::TextureHandle> {
    load_gamepad_texture_for(ctx, super::layout::PadLayout::Xbox, dark)
}

/// ★R2.22 按手柄布局 + 主题加载纹理 (纹理 id 含版本, 切换布局时自动换新)。
pub fn load_gamepad_texture_for(
    ctx: &egui::Context,
    layout: super::layout::PadLayout,
    dark: bool,
) -> Option<egui::TextureHandle> {
    let color_image = gamepad_color_image_for(layout, dark)?;
    let id = format!("gamepad_svg_{}_{}", layout.key(), if dark { "dark" } else { "light" });
    Some(ctx.load_texture(id, color_image, egui::TextureOptions::LINEAR))
}

/// 计算热点在指定显示矩形内的屏幕圆心与半径。
pub(super) fn hotspot_rect(rect: egui::Rect, slot: &GamepadSlot) -> (egui::Pos2, f32) {
    let center = egui::pos2(
        rect.min.x + slot.pos.0 * rect.width(),
        rect.min.y + slot.pos.1 * rect.height(),
    );
    let radius = slot.radius * rect.width();
    (center, radius)
}
