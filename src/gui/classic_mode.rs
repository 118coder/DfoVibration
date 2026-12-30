//! 经典模式窗口 (v20.4, 用户定稿): 与极简模式同级的**独立窗口模式**。
//!
//! 布局/尺寸复刻老宿主 1.5 (`【90US】…DfoVibration 1.5版`, main.rs 里
//! `with_inner_size([820.0, 600.0])`): 单窗 = 标题栏(品牌+预设下拉+图标按钮组)
//! + 三页签「连发映射 / 通用型震动设定 / 全职业预设」。
//! 页签内容**全部复用现有渲染器** (turbo 页 / 通用震动页 / 全职业页), 零重复实现 ——
//! 连发区新功能 (方向/滚动/双击/预设切换键) 自动出现在经典模式。
//!
//! 入口: 完整模式标题栏【典】字按钮; 出口: 经典标题栏「⤺ 完整界面」。
//! 非 DFO 玩家 (dfo_player=false) 只显示「连发映射」页签。
//! 与极简模式互斥: 进入一方先退出另一方。

use super::main_window::FrameState;
use super::SorahkGui;
use crate::gui::theme;
use crate::gui::theme::Theme;
use crate::gui::widgets;
use eframe::egui;

/// 老宿主 1.5 的窗口尺寸按用户定稿调整为 **3:2 比例** (900×600):
/// 内容放不下时横向拉长, 竖向适当收一点, 比例保持 3:2。
pub(super) const CLASSIC_SIZE: egui::Vec2 = egui::vec2(900.0, 600.0);

impl SorahkGui {
    /// 进入/退出经典模式 (与 `set_minimal_mode` 同构: 采样完整窗矩形, 退出精确还原)。
    pub(super) fn set_classic_mode(&mut self, ctx: &egui::Context, on: bool) {
        self.classic_mode = on;
        if on {
            /* 与极简模式互斥: 进入经典即退极简 (双标记同真会让外壳分支打架) */
            self.minimal_mode = false;
            /* 老宿主 min_inner_size 820×600: 进入时设最小尺寸 (可放大, 不逐帧钳死) */
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(CLASSIC_SIZE));
        }
        if !on {
            /* 解除经典的最小尺寸限制 (完整模式/极简模式自由缩放) */
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::Vec2::ZERO));
            /* 退出经典: 经典矩形落盘 + 精确还原完整模式上次的窗口位置+尺寸 */
            if let Some((pos, sz)) = self.classic_window_rect {
                let _ = self.backend.update_config(
                    crate::ui_api::Commit::Save,
                    |c| c.window_rect_classic = Some([pos.x, pos.y, sz.x, sz.y]),
                );
            }
            let normal_cfg = self.backend.with_config(|c| c.window_rect_normal);
            let restore = self.normal_window_rect.take().or_else(|| {
                normal_cfg.map(|r| (egui::pos2(r[0], r[1]), egui::vec2(r[2], r[3])))
            });
            if let Some((pos, sz)) = restore {
                let _ = self.backend.update_config(
                    crate::ui_api::Commit::Save,
                    |c| c.window_rect_normal = Some([pos.x, pos.y, sz.x, sz.y]),
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(sz));
            } else if let Some(sz) = self.normal_window_size.take() {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(sz));
            }
            if self.normal_was_maximized {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            self.normal_was_maximized = false;
            /* 清"已进入"标记: 否则再次进入时 is_none() 守卫短路, 退出恢复旧矩形
             * (与 set_minimal_mode 同一条注释的坑) */
            self.normal_window_size = None;
        }
        /* ★R2.14: 模式标记落盘走 backend (Save 档) */
        let (classic, minimal) = (self.classic_mode, self.minimal_mode);
        let _ = self.backend.update_config(crate::ui_api::Commit::Save, |c| {
            c.classic_mode = classic;
            c.minimal_mode = minimal;
        });
    }

    /// 经典标题栏: 品牌 · 经典模式 + 预设快切 (垂直居中) …… [典|简] + 图标按钮组 + 返回完整界面（描边次级）。
    pub(super) fn render_classic_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let th = self.theme();
        /* 拖动区先于按钮注册 (同完整顶栏, 反了按钮全灭) */
        self.render_title_bar_drag(ui, ctx);
        ui.horizontal_centered(|ui| {
            ui.add_space(2.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 5, th.accent);

            // 与完整版顶栏一致：标题 + `·` + 模式副标共享同一条基线
            let mut title_job = egui::text::LayoutJob::default();
            title_job.append(
                "DfoVibration-V3",
                0.0,
                egui::TextFormat::simple(
                    egui::FontId::new(14.0, Theme::font_bold()),
                    th.title,
                ),
            );
            title_job.append(
                "·",
                7.0,
                egui::TextFormat::simple(egui::FontId::proportional(12.0), th.hint),
            );
            title_job.append(
                "经典模式",
                5.0,
                egui::TextFormat::simple(egui::FontId::proportional(12.0), th.hint),
            );
            let title_galley = ui.painter().layout_job(title_job);
            let (galley_rect, _) =
                ui.allocate_exact_size(title_galley.size(), egui::Sense::hover());
            ui.painter()
                .galley(galley_rect.left_top(), title_galley, th.title);

            ui.add_space(theme::SP_M);
            /* 老宿主: 预设下拉在标题栏（复用垂直居中包裹，消除下沉错位） */
            self.render_preset_switch_centered(ui);

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.render_window_controls(ui, ctx);
                ui.add_space(theme::SP_S);
                /* 返回完整界面降级为描边次级按钮（与完整版「设置」/ 极简版保持同一层级） */
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("⤺ 完整界面")
                                .size(12.0)
                                .color(th.heading),
                        )
                        .fill(th.card)
                        .stroke(egui::Stroke::new(1.0, th.stroke_strong))
                        .corner_radius(egui::CornerRadius::same(theme::RADIUS_CTRL))
                        .min_size(egui::vec2(0.0, 28.0)),
                    )
                    .on_hover_text("返回完整模式 (左侧导航)")
                    .clicked()
                {
                    self.set_classic_mode(ctx, false);
                }
                ui.add_space(theme::SP_XS);
                if widgets::icon_button(ui, &th, widgets::Icon::Question, "使用说明 / 重新选择向导")
                    .clicked()
                {
                    self.first_run_rerun = true;
                    self.dfo_ask_answered = false;
                    self.show_pro_ask = false;
                    self.show_edition_ask = false;
                    self.show_guide = false;
                    self.modal_defer = 0;
                }
                if widgets::icon_button(ui, &th, widgets::Icon::Theme, "切换主题").clicked() {
                    self.dark_mode = !self.dark_mode;
                    /* ★R2.14: 主题持久化走 backend (Save 档) */
                    let _ = self.backend.update_config(
                        crate::ui_api::Commit::Save,
                        |c| c.dark_mode = self.dark_mode,
                    );
                    if let Some(temp_config) = &mut self.temp_config {
                        temp_config.dark_mode = self.dark_mode;
                    }
                }
                if widgets::icon_button(ui, &th, widgets::Icon::Info, "关于").clicked() {
                    self.show_about_dialog = true;
                }
                if widgets::icon_button(ui, &th, widgets::Icon::Devices, "设备").clicked() {
                    self.show_device_manager = true;
                }
                /* ★v20.5: 共用打开入口 (自带 temp_config 快照/暂停前置, 缺了会崩) */
                if widgets::icon_button(ui, &th, widgets::Icon::Gear, "设置").clicked() {
                    self.open_settings_dialog();
                }
                ui.add_space(theme::SP_XS);
                /* 与完整版顶栏一致：模式切换「典 / 简」收进同一个紧凑圆角槽 */
                egui::Frame::NONE
                    .fill(th.faint)
                    .stroke(egui::Stroke::new(1.0, th.stroke))
                    .corner_radius(egui::CornerRadius::same(theme::RADIUS_CTRL))
                    .inner_margin(egui::Margin::same(2))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("简")
                                        .size(12.5)
                                        .color(th.btn_secondary_text),
                                )
                                .fill(egui::Color32::TRANSPARENT)
                                .corner_radius(egui::CornerRadius::same(theme::RADIUS_CHIP))
                                .min_size(egui::vec2(26.0, 24.0)),
                            )
                            .on_hover_text("极简模式: 只保留连发/震动/音频的小窗")
                            .clicked()
                        {
                            self.set_minimal_mode(ctx, true);
                        }
                        let _ = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("典")
                                        .size(12.5)
                                        .strong()
                                        .color(th.heading),
                                )
                                .fill(th.card)
                                .corner_radius(egui::CornerRadius::same(theme::RADIUS_CHIP))
                                .min_size(egui::vec2(26.0, 24.0)),
                            )
                            .on_hover_text("当前：经典模式");
                    });
            });
        });
    }

    /// 经典页签行：合并为单一圆角标签槽（与 Lite 顶栏页签一致），右置实时提示。
    pub(super) fn render_classic_tabs(&mut self, ui: &mut egui::Ui) {
        let th = self.theme();
        let dfo_player = self.backend.with_config(|c| c.dfo_player);
        /* 页签定义: (稳定索引, 名称)。1/2 为震动页, 非 DFO 玩家隐藏 (与侧边栏过滤一致) */
        const TAB_NAMES: [&str; 5] = [
            "连发映射",
            "通用型震动设定",
            "全职业预设",
            "手柄映射",
            "白名单",
        ];
        let tabs: Vec<(usize, &str)> = TAB_NAMES
            .iter()
            .enumerate()
            .filter(|&(i, _)| {
                /* ★v24.4: 「手柄映射」(i=3) 已从经典模式移除 (用户要求: 经典就应该经典);
                 * 手柄映射仍在完整模式侧边栏可用。1/2 为震动页, 非 DFO 玩家隐藏。 */
                i != 3 && (dfo_player || (i != 1 && i != 2))
            })
            .map(|(i, n)| (i, *n))
            .collect();
        if !tabs.iter().any(|(i, _)| *i == self.classic_tab) {
            self.classic_tab = 0;
        }
        ui.horizontal(|ui| {
            egui::Frame::NONE
                .fill(th.faint)
                .stroke(egui::Stroke::new(1.0, th.stroke))
                .corner_radius(egui::CornerRadius::same(theme::RADIUS_CTRL))
                .inner_margin(egui::Margin::same(3))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (idx, name) in &tabs {
                        let selected = self.classic_tab == *idx;
                        let btn = egui::Button::new(
                            egui::RichText::new(*name)
                                .size(12.5)
                                .strong()
                                .color(if selected {
                                    egui::Color32::WHITE
                                } else {
                                    th.text_weak
                                }),
                        )
                        .fill(if selected {
                            th.btn_primary
                        } else {
                            egui::Color32::TRANSPARENT
                        })
                        .corner_radius(egui::CornerRadius::same(theme::RADIUS_CHIP))
                        .min_size(egui::vec2(84.0, 26.0));
                        if ui.add(btn).clicked() {
                            self.classic_tab = *idx;
                        }
                    }
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                /* ★v24.10: 「仅用连发」不显示震动相关文案 */
                if dfo_player {
                    ui.label(th.hint_text("震动参数实时生效，进图自动驱动"));
                }
            });
        });
    }

    /// ★v24.4: 经典模式 · 连发映射页的震动快捷条 (置于「预设管理」上方, 用户要求)。
    ///
    /// 震动 开/关 + 震动预设切换/应用 + 一键跳到「通用型震动设定」—— 不用切页就能调震动。
    /// 预设数据与应用逻辑复用震动页那一套 (`apply_general_vibration_preset`), 两处永远一致。
    pub(super) fn render_classic_vib_quickbar(&mut self, ui: &mut egui::Ui) {
        let th = self.theme();
        /* ★v24.10: 「仅用连发」(dfo_player=false) 时整条隐藏 —— 用户要求:
         * 不用震动功能的人不该看到这块, 功能也默认关闭。
         * ★R2.14: dfo_player/预设表/路线从 backend 读 */
        let (dfo_player, vpresets, vib_legacy) = self.backend.with_config(|c| {
            (
                c.dfo_player,
                c.vibration_presets.clone(),
                c.vib_legacy_client,
            )
        });
        if !dfo_player {
            return;
        }
        let entries = crate::config::visible_preset_entries(&vpresets, vib_legacy);
        if entries.is_empty() {
            return;
        }
        /* 选择始终落在可见条目上 (与震动页同一约定: 过滤后真实下标) */
        let sel_pos = entries
            .iter()
            .position(|(real, _)| *real == self.vib_preset_idx)
            .unwrap_or(0);
        if let Some((real, _)) = entries.get(sel_pos) {
            self.vib_preset_idx = *real;
        }
        let cur_name = entries[sel_pos].1.clone();
        let mut next_pos = sel_pos;
        let mut apply_name: Option<String> = None;
        let mut goto_tune = false;
        th.card(ui, None, |ui| {
            ui.horizontal(|ui| {
                let vib_on = self.backend.vibration_enabled();
                let (vtext, vcolor, vbg) = if vib_on {
                    ("震动: 开", th.good, th.good_soft)
                } else {
                    ("震动: 关", th.bad, th.bad_soft)
                };
                if ui.add(th.status_pill(vtext, vcolor, vbg)).clicked() {
                    /* ★R2.14: 总开关切换走 backend (config + 镜像 + 落盘) */
                    self.backend
                        .dispatch(crate::ui_api::UiCommand::SetVibrationEnabled(!vib_on));
                }
                ui.add_space(theme::SP_XS);
                let (sep, _) = ui.allocate_exact_size(egui::vec2(1.0, 20.0), egui::Sense::hover());
                ui.painter()
                    .vline(sep.center().x, sep.y_range(), egui::Stroke::new(1.0, th.stroke));
                ui.add_space(theme::SP_XS);
                ui.label(th.weak("震动预设"));
                egui::ComboBox::from_id_salt("classic_vib_quick_preset")
                    .selected_text(cur_name.clone())
                    .width(156.0)
                    .show_ui(ui, |ui| {
                        for (pos, (_, n)) in entries.iter().enumerate() {
                            if ui.selectable_label(pos == sel_pos, n).clicked() {
                                next_pos = pos;
                            }
                        }
                    });
                if ui.add(th.primary_button("应用")).clicked() {
                    apply_name = Some(entries[next_pos].1.clone());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(th.ghost_button("震动调校 →")).clicked() {
                        goto_tune = true;
                    }
                    ui.add_space(theme::SP_S);
                    ui.label(th.hint_text("与「通用型震动设定」共用预设，应用后实时生效"));
                });
            });
        });
        if let Some((real, _)) = entries.get(next_pos) {
            self.vib_preset_idx = *real;
        }
        if let Some(name) = apply_name {
            self.apply_general_vibration_preset(&name);
        }
        if goto_tune {
            self.classic_tab = 1;
        }
    }

    /// 经典模式内容区 (按页签分发; 全部复用现有页面渲染器 —— 与完整版互通)。
    pub(super) fn render_classic_content(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        frame_state: &FrameState,
    ) {
        match self.classic_tab {
            1 => self.render_vibration_full_page(ui, frame_state, false),
            2 => self.render_vibration_full_page(ui, frame_state, true),
            3 => self.render_gamepad_page(ui, ctx),
            4 => self.render_whitelist_page(ui),
            /* 连发映射: 状态 hero + 预设管理(含切换键) + 映射列表 + 可编辑全局配置 */
            _ => self.render_turbo_page(ui, ctx, frame_state),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::gui::headless::{HeadlessGui, HeadlessOptions};

    #[test]
    fn classic_mode_renders_all_tabs_cleanly() {
        for (dark, tab, slug) in [
            (false, 0, "light-turbo"),
            (true, 0, "dark-turbo"),
            (false, 1, "light-vibration"),
            (false, 2, "light-jobs"),
            (false, 4, "light-whitelist"),
        ] {
            let mut cfg = AppConfig::default();
            cfg.dark_mode = dark;
            cfg.guide_seen = true;
            cfg.classic_mode = true;
            cfg.minimal_mode = false;
            cfg.dfo_player = true;
            let out_dir = std::env::var("SORAHK_CLASSIC_SHOT_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::env::temp_dir().join("sorahk_classic_test"));
            let opts = HeadlessOptions {
                width: CLASSIC_SIZE.x,
                height: CLASSIC_SIZE.y,
                pixels_per_point: 1.0,
                out_dir,
            };
            let mut app = HeadlessGui::new(cfg, opts).expect("build headless classic");
            app.gui.skip_first_run_for_shot();
            app.gui.classic_tab = tab;
            app.warmup(1);
            app.prewarm_textures();
            let out = app.warmup(3);
            let rgb = app.headless.rasterize(&out);
            assert_eq!(rgb.len(), 900 * 600 * 3);
            if std::env::var("SORAHK_CLASSIC_SHOT_DIR").is_ok() {
                app.headless
                    .shot(&out, &format!("classic-{slug}"))
                    .expect("write classic shot");
            }
        }
    }
}
