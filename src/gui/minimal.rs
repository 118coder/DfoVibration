//! Main window implementation and rendering logic.
//!
//! ★R2.14 前后端分离: 配置读写全部走 backend (with_config / update_config)，
//! 本文件不再直持 AppConfig / AppState。

use crate::gui::SorahkGui;
use crate::gui::theme::{self, Theme};
use crate::gui::widgets;

use eframe::egui;
use super::main_window::FrameState;

impl SorahkGui {
    pub(super) fn set_minimal_mode(&mut self, ctx: &egui::Context, on: bool) {
        self.minimal_mode = on;
        if on {
            /* ★v20.4: 与经典模式互斥 —— 进入极简即退经典 (双标记同真会让外壳分支打架);
             * 同时解除经典模式的 820×600 最小尺寸, 否则小窗缩不下去 */
            self.classic_mode = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::Vec2::ZERO));
        }
        if !on {
            /* 退出极简: 极简矩形落盘 + 精确还原完整模式上次的窗口位置+尺寸 */
            if let Some((pos, sz)) = self.minimal_window_rect {
                let _ = self.backend.update_config(
                    crate::ui_api::Commit::Save,
                    |c| c.window_rect_minimal = Some([pos.x, pos.y, sz.x, sz.y]),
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
            // 无论走哪条恢复路径都清掉"已进入"标记: 否则第二次进极简时
            // is_none() 守卫短路, 不再重新采样完整窗口尺寸/最大化状态,
            // 退出恢复的是上一次的旧矩形
            self.normal_window_size = None;
        }
        /* ★R2.14: 模式标记落盘走 backend (Save 档) */
        let (minimal, classic) = (self.minimal_mode, self.classic_mode);
        let _ = self.backend.update_config(crate::ui_api::Commit::Save, |c| {
            c.minimal_mode = minimal;
            c.classic_mode = classic;
        });
    }


    /// 极简模式顶栏: 品牌 · 极简模式 …… 返回完整界面（描边次级按钮）+ 主题 + 窗口按钮。
    pub(super) fn render_minimal_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let th = self.theme();
        // 拖动区先于按钮注册 (同完整顶栏)
        self.render_title_bar_drag(ui, ctx);
        ui.horizontal_centered(|ui| {
            ui.add_space(2.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 5, th.accent);
            // 小窗顶栏宽度有限，只保留主品牌名，避免与右侧「完整界面」按钮碰撞
            ui.label(
                egui::RichText::new("DfoVibration-V3")
                    .size(13.5)
                    .strong()
                    .family(Theme::font_bold())
                    .color(th.title),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.render_window_controls(ui, ctx);
                ui.add_space(theme::SP_XS);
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
                ui.add_space(theme::SP_XS);
                // 返回完整界面降级为描边次级按钮（与完整版顶栏「设置」一致），不抢主开关焦点
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("⤺ 完整界面")
                                .size(11.5)
                                .color(th.heading),
                        )
                        .fill(th.card)
                        .stroke(egui::Stroke::new(1.0, th.stroke_strong))
                        .corner_radius(egui::CornerRadius::same(theme::RADIUS_CTRL))
                        .min_size(egui::vec2(0.0, 26.0)),
                    )
                    .clicked()
                {
                    self.set_minimal_mode(ctx, false);
                }
            });
        });
    }


    /// 极简页音频区卡片: 总开关 + 实时状态 + 满宽模式分段槽 + 简短说明。
    ///
    /// 所有玩家可见（不跟随 `dfo_player` 隐藏）；配置写入统一走
    /// `backend.update_audio_config`，模式切换由后端负责参数记忆。
    fn render_minimal_audio_section(&mut self, ui: &mut egui::Ui) {
        use crate::state::audio_state::{
            audio_status_name, AUDIO_ALGO_B, AUDIO_ALGO_C, AUDIO_ALGO_D, AUDIO_ALGO_E,
            AUDIO_STATUS_NO_DEVICE, AUDIO_STATUS_OFF, AUDIO_STATUS_PAUSED, AUDIO_STATUS_RUNNING,
            AUDIO_STATUS_WAIT_GAME, AUDIO_STATUS_WAIT_SOUND,
        };
        let th = self.theme();
        let (mut audio_on, mode, filtering, mut cinema_tracks) = self.backend.with_config(|c| {
            let a = &c.audio_haptics;
            (
                a.enabled,
                a.resolved_mode(),
                a.whitelist_enabled,
                [a.cinema_low_gain_pct, a.cinema_mid_gain_pct, a.cinema_high_gain_pct],
            )
        });
        let status = self.backend.audio_status_code();

        mini_card(ui, &th, |ui| {
            let full_w = ui.available_width();
            // 音频总开关（与连发/震动大开关同宽同高同圆角）
            let (text, fg, bg) = if audio_on {
                ("音频震动 · 开启", th.good, th.good_soft)
            } else {
                ("音频震动 · 关闭", th.hint, th.faint)
            };
            let audio_btn = egui::Button::new(egui::RichText::new(text).size(14.0).strong().color(fg))
                .fill(bg)
                .corner_radius(egui::CornerRadius::same(theme::RADIUS_CARD))
                .min_size(egui::vec2(full_w, 32.0));
            if ui.add_sized([full_w, 32.0], audio_btn).clicked() {
                let next = !audio_on;
                self.backend.update_audio_config(|a| a.enabled = next);
                audio_on = next;
            }
            ui.add_space(4.0);

            // 状态行: 左对齐贴齐卡内边距，避免与上方满宽开关脱节
            let (dot, pulsing, stat_text) = if !audio_on {
                (th.hint, false, "未开启".to_string())
            } else {
                match status {
                    AUDIO_STATUS_RUNNING => (th.good, true, audio_status_name(status).to_string()),
                    AUDIO_STATUS_WAIT_GAME
                    | AUDIO_STATUS_WAIT_SOUND
                    | AUDIO_STATUS_NO_DEVICE
                    | AUDIO_STATUS_PAUSED => (th.warn, false, audio_status_name(status).to_string()),
                    AUDIO_STATUS_OFF => (th.info, false, "启动中".to_string()),
                    _ => (th.hint, false, audio_status_name(status).to_string()),
                }
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = theme::SP_XS;
                widgets::status_dot(ui, dot, pulsing, 4.0);
                ui.label(th.weak(format!("状态：{stat_text}")));
            });
            ui.add_space(3.0);

            if self.audio_mode_selector(ui, &th, mode, true) {
                return;
            }
            ui.add_space(3.0);
            ui.label(th.hint_text(match mode {
                AUDIO_ALGO_B => "B 智能：远近高低自适应",
                AUDIO_ALGO_C => "C 事件：BGM 筛选 + 事件包络",
                AUDIO_ALGO_D => "D Xbox：七种手感，切回保留上次设置",
                AUDIO_ALGO_E => "E 影音：低频、中频、高频和左右力度都能调，保留低音，减轻对白震动。",
                _ => "A 经典：原手感，逐字节不变",
            }));
            if mode == AUDIO_ALGO_E {
                ui.add_space(3.0);
                ui.label(th.weak("影音三轨（拖动即时生效）"));
                ui.horizontal_wrapped(|ui| {
                    for (index, label) in [(0, "低频"), (1, "中频"), (2, "高频")] {
                        let changed = ui
                            .add(egui::Slider::new(&mut cinema_tracks[index], 0..=200).step_by(5.0).text(label))
                            .changed();
                        if changed {
                            self.backend.update_audio_config(|a| match index {
                                0 => a.cinema_low_gain_pct = cinema_tracks[0],
                                1 => a.cinema_mid_gain_pct = cinema_tracks[1],
                                _ => a.cinema_high_gain_pct = cinema_tracks[2],
                            });
                        }
                    }
                });
            }
            if mode == AUDIO_ALGO_E && filtering {
                ui.add_space(2.0);
                egui::Frame::NONE
                    .fill(th.card_alt)
                    .stroke(egui::Stroke::new(1.0, th.stroke))
                    .corner_radius(egui::CornerRadius::same(theme::RADIUS_CTRL))
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(th.hint_text("白名单非空时，请加上播放器或浏览器。"));
                    });
            }
        });
    }

    /// 极简模式页面: 三张等宽圆角卡片（连发 / 游戏震动 / 音频震动）+ 底部等宽状态条。
    ///
    /// 所有主开关、分段槽、下拉框和卡片均共享同一条左右基准线（保持原配色与原圆角令牌）。
    pub(super) fn render_minimal_page(&mut self, ui: &mut egui::Ui, frame_state: &FrameState) {
        let th = self.theme();
        /* ★R2.14: 帧首一次性收集 (震动运行态 + dfo_player + 预设来源路线) */
        let (vib_on, dfo_player, vib_legacy) = self.backend.with_config(|c| {
            (
                c.vibration.enabled,
                c.dfo_player,
                c.vib_legacy_client,
            )
        });
        let running = !frame_state.is_paused;
        let label_col_w = 66.0_f32;

        // 卡片 1: 连发总开关 + 映射预设（满宽对齐）
        mini_card(ui, &th, |ui| {
            let full_w = ui.available_width();
            let (ltext, lfg, lbg) = if running {
                ("连发 · 开启中", th.good, th.good_soft)
            } else {
                ("连发 · 已暂停", th.hint, th.faint)
            };
            let turbo_btn = egui::Button::new(
                egui::RichText::new(ltext).size(14.0).strong().color(lfg),
            )
            .fill(lbg)
            .corner_radius(egui::CornerRadius::same(theme::RADIUS_CARD))
            .min_size(egui::vec2(full_w, 32.0));
            if ui.add_sized([full_w, 32.0], turbo_btn).clicked() {
                self.toggle_with_notify();
            }
            ui.add_space(4.0);

            let presets_empty = self.backend.with_config(|c| c.presets.is_empty());
            ui.horizontal(|ui| {
                ui.add_sized([label_col_w, 22.0], egui::Label::new(th.weak("连发与映射")));
                if presets_empty {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(th.hint_text("无预设（可在完整界面保存）"));
                    });
                } else {
                    let combo_w = (ui.available_width() - 2.0).max(120.0);
                    self.render_preset_switch_sized(ui, combo_w);
                }
            });
        });

        // 卡片 2: 游戏震动（仅 DFO 玩家可见，与连发/音频卡等宽共轴）
        if dfo_player {
            ui.add_space(theme::SP_XS);
            mini_card(ui, &th, |ui| {
                let full_w = ui.available_width();
                let (vtext, vfg, vbg) = if vib_on {
                    ("震动 · 开启", th.good, th.good_soft)
                } else {
                    ("震动 · 关闭", th.hint, th.faint)
                };
                let vib_btn = egui::Button::new(
                    egui::RichText::new(vtext).size(14.0).strong().color(vfg),
                )
                .fill(vbg)
                .corner_radius(egui::CornerRadius::same(theme::RADIUS_CARD))
                .min_size(egui::vec2(full_w, 32.0));
                if ui.add_sized([full_w, 32.0], vib_btn).clicked() {
                    /* ★R2.14: 总开关切换走 backend (config + 运行态镜像 + 落盘) */
                    self.backend
                        .dispatch(crate::ui_api::UiCommand::SetVibrationEnabled(!vib_on));
                }
                ui.add_space(4.0);

                /* 通用预设 / 全职业预设：统一走 widgets::mode_segment，满宽 + th.btn_primary 保证对比度 */
                let mode_job = self.minimal_vib_preset_job;
                if let Some(pick) = widgets::mode_segment(
                    ui,
                    &th,
                    if mode_job { 1 } else { 0 },
                    &["通用预设", "全职业预设"],
                    &[
                        "使用通用型震动预设（切换后自动停用全职业预设）",
                        "按所选职业自动加载专属震动预设",
                    ],
                    "minimal_vib_preset_mode_seg",
                    full_w,
                ) {
                    if pick == 0 && mode_job {
                        self.minimal_vib_preset_job = false;
                        if self.vib_job_enabled {
                            self.disable_job_vibration_preset();
                        }
                        let _ = self.backend.update_config(
                            crate::ui_api::Commit::Save,
                            |c| c.minimal_vib_preset_job = false,
                        );
                    } else if pick == 1 && !mode_job {
                        self.minimal_vib_preset_job = true;
                        let jobs = crate::job_presets::available_jobs(vib_legacy);
                        let base_sel = self.vib_job_base.min(jobs.len().saturating_sub(1));
                        let class_sel = self.vib_job_class.min(jobs[base_sel].classes.len().saturating_sub(1));
                        self.apply_job_vibration_preset(jobs[base_sel].base_job, &jobs[base_sel].classes[class_sel]);
                        self.vib_job_loaded = Some((base_sel, class_sel));
                        let _ = self.backend.update_config(
                            crate::ui_api::Commit::Save,
                            |c| c.minimal_vib_preset_job = true,
                        );
                    }
                }
                ui.add_space(4.0);

                if !mode_job {
                    self.ensure_act1_preset_listed();
                    let (vpresets, legacy) = self.backend.with_config(|c| {
                        (c.vibration_presets.clone(), c.vib_legacy_client)
                    });
                    let entries = crate::config::visible_preset_entries(&vpresets, legacy);
                    let sel_pos = entries
                        .iter()
                        .position(|(real, _)| *real == self.vib_preset_idx)
                        .unwrap_or(0);
                    if let Some((real, _)) = entries.get(sel_pos) {
                        self.vib_preset_idx = *real;
                    }
                    let selected = entries.get(sel_pos).map(|(_, n)| n.clone()).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.add_sized([label_col_w, 22.0], egui::Label::new(th.weak("当前预设")));
                        let combo_w = (ui.available_width() - 2.0).max(120.0);
                        egui::ComboBox::from_id_salt("minimal_vib_general")
                            .selected_text(selected)
                            .width(combo_w)
                            .show_ui(ui, |ui| {
                                for (pos, (real, n)) in entries.iter().enumerate() {
                                    if ui.selectable_label(pos == sel_pos, n).clicked() {
                                        self.vib_preset_idx = *real;
                                        self.apply_general_vibration_preset(n);
                                    }
                                }
                            });
                    });
                } else {
                    let jobs = crate::job_presets::available_jobs(vib_legacy);
                    let base_sel = self.vib_job_base.min(jobs.len().saturating_sub(1));
                    let classes = &jobs[base_sel].classes;
                    let class_sel = self.vib_job_class.min(classes.len().saturating_sub(1));
                    widgets::split_cols(ui, 2, theme::SP_S, |ui, col| {
                        let cw = (ui.available_width() - 2.0).max(100.0);
                        if col == 0 {
                            egui::ComboBox::from_id_salt("minimal_vib_job_base")
                                .selected_text(jobs[base_sel].base_job)
                                .width(cw)
                                .show_ui(ui, |ui| {
                                    for (i, j) in jobs.iter().enumerate() {
                                        if ui.selectable_label(i == base_sel, j.base_job).clicked() {
                                            self.vib_job_base = i;
                                            self.vib_job_class = 0;
                                        }
                                    }
                                });
                        } else {
                            egui::ComboBox::from_id_salt("minimal_vib_job_class")
                                .selected_text(classes[class_sel].name)
                                .width(cw)
                                .show_ui(ui, |ui| {
                                    for (i, c) in classes.iter().enumerate() {
                                        if ui.selectable_label(i == class_sel, c.name).clicked() {
                                            self.vib_job_class = i;
                                            self.apply_job_vibration_preset(jobs[base_sel].base_job, c);
                                        }
                                    }
                                });
                        }
                    });
                }
            });
        }

        // 卡片 3: 音频震动（所有玩家可见）
        ui.add_space(theme::SP_XS);
        self.render_minimal_audio_section(ui);

        // 底部等宽状态栏（复用 th.card_alt 原色与 RADIUS_CTRL）
        ui.add_space(theme::SP_XS);
        let audio_on = self.backend.with_config(|c| c.audio_haptics.enabled);
        let game_on = dfo_player && vib_on;
        let dot = if running || game_on || audio_on { th.good } else { th.hint };
        egui::Frame::NONE
            .fill(th.card_alt)
            .stroke(egui::Stroke::new(1.0, th.stroke))
            .corner_radius(egui::CornerRadius::same(theme::RADIUS_CTRL))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::SP_XS;
                    widgets::status_dot(ui, dot, running, 4.0);
                    ui.label(th.weak(format!(
                        "连发{} · 震动{} · 音频{}",
                        if running { "运行" } else { "暂停" },
                        if game_on { "开" } else { "关" },
                        if audio_on { "开" } else { "关" },
                    )));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(th.hint_text("顶栏可返回"));
                    });
                });
            });
    }

    /* ═══════════════════ 自绘窗口标题栏 (无边框窗口) ═══════════════════ */

}

/// 极简小窗专用紧凑卡片：完全复用 `th.card` 的底色、描边、阴影与 `RADIUS_CARD` 圆角，仅收紧内边距。
fn mini_card(ui: &mut egui::Ui, th: &Theme, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE
        .fill(th.card)
        .stroke(egui::Stroke::new(1.0, th.stroke))
        .shadow(if th.dark {
            egui::epaint::Shadow::NONE
        } else {
            egui::epaint::Shadow {
                offset: [0, 2],
                blur: 6,
                spread: 0,
                color: egui::Color32::from_black_alpha(18),
            }
        })
        .corner_radius(egui::CornerRadius::same(theme::RADIUS_CARD))
        .inner_margin(egui::Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            add(ui);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::gui::headless::{HeadlessGui, HeadlessOptions};

    #[test]
    fn minimal_mode_renders_aligned_dark_and_light_frames() {
        for (dark, job, suffix) in [
            (false, false, "light-general"),
            (true, false, "dark-general"),
            (false, true, "light-job"),
            (true, true, "dark-job"),
        ] {
            let mut cfg = AppConfig::default();
            cfg.dark_mode = dark;
            cfg.guide_seen = true;
            cfg.minimal_mode = true;
            cfg.classic_mode = false;
            cfg.dfo_player = true;
            cfg.minimal_vib_preset_job = job;
            cfg.audio_haptics.enabled = true;
            cfg.audio_haptics.whitelist_enabled = true;

            let out_dir = std::env::var("SORAHK_MINIMAL_SHOT_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::env::temp_dir().join("sorahk_minimal_test"));
            let opts = HeadlessOptions {
                width: 430.0,
                height: 520.0,
                pixels_per_point: 1.0,
                out_dir,
            };
            let mut app = HeadlessGui::new(cfg, opts).expect("build headless minimal");
            app.gui.skip_first_run_for_shot();
            app.gui.set_prewarmed_textures(None, None, dark);
            app.gui
                .backend
                .set_audio_algorithm_mode(crate::state::audio_state::AUDIO_ALGO_E);
            let out = app.warmup(4);
            let rgb = app.headless.rasterize(&out);
            assert_eq!(rgb.len(), 430 * 520 * 3);
            if std::env::var("SORAHK_MINIMAL_SHOT_DIR").is_ok() {
                app.headless
                    .shot(&out, &format!("minimal-{suffix}"))
                    .expect("write minimal shot");
            }
        }
    }
}
