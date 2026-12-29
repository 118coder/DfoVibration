//! 手柄页主体: 页面入口/鼠标映射弹窗/状态栏/总览/SVG 渲染 —— 原 682-1312 + 1115 区段, C3 归位。

use crate::gui::SorahkGui;
use crate::gui::theme::{self, Theme};
use crate::gui::types::GpFlow;
use eframe::egui;
use super::*;
impl SorahkGui {
    /// ★v22.0: 交互全部由 [`GpFlow`] 状态机驱动 (唯一真相)。
    /// 输入边沿 (手柄实时按键 / 键盘捕获) 在 `handle_gamepad_flow` 里处理, 本函数只渲染。
    pub(in crate::gui) fn render_gamepad_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        /* ★v24.0: 首次进入手柄页 → 把旧备注 (`手柄·X`) 迁移为系统备注 (`手柄X（系统）`),
         * 触发键/目标键原样保留 (会话内一次)。
         * ★R2.14: 迁移写 backend 权威配置, 有变更才落盘热重载 (与旧一致)。 */
        if !self.gp_cleanup_done {
            self.gp_cleanup_done = true;
            let changed = self
                .backend
                .update_config(crate::ui_api::Commit::Memory, migrate_slot_notes)
                .unwrap_or(false);
            if changed {
                let _ = self
                    .backend
                    .update_config(crate::ui_api::Commit::Reload, |_| {});
            }
        }
        /* ★R2.22: 按"正在识别的手柄"自动切换图形布局。
         * 手柄页识别到 PS5 (054C:0CE6/0DF2) → DualSense 图; NS Pro (057E:2009) → NS 图;
         * 其余/未识别 → Xbox 图 (保持旧行为)。停止识别后回到 Xbox。 */
        let detected = self
            .backend
            .live_hid_pad()
            .map(|(v, p)| layout::PadLayout::from_vid_pid(v, p))
            .unwrap_or(layout::PadLayout::Xbox);
        if detected != self.gamepad_layout {
            self.gamepad_layout = detected;
            self.gamepad_texture = None; // 触发下方按新布局重载
        }

        /* ★v24.36: 纹理为懒加载; ★R2.22: 主题或布局变了都重建对应变体。 */
        let tex_key_ok = self.gamepad_texture.is_some() && self.gamepad_texture_dark == self.dark_mode;
        if !tex_key_ok {
            self.gamepad_texture =
                load_gamepad_texture_for(ctx, self.gamepad_layout, self.dark_mode);
            self.gamepad_texture_dark = self.dark_mode;
        }
        let th = Theme::new(self.dark_mode);

        /* ★v22.0: 顶部识别状态条 + 就近提示 + 步骤引导 (一步一步来) */
        self.render_gamepad_status_bar(ui, &th);
        self.pad_brand_line(ui, &th);

        /* ★v24.8 排版重构: 两栏改用**显式宽度**约束。
         * 旧版右栏 `set_min_width(ui.available_width())` 在水平布局里会把整行撑破窗口 →
         * 整页出现横向滚动条 → 底部 chips 的 horizontal_wrapped 失去换行宽度被截断。 */
        th.card(ui, None, |ui| {
            let total_w = ui.available_width();
            let sp = theme::SP_L;
            let left_w = (total_w * 0.5).clamp(300.0, 400.0);
            let right_w = (total_w - left_w - sp).max(260.0);
            ui.horizontal_top(|ui| {
                // 左: 手柄图 + 热点 (横版构图; 宽度显式给定, 高度按原图比例)
                ui.vertical(|ui| {
                    ui.set_min_width(left_w);
                    ui.set_max_width(left_w);
                    let display_h = left_w * (SVG_SIZE.y / SVG_SIZE.x);
                    let clicked_slot =
                        self.render_gamepad_svg(ui, egui::vec2(left_w, display_h), &th);
                    /* 确认/删除等待态不响应改选, 避免打断用户确认 */
                    if let Some(id) = clicked_slot
                        && !self.gp_flow.is_busy()
                    {
                        self.select_slot_autostep(id);
                    }
                });

                ui.add_space(sp);

                // 右: 分步面板 (宽度显式给定 → 内部长文本才会正常换行)
                ui.vertical(|ui| {
                    ui.set_min_width(right_w);
                    ui.set_max_width(right_w);
                    self.render_gamepad_slot_panel(ui, &th);
                });
            });
        });

        self.render_gamepad_overview(ui, &th);
        /* ★v24.37: 手柄组合键面板 (列表 + 捕获/确认流程) */
        self.render_gamepad_chord_panel(ui, &th);
        self.render_mouse_map_dialog(ctx, &th);
    }

    /// ★v21.9: 「鼠标映射」小弹窗 —— 明确选择【方向/滚动/点击】, 不再靠鼠标捕获 (避免污染)。
    /// ★v24.40: 补上缺失的【方向】(鼠标移动 8 向 —— 摇杆当鼠标的核心用法);
    /// 移除无效的「左滚/右滚」(引擎滚轮目标只有上/下, 选了会导致映射加载失败);
    /// 排版重排: 徽章标题 + 分区小标题 + 统一按钮网格。
    pub(super) fn render_mouse_map_dialog(&mut self, ctx: &egui::Context, th: &Theme) {
        if !self.gamepad_mouse_menu {
            return;
        }
        let Some(slot_id) = self.gp_flow.slot() else {
            self.gamepad_mouse_menu = false;
            return;
        };
        let Some(slot) = get_slot(slot_id) else {
            self.gamepad_mouse_menu = false;
            return;
        };
        let mut close = false;
        let mut pick: Option<&'static str> = None;
        egui::Window::new("mouse_map_dialog")
            .id(egui::Id::new("gamepad_mouse_map_dialog"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(th.surface)
                    .corner_radius(egui::CornerRadius::same(14))
                    .stroke(egui::Stroke::new(1.0, th.stroke)),
            )
            .show(ctx, |ui| {
                ui.set_min_width(236.0);
                /* 标题行: 徽章 + 槽位名 + 右侧 ✕ (★v24.40b 视觉重制, ui-ux-pro-max) */
                ui.horizontal(|ui| {
                    th.badge(ui, "鼠标映射", th.accent_text, th.accent_soft);
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(layout::label(self.gamepad_layout, slot))
                            .size(15.0)
                            .strong()
                            .color(th.title),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::gui::widgets::icon_x(ui, th).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(10.0);

                /* ── 方向: 3×3 方位罗盘 (46px 方格 + 图标, 中心 = 装饰鼠标) ──
                 * ★v24.40c: 固定宽度容器 + Align::Center → 罗盘水平居中
                 * (horizontal_centered 会占满可用宽度把 Window 撑爆, 禁用) */
                let cell = 46.0;
                let gap = 5.0;
                let row_w = 3.0 * cell + 2.0 * gap; // 148
                use egui_phosphor::variants::regular as ic;
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.label(th.weak("方向 · 移动"));
                });
                ui.add_space(4.0);
                let compass = [
                    [
                        (ic::ARROW_UP_LEFT, "MOUSE_UP_LEFT"),
                        (ic::ARROW_UP, "MOUSE_UP"),
                        (ic::ARROW_UP_RIGHT, "MOUSE_UP_RIGHT"),
                    ],
                    [
                        (ic::ARROW_LEFT, "MOUSE_LEFT"),
                        (ic::MOUSE_SIMPLE, ""),
                        (ic::ARROW_RIGHT, "MOUSE_RIGHT"),
                    ],
                    [
                        (ic::ARROW_DOWN_LEFT, "MOUSE_DOWN_LEFT"),
                        (ic::ARROW_DOWN, "MOUSE_DOWN"),
                        (ic::ARROW_DOWN_RIGHT, "MOUSE_DOWN_RIGHT"),
                    ],
                ];
                let dir_names = [
                    ["↖ 左上移动", "↑ 向上移动", "↗ 右上移动"],
                    ["← 向左移动", "", "→ 向右移动"],
                    ["↙ 左下移动", "↓ 向下移动", "↘ 右下移动"],
                ];
                let compass_pad = ((ui.available_width() - row_w) * 0.5).max(0.0);
                for (r, row) in compass.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(compass_pad);
                        for (c, (glyph, key)) in row.iter().enumerate() {
                            let tip = dir_names[r][c].to_string();
                            if key.is_empty() {
                                /* 中心装饰格: 受控的鼠标 (不可点) */
                                let _ = mouse_key_cell(
                                    ui,
                                    th,
                                    glyph,
                                    cell,
                                    false,
                                    "用摇杆控制这只鼠标".to_string(),
                                );
                            } else if mouse_key_cell(ui, th, glyph, cell, true, tip) {
                                pick = Some(key);
                            }
                            if c < 2 {
                                ui.add_space(gap);
                            }
                        }
                    });
                    ui.add_space(gap);
                }
                ui.add_space(8.0);

                /* ── 滚动 / 点击: 图标 + 文字宽格 ── */
                ui.label(th.weak("滚动 · 点击"));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for (glyph, label, key, tip) in [
                        (ic::MOUSE_SCROLL, "上滚", "SCROLL_UP", "滚轮向上"),
                        (ic::MOUSE_SCROLL, "下滚", "SCROLL_DOWN", "滚轮向下"),
                        (ic::MOUSE_LEFT_CLICK, "左键", "LBUTTON", "鼠标左键"),
                        (ic::MOUSE_RIGHT_CLICK, "右键", "RBUTTON", "鼠标右键"),
                        (ic::MOUSE_MIDDLE_CLICK, "中键", "MBUTTON", "鼠标中键"),
                    ] {
                        if mouse_key_cell_wide(ui, th, glyph, label, 76.0, tip.to_string()) {
                            pick = Some(key);
                        }
                        ui.add_space(gap);
                    }
                });
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(th.hint_text("选一个即加入这个键位的映射"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(th.ghost_button("关闭")).clicked() {
                            close = true;
                        }
                    });
                });
            });
        if let Some(key) = pick {
            /* ★v24.0: 映射必须已由校对创建 */
            let mapped = self
                .backend
                .with_config(|c| find_slot_mapping_index(c, slot).is_some());
            if mapped {
                /* ★R2.14: 一次 Reload 提交 (追加目标 + 落盘 + 热重载) */
                let _ = self
                    .backend
                    .update_config(crate::ui_api::Commit::Reload, |c| {
                        crate::gui::gamepad_mapping::add_slot_target(c, slot, key.to_string());
                    });
                self.set_gamepad_toast(format!("已设置: {} → {key}", layout::label(self.gamepad_layout, slot)));
            } else {
                self.set_gamepad_warn("这个键还没校对 — 请先点「快速校对手柄按键」");
            }
            self.gp_flow = GpFlow::Selected { slot: slot.id };
            close = true;
        }
        if close {
            self.gamepad_mouse_menu = false;
        }
    }

    /// ★v22.0: 手柄页顶部状态区 —— 识别状态条 + 就近警告 + 成功提示 + 步骤引导。
    /// 每一步只讲一件事; 识别开关于此处显式可见/可停 (取代旧的"取消即退出识别")。
    pub(super) fn render_gamepad_status_bar(&mut self, ui: &mut egui::Ui, th: &Theme) {
        /* 提示自动淡出 */
        let now = std::time::Instant::now();
        if let Some(until) = self.gamepad_toast_until
            && now > until
        {
            self.gamepad_toast = None;
            self.gamepad_toast_until = None;
        }
        if let Some(until) = self.gamepad_warn_until
            && now > until
        {
            self.gamepad_warn = None;
            self.gamepad_warn_until = None;
        }

        /* ① 识别状态条: 一眼看到"现在识别的是哪台手柄", 并显式提供停止入口 */
        let identified = self.backend.live_hid_pad().is_some();
        let device_name = self
            .live_pad()
            .map(|p| p.device_name)
            .or_else(|| self.raw_hid_status.clone());
        th.panel(ui, None, |ui| {
            ui.horizontal(|ui| {
                if identified {
                    let name = device_name.unwrap_or_else(|| "手柄".to_string());
                    /* ★v24.0: 已校对过 (存在系统备注映射) 的设备直接标绿, 方便识别
                     * ★R2.14: 从 backend 现查 (一次只读借用) */
                    let calibrated = self.backend.with_config(|c| {
                        crate::gui::gamepad_mapping::SLOTS
                            .iter()
                            .any(|s| find_slot_mapping_index(c, s).is_some())
                    });
                    let text = if calibrated {
                        format!("🎮 已校对 · 识别中: {name}")
                    } else {
                        format!("🎮 识别中: {name}")
                    };
                    ui.label(
                        egui::RichText::new(text)
                            .size(13.0)
                            .strong()
                            .color(th.good),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(th.secondary_button("停止识别"))
                            .on_hover_text("停止读取手柄, 回到初始状态")
                            .clicked()
                        {
                            self.stop_identify();
                        }
                        if !matches!(self.gp_flow, GpFlow::Calibrate { .. })
                            && ui
                                .add(th.primary_button("快速校对手柄按键"))
                                .on_hover_text(
                                    "新手先点这个: 按提示把手柄上全部热点校对一遍 (约 20 秒), 自动记住键位; 中途不能跳过
完整流程: ① 一键校对一次 → ② 手柄按键快速映射设/改键位 → ③ 有遗漏按同一个手柄键重设",
                                )
                                .clicked()
                        {
                            self.start_calibration();
                        }
                    });
                } else {
                    ui.label(
                        egui::RichText::new("🎮 未校对 / 未识别")
                            .size(13.0)
                            .strong()
                            .color(th.warn),
                    );
                    ui.label(th.hint_text("新手请点击下方「快速校对手柄按键」；老手可直接点图上的键"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        /* 空状态右栏已有唯一主按钮，避免顶部与主卡重复出现两个高亮主按钮。 */
                        if self.gp_flow != GpFlow::Idle {
                            if ui
                                .add(th.secondary_button("手柄按键快速映射"))
                                .on_hover_text("读取你的手柄, 之后按手柄上的键即可快速设置映射")
                                .clicked()
                            {
                                self.start_identify_first_pad();
                            }
                            if !matches!(self.gp_flow, GpFlow::Calibrate { .. })
                                && ui
                                    .add(th.primary_button("快速校对手柄按键"))
                                    .on_hover_text(
                                        "新手先点这个: 按提示把手柄上全部热点校对一遍 (约 20 秒), 自动记住键位; 中途不能跳过\n完整流程: ① 一键校对一次 → ② 手柄按键快速映射设/改键位 → ③ 有遗漏按同一个手柄键重设",
                                    )
                                    .clicked()
                            {
                                self.start_calibration();
                            }
                        }
                    });
                }
            });
            /* 就近警告 (如"还没识别手柄"): 错误提示就放在出错的入口旁边 */
            if let Some(w) = self.gamepad_warn.clone() {
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(format!("⚠ {w}"))
                        .size(12.0)
                        .color(th.warn),
                );
            }
            /* ★v24.9: 原「三步引导」独立一行已删 (一屏放下优先) —— 改挂在按钮悬停提示里 */
        });
        ui.add_space(theme::SP_XS);

        /* ② 成功提示 (纯成功反馈, 不再挂"退出识别"按钮) */
        if let Some(msg) = self.gamepad_toast.clone() {
            th.panel(ui, None, |ui| {
                ui.label(
                    egui::RichText::new(format!("✓ {msg}"))
                        .size(12.5)
                        .strong()
                        .color(th.good),
                );
            });
            ui.add_space(theme::SP_XS);
        }
        ui.add_space(theme::SP_XS);
    }

    /// 已配置手柄映射 chips 总览 (点击可跳选对应槽位)。
    /// ★v21.7d: 只列"已设目标键"的槽位 (真正生效的映射), 避免一堆未设目标的空映射把卡片撑爆;
    /// 已绑定触发键但还没设目标键的数量用一行提示带过。
    /// ★R2.14: 已配置槽位与目标键帧首从 backend 一次收集。
    pub(super) fn render_gamepad_overview(&mut self, ui: &mut egui::Ui, th: &Theme) {
        let (configured, pending_target) = self.backend.with_config(|c| {
            let mut configured: Vec<(usize, &'static str, String)> = Vec::new();
            let mut pending_target = 0usize;
            for s in SLOTS {
                if let Some(i) = find_slot_mapping_index(c, s) {
                    if c.mappings[i].target_keys.is_empty() {
                        pending_target += 1;
                    } else {
                        configured.push((s.id, layout::label(self.gamepad_layout, s), c.mappings[i].target_keys.join("+")));
                    }
                }
            }
            (configured, pending_target)
        });

        let title = "我设好的映射";
        let count_text = format!("{} 条", configured.len());
        let empty = configured.is_empty();

        th.card_with_actions(
            ui,
            Some(title),
            |ui| {
                th.badge(ui, &count_text, if empty { th.hint } else { th.accent_text }, if empty { th.faint } else { th.accent_soft });
                if pending_target > 0 {
                    ui.add_space(theme::SP_S);
                    ui.label(th.hint_text(format!(
                        "{pending_target} 个键还没设键盘键 (点手柄图上该键即可设置)"
                    )));
                } else if !configured.is_empty() {
                    ui.add_space(theme::SP_S);
                    ui.label(th.hint_text("点下面任一条可回去修改"));
                }
            },
            |ui| {
                if empty {
                    th.panel(ui, None, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(theme::SP_XS);
                            ui.label(egui::RichText::new("还没有可用的映射").size(13.0).strong().color(th.heading));
                            ui.label(th.hint_text(
                                "点左边手柄图上的按键，再按键盘上要代替的键，两步即可",
                            ));
                            ui.add_space(theme::SP_XS);
                        });
                    });
                    return;
                }
                /* ★v24.8: **手动按可见宽度分行** —— `horizontal_wrapped` 在父级宽度不受限时不会换行,
                 * 实机表现为 chips 一路向右溢出、被窗口裁掉。这里用 `clip_rect` 的有限宽度自行分行,
                 * 保证超出的 chip 一定落到下一行。 (★R2.14: 数据取自帧首收集) */
                let mut chips: Vec<(usize, String, String, bool)> = configured
                    .iter()
                    .map(|(slot_id, slot_label, targets)| {
                        let full = format!("{slot_label} → {targets}");
                        let label = theme::truncate_chars(&full, 14);
                        (
                            *slot_id,
                            label,
                            full,
                            self.gp_selected_slot() == Some(*slot_id),
                        )
                    })
                    .collect();

                let clip_w = ui.clip_rect().width();
                let avail_w = ui.available_width();
                let finite = |v: f32| v.is_finite() && v > 0.0;
                let wrap_w = {
                    let cap = if finite(clip_w) { clip_w - 28.0 } else { avail_w };
                    if finite(avail_w) { avail_w.min(cap) } else { cap }
                }
                .max(160.0);

                let font = egui::FontId::proportional(11.0);
                /* 先量每条 chip 宽度 (与渲染同字号) */
                let widths: Vec<f32> = chips
                    .iter()
                    .map(|c| {
                        ui.painter()
                            .layout_no_wrap(c.1.clone(), font.clone(), egui::Color32::WHITE)
                            .size()
                            .x
                            + 23.0 /* 内边距 9×2 + 行内间距 5 (实测值) */
                    })
                    .collect();
                let spacing = 5.0_f32;
                let n = chips.len();
                let total: f32 =
                    widths.iter().sum::<f32>() + spacing * n.saturating_sub(1) as f32;
                let rows_needed = ((total / wrap_w).ceil() as usize).max(1);
                let mut rows: Vec<Vec<usize>> = Vec::new();
                if rows_needed <= 1 {
                    rows.push((0..n).collect());
                } else if rows_needed == 2 {
                    /* ★v24.9: 两行**平衡切分** (各占一半) —— 贪心填充会把最后一条挤到第三行,
                     * 明明总宽 ≤ 两行容量却多出一行 (实机 20 条时出现过「+1」)。 */
                    let target = total / 2.0;
                    let mut cur = Vec::new();
                    let mut w = 0.0_f32;
                    for i in 0..n {
                        if !cur.is_empty() && rows.is_empty() && w + widths[i] > target {
                            rows.push(std::mem::take(&mut cur));
                            w = 0.0;
                        }
                        cur.push(i);
                        w += widths[i] + spacing;
                    }
                    if !cur.is_empty() {
                        rows.push(cur);
                    }
                } else {
                    /* 超过两行 (槽位上限 24, 通常到不了): 填满两行, 其余并成「+N」保持高度恒定 */
                    let mut cur = Vec::new();
                    let mut w = 0.0_f32;
                    for i in 0..n {
                        if rows.len() < 2 && !cur.is_empty() && w + widths[i] > wrap_w {
                            rows.push(std::mem::take(&mut cur));
                            w = 0.0;
                        }
                        cur.push(i);
                        w += widths[i] + spacing;
                    }
                    if !cur.is_empty() {
                        if rows.len() < 2 {
                            rows.push(cur);
                        } else {
                            let extra = cur.len();
                            chips.push((
                                usize::MAX,
                                format!("+{extra}"),
                                format!("还有 {extra} 条映射, 未在本卡显示"),
                                false,
                            ));
                            let last = rows.len() - 1;
                            rows[last].push(chips.len() - 1);
                        }
                    }
                }

                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                        for &i in &row {
                            let (slot_id, label, full, selected) = &chips[i];
                            let (fg, bg) = if *selected {
                                /* ★v5 配色: 选中映射块改用深档主色 (白字 5.5:1) ——
                                 * 亮档强调色作大面积饱和填充会发飘。 */
                                (egui::Color32::WHITE, th.btn_primary)
                            } else {
                                (th.target_fg, th.target_bg)
                            };
                            let resp =
                                th.badge_clickable_sized(ui, label, fg, bg, 11.0)
                                .on_hover_text(full.clone());
                            if *slot_id != usize::MAX && resp.clicked() && !self.gp_flow.is_busy() {
                                /* 捕获/确认中不响应跳转, 保证流程不被带偏 */
                                self.gp_flow = GpFlow::Selected { slot: *slot_id };
                            }
                        }
                    });
                }
            },
        );
    }

    /// 绘制手柄图与热点, 返回被点击的槽位 id。
    pub(super) fn render_gamepad_svg(
        &mut self,
        ui: &mut egui::Ui,
        desired_size: egui::Vec2,
        th: &Theme,
    ) -> Option<usize> {
        let (rect, _) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
        let painter = ui.painter();

        if let Some(texture) = &self.gamepad_texture {
            painter.image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "手柄图片加载失败",
                egui::FontId::proportional(14.0),
                th.hint,
            );
        }

        let mut clicked = None;
        let selected_id = self.gp_selected_slot();
        let live_state = self.backend.live_hid_state();
        /* ★v22.0: 捕获高亮来自状态机 (AwaitKb/AwaitPad) */
        let capture_slot = match &self.gp_flow {
            GpFlow::AwaitKb { slot, .. } | GpFlow::AwaitPad { slot } => Some(*slot),
            _ => None,
        };
        // 捕获等待态: 各槽位独立雷达动画 (见下方 is_capturing 分支)

        /* ★R2.22: 热点坐标按当前手柄布局取 (三套 SVG 按钮位置不同)。
         * 槽位 id / kind / 配置键不变, 只换坐标与标签 —— 用户映射不丢。 */
        let current_slots = layout::slots_for(self.gamepad_layout);
        for slot in &current_slots {
            let (center, radius) = hotspot_rect(rect, slot);
            let hit_rect = egui::Rect::from_center_size(
                center,
                egui::vec2(radius * 2.0, radius * 2.0),
            );
            let id = ui.id().with("gamepad_hotspot").with(slot.id);
            let response = ui.interact(hit_rect, id, egui::Sense::click());
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            let is_selected = selected_id == Some(slot.id);
            let is_capturing = matches!(capture_slot, Some(cid) if cid == slot.id);
            let (base_r, base_g, base_b) = slot.kind.base_rgb();
            let slot_col = |a: u8| egui::Color32::from_rgba_unmultiplied(base_r, base_g, base_b, a);
            /* ★R2.14: 槽位是否已配置从 backend 现查 (每槽一次只读借用, 无写) */
            let configured = self
                .backend
                .with_config(|c| find_slot_mapping_index(c, slot).is_some());
            let is_click = matches!(slot.kind, SlotKind::StickClick);

            // 悬停/选中/捕获的放大动画 (150ms 缓动)
            let hot = is_capturing || is_selected || response.hovered();
            let scale = 1.0 + 0.10 * ui.ctx().animate_bool_with_time(
                ui.id().with("gamepad_hotspot_anim").with(slot.id),
                hot,
                0.15,
            );
            let r_eff = radius * scale;

            /* ★v20.2: 摇杆按下 (StickClick) 热点恢复显示 —— 与其余槽位同款
             * 玻璃底+主环+中心点 (09-08 曾改隐形热点, 用户要求加回) */
            if is_capturing {
                /* 捕获态: 雷达扩散环 + 琥珀主环 */
                let phase = (ui.ctx().input(|i| i.time) * 1.6) % 1.0;
                painter.circle_stroke(
                    center,
                    r_eff * (1.05 + 0.40 * phase as f32),
                    egui::Stroke::new(
                        2.0,
                        egui::Color32::from_rgba_unmultiplied(
                            255,
                            190,
                            60,
                            (190.0 * (1.0 - phase as f32)) as u8,
                        ),
                    ),
                );
                painter.circle_filled(center, r_eff, egui::Color32::from_rgba_unmultiplied(255, 190, 60, 60));
                painter.circle_stroke(center, r_eff, egui::Stroke::new(2.2, egui::Color32::from_rgb(255, 200, 80)));
            } else {
                /* ★v21.7b 实体手柄实时按下: 亮色填充 + 白环 (最醒目, 一眼看出按了哪个键) */
                let live = live_state
                    .as_ref()
                    .is_some_and(|l| self.gp_slot_is_live(slot.id, l));
                if live {
                    painter.circle_filled(
                        center,
                        r_eff * 1.45,
                        slot_col(if th.dark { 120 } else { 90 }),
                    );
                    painter.circle_filled(center, r_eff, slot_col(245));
                    painter.circle_stroke(
                        center,
                        r_eff,
                        egui::Stroke::new(2.6, egui::Color32::WHITE),
                    );
                    painter.circle_filled(center, r_eff * 0.15, egui::Color32::WHITE);
                } else {
                /* 悬停/选中: 外柔光 */
                if hot {
                    painter.circle_filled(center, r_eff * 1.5, slot_col(if is_selected { 55 } else { 40 }));
                }
                /* 玻璃底 (深机身增透, 亮机身轻压暗) */
                painter.circle_filled(
                    center,
                    r_eff,
                    if th.dark {
                        egui::Color32::from_black_alpha(64)
                    } else {
                        egui::Color32::from_black_alpha(30)
                    },
                );
                /* 主环: 选中=强调色 / 已配置=类色实线 / 空槽=类色细线 */
                painter.circle_stroke(
                    center,
                    r_eff,
                    if is_selected {
                        egui::Stroke::new(2.6, th.accent)
                    } else if configured {
                        egui::Stroke::new(2.0, slot_col(235))
                    } else {
                        egui::Stroke::new(1.4, slot_col(125))
                    },
                );
                /* 中心点 (单字符槽位与摇杆按下; Back/Start 保留文字空间) */
                if slot.short.chars().count() == 1 || is_click {
                    painter.circle_filled(
                        center,
                        r_eff * 0.15,
                        if is_selected {
                            th.accent
                        } else {
                            slot_col(if configured { 255 } else { 140 })
                        },
                    );
                }
                }
            }

            /* 短标签 (方向箭头/肩键文字) 带微投影; ABXY 面键与 Back/Start 系统键
             * 圈内不绘字 (2026-09-08 用户要求留白); 摇杆按下 short 为空天然不绘 */
            if !slot.short.is_empty()
                && !is_click
                && !matches!(slot.kind, SlotKind::Button | SlotKind::System)
            {
                let font_size = match slot.short.chars().count() {
                    1 => 13.0,
                    2 => 9.5,
                    _ => 8.5,
                };
                let tcol = if is_capturing
                    || is_selected
                    || response.hovered()
                    || live_state
                        .as_ref()
                        .is_some_and(|l| self.gp_slot_is_live(slot.id, l))
                {
                    egui::Color32::WHITE
                } else if configured {
                    slot_col(255)
                } else if th.dark {
                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 190)
                } else {
                    egui::Color32::from_rgba_unmultiplied(58, 65, 82, 235)
                };
                painter.text(
                    center + egui::vec2(0.0, 1.0),
                    egui::Align2::CENTER_CENTER,
                    slot.short,
                    egui::FontId::proportional(font_size),
                    egui::Color32::from_black_alpha(if th.dark { 130 } else { 60 }),
                );
                painter.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    slot.short,
                    egui::FontId::proportional(font_size),
                    tcol,
                );
            }

            response.clone().on_hover_text(format!(
                "{} — 点它开始配置 (或直接按手柄上这个键)",
                slot.label
            ));

            if response.clicked() {
                clicked = Some(slot.id);
            }
        }

        clicked
    }
}

/// ★v24.40b 键位格: 方形可点单元 (图标居中), hover 强调 —— 鼠标映射弹窗专用。
/// 色板全部取自 [`Theme`] 令牌 (色板单点纪律)。`enabled=false` 时为装饰格。
fn mouse_key_cell(
    ui: &mut egui::Ui,
    th: &Theme,
    glyph: &str,
    size: f32,
    enabled: bool,
    tip: String,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let hovered = enabled && resp.hovered();
    let fill = if hovered { th.accent_soft } else { th.faint };
    let stroke_c = if hovered { th.accent } else { th.stroke };
    let fg = if hovered { th.accent_text } else { th.title };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(10), fill);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(10),
        egui::Stroke::new(if hovered { 1.4 } else { 1.0 }, stroke_c),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(size * 0.42),
        if enabled { fg } else { th.hint },
    );
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !tip.is_empty() {
        resp.on_hover_text(tip)
    } else {
        resp
    }
    .clicked()
}

/// ★v24.40b 宽格: 图标 + 文字 (滚动/点击), hover 强调。
fn mouse_key_cell_wide(
    ui: &mut egui::Ui,
    th: &Theme,
    glyph: &str,
    label: &str,
    w: f32,
    tip: String,
) -> bool {
    let h = 30.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered { th.accent_soft } else { th.faint };
    let stroke_c = if hovered { th.accent } else { th.stroke };
    let fg = if hovered { th.accent_text } else { th.title };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(8), fill);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(8),
        egui::Stroke::new(if hovered { 1.4 } else { 1.0 }, stroke_c),
        egui::StrokeKind::Inside,
    );
    let icon_x = rect.min.x + 16.0;
    ui.painter().text(
        egui::pos2(icon_x, rect.center().y),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(14.0),
        fg,
    );
    ui.painter().text(
        egui::pos2(icon_x + 14.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.5),
        fg,
    );
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !tip.is_empty() {
        resp.on_hover_text(tip)
    } else {
        resp
    }
    .clicked()
}

