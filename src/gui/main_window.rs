//! Main window implementation and rendering logic.

use crate::gui::SorahkGui;
use crate::gui::about_dialog::render_about_dialog;
use crate::gui::theme::{self, Theme};
use crate::gui::widgets;
use crate::gui::types::Page;
use crate::state::NotificationEvent;
use eframe::egui;

/// Cached frame state to avoid repeated atomic operations.
pub(super) struct FrameState {
    pub(super) is_paused: bool,
    pub(super) worker_count: usize,
    pub(super) should_exit: bool,
}


impl eframe::App for SorahkGui {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_ctx(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        /* ★v24.19b 手柄隐藏暂时下线 (2026-09-14 用户决策: 代码整体注释, 避免影响主功能)。
         * 原"退出前恢复 HidHide 驱动原状"块注释; 用户配置无遗留快照 (驱动状态实测 S0)。 */
        // if self.hidhide.is_on() || self.config.hidhide_snapshot.is_some() {
        //     self.hidhide.disable(&mut self.config);
        // }
        /* ★v24.18 用户要求"退出时的模式记忆": 极简/经典/完整在切换时本来就会落盘,
         * 这里在**真正退出**时再兜底存一次 (含窗口几何), 保证下次打开还是同一模式。
         * (点 x 只是收进托盘, 不会走到这里)
         * ★R2.14: 落盘+退出统一走 backend (backend.quit = flush_all + exit)。 */
        self.backend.quit();
        /* ★修复"退出后后台残留": eframe 的 on_exit 只是收尾回调, 主循环返回后
         * main() 自然结束。但 ui-keepalive 是 loop{} 无退出条件的游离线程, 它会
         * 一直持有渲染上下文并每 500ms 唤醒, 让进程无法被系统干净回收。
         * 这里在落盘完成后强制终止进程, 确保所有后台线程随进程一并结束。 */
        crate::util::UI_KEEPALIVE_STOP.store(true, std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(test))]
        std::process::exit(0);
    }
}

impl SorahkGui {
    /// ★R2.16 托盘隐藏态的一帧: 只判断「该不该恢复 / 该不该收缩工作集」, 不构建 UI。
    ///
    /// 与 `update_ctx` 的分工: 本函数绝不碰任何页面/弹窗/主题, 因此隐藏期间的每帧
    /// 成本 ≈ 一次 clear+swap。UI 状态 (选中页、编辑草稿、弹窗) 全部原样保留在
    /// `self` 里, 恢复后接着用。
    fn update_ctx_while_hidden(&mut self, ctx: &egui::Context) {
        use std::time::Duration;

        // 退出请求优先 (退出 = 全进程退出)
        if self.backend.should_exit() {
            self.backend.flush_all();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        /* 首次进入隐藏态: 放掉两张 SVG 纹理
         * (键盘 2240×840×4B = 7.5 MiB, 手柄 1090×802×4B = 3.5 MiB)。
         * `tex_prewarm_dark` 置空后, 恢复时 `ensure_texture_prewarm` 会在后台重渲染;
         * 且 usvg 解析树与系统字体库都是进程级 OnceLock 缓存, 重渲染只需 ~12ms,
         * 用户感知不到。 */
        if self.keyboard_texture.is_some() || self.gamepad_texture.is_some()
            || self.tex_prewarm_rx.is_some()
        {
            self.keyboard_texture = None;
            self.gamepad_texture = None;
            self.tex_prewarm_dark = None;
            self.tex_prewarm_rx = None;
        }

        /* 恢复入口: 托盘图标点击 → backend.take_show_window_request() */
        if self.backend.take_show_window_request() {
            self.restore_from_tray(ctx);
            return;
        }

        /* 隐藏满 10 秒 → 把工作集还给系统 (一次隐藏只做一次)。
         * 恢复时首次访问需要缺页调入 (一次性 100~300ms), 所以必须等满 10 秒;
         * 且恢复瞬间绝不调用, 免得"点托盘图标先卡一下"。 */
        if !self.tray_ws_trimmed
            && self
                .tray_hidden_at
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(10))
        {
            self.tray_ws_trimmed = true;
            crate::util::trim_working_set();
        }

        // 空转轮询: 恢复延迟 ≤200ms, 单帧成本只有一次 clear+swap
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    /// ★R2.16 从托盘隐藏态恢复主窗。
    fn restore_from_tray(&mut self, ctx: &egui::Context) {
        self.hidden_to_tray = false;
        self.tray_hidden_at = None;
        self.tray_ws_trimmed = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    /// 一帧 UI 的完整驱动逻辑, **不依赖 `eframe::Frame`**。
    ///
    /// `eframe::App::update` 直接转调这里; 无头渲染 (`gui::headless`) 也调用它,
    /// 因此截图路径与真实运行路径**是同一段代码** —— 不存在"截图版和真机版不一致"。
    /// ⚠ 新增 UI 逻辑请一律写在这个函数体内, 不要写回 `update`。
    pub(crate) fn update_ctx(&mut self, ctx: &egui::Context) {
        /* ★R2.16 托盘态门: 隐藏后**不构建任何 UI** —— 字体/图集/纹理都不再被触摸,
         * 每帧的布局/镶嵌/绘制整体跳过 (旧实现隐藏后照样 30fps 跑完整帧, 白烧 CPU)。
         *
         * 恢复入口只有一个: 托盘图标 → backend.take_show_window_request(),
         * 在该分支里消费。所以**不能**把重绘循环彻底停掉: 保留 200ms 空转轮询,
         * 恢复延迟 ≤200ms, 而空转一帧的成本只有一次 clear+swap (不构建 UI)。 */
        if self.hidden_to_tray {
            self.update_ctx_while_hidden(ctx);
            return;
        }

        // Cache frame state at the beginning to avoid repeated atomic operations
        let frame_state = FrameState {
            is_paused: self.backend.is_paused(),
            worker_count: self.backend.actual_worker_count(),
            should_exit: self.backend.should_exit(),
        };

        // Check if exit was requested at the very beginning
        if frame_state.should_exit {
            /* ★R2.14: 退出落盘统一走 backend —— 保存调度线程已静默 1s 落过盘,
             * 这里兜底补写脏数据 (语义同旧"退出前强制落盘")。 */
            self.backend.flush_all();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        /* ★R2.14: 滑杆去抖落盘已下沉 backend 保存调度线程 (静默 1s 原子写),
         * 旧的两段 GUI 去抖块废除。 */

        /* ★v24.36 性能: SVG 纹理后台预热 —— 键盘/手柄 SVG 的光栅化
         * (全系统字体扫描 + 2x 渲染 750 万像素) 从"首次进页那一帧"挪到后台线程,
         * 消除用户反馈的「切到连发映射页会卡一下」。此处只做非阻塞的启动与收编。 */
        self.ensure_texture_prewarm(ctx);
        self.poll_texture_prewarm();

        // Check for HID device activation requests
        if self.hid_activation_dialog.is_none() {
            let requests = self.backend.poll_hid_activation_requests();
            if let Some(request) = requests.first() {
                self.hid_activation_dialog =
                    Some(crate::gui::hid_activation_dialog::HidActivationDialog::new(
                        request.device_name.clone(),
                        request.device_handle,
                        request.vid,
                        request.pid,
                        request.usage_page,
                        request.usage,
                    ));
                // Record creation time for 100ms debounce
                self.hid_activation_creation_time = Some(std::time::Instant::now());
            }
        }

        // Render HID activation dialog if present
        if let Some(dialog) = &mut self.hid_activation_dialog {
            let is_debouncing = if let Some(creation_time) = self.hid_activation_creation_time {
                creation_time.elapsed().as_millis() < 200
            } else {
                false
            };

            if is_debouncing {
                while self
                    .backend
                    .try_hid_activation_data(dialog.device_handle())
                    .is_some()
                {
                    // Discard all data during debounce period
                }
            } else {
                while let Some(hid_data) = self
                    .backend
                    .try_hid_activation_data(dialog.device_handle())
                {
                    dialog.handle_hid_data(&hid_data);
                }
            }

            let should_close = dialog.render(ctx, self.dark_mode, &self.translations);

            if should_close {
                // Save baseline to config if successful
                if let Some(baseline) = dialog.get_baseline() {
                    crate::backend::BackendService::activate_hid_device(dialog.device_handle(), baseline.clone());

                    // Get device info for stable identifier (VID:PID:Serial)
                    if let Some((vid, pid, serial)) =
                        crate::backend::BackendService::get_device_info_for_handle(dialog.device_handle())
                    {
                        // Create device ID string using format: "VID:PID" or "VID:PID:Serial"
                        let device_id = if let Some(ref serial) = serial {
                            format!("{:04X}:{:04X}:{}", vid, pid, serial)
                        } else {
                            format!("{:04X}:{:04X}", vid, pid)
                        };

                        // Check if device already exists in config (avoid duplicates)
                        // ★R2.14: 配置写入走 backend (Save 档立即落盘)
                        let _ = self.backend.update_config(
                            crate::ui_api::Commit::Save,
                            |c| {
                                if !c
                                    .hid_baselines
                                    .iter()
                                    .any(|b| b.device_id == device_id)
                                {
                                    c.hid_baselines.push(crate::config::HidDeviceBaseline {
                                        device_id,
                                        baseline_data: baseline,
                                    });
                                }
                            },
                        );
                    }
                }

                // Clear activating device handle
                self.backend.clear_activating_device();
                self.hid_activation_dialog = None;
                self.hid_activation_creation_time = None;
            }
        }

        /* ★R2.16: 样式只在主题变化时应用一次。
         * `ctx.set_style` 会整份克隆 Style (含 text_styles 表 / visuals / spacing),
         * 旧写法每帧克隆一次纯属浪费。页面里的 `ui.style_mut()` 只改该 Ui 的局部副本,
         * 不会污染 ctx 的全局样式, 所以这里缓存住是安全的。 */
        if self.applied_style_dark != Some(self.dark_mode) {
            let style = if self.dark_mode {
                &self.cached_dark_style
            } else {
                &self.cached_light_style
            };
            ctx.set_style(style.clone());
            self.applied_style_dark = Some(self.dark_mode);
        }

        /* ★R2.16 待机降频 (三档, 只降「没人看」的档):
         *   聚焦            → 100ms  (与旧版完全一致, 手感/刷新率不变)
         *   失焦但可见      → 250ms  (数字仍在跳, 但不再 10fps 白烧 CPU)
         *   最小化到任务栏  → 500ms  (窗口根本看不见)
         * 隐藏到托盘另有专门分支 (update_ctx_while_hidden), 走不到这里。
         * 旧写法无条件 100ms, 是空闲 CPU 22.5% 的第二大来源。 */
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let interval_ms = if focused {
            100
        } else if minimized {
            500
        } else {
            250
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(interval_ms));

        // 上游 eframe/glow 偶发问题: 窗口在遮挡状态下启动/停留后, 重新可见时
        // DWM 无合成内容 (半透明/白帧), 需点击一次才恢复。
        // 检测后台→前台聚焦跳变, 强制重新展示窗口重建合成内容。
        if focused && !self.was_focused {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.request_repaint();
        }
        self.was_focused = focused;


        // Handle window visibility requests
        if self.backend.take_show_window_request() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        if self.backend.take_show_about_request() {
            self.show_about_dialog = true;
        }

        // Handle close dialog
        self.handle_close_dialog(ctx, &frame_state);

        // Show dialogs
        if self.show_settings_dialog {
            self.render_settings_dialog(ctx);
        }

        if self.show_about_dialog {
            render_about_dialog(
                ctx,
                self.dark_mode,
                &mut self.show_about_dialog,
                &self.translations,
            );
        }

        /* 设备管理弹窗: 渲染 + 偏好落盘 + 设备重新激活 —— 整段接线已抽到
         * `DeviceManagerDialog` 所在模块 (主版/简版共用同一份, 避免两处走偏)。 */
        if self.show_device_manager {
            let mut slot = self.device_manager_dialog.take();
            let should_close = self.render_device_manager_dialog(ctx, &mut slot);
            self.device_manager_dialog = slot;
            if should_close {
                self.show_device_manager = false;
                self.device_manager_dialog = None;
            }
        }

        // Handle mouse direction dialog
        if let Some(dialog) = &mut self.mouse_direction_dialog {
            let should_close = dialog.render(ctx, self.dark_mode, &self.translations);

            if should_close {
                if let Some(selected) = dialog.get_selected_direction() {
                    // Apply the selected direction
                    if let Some(idx) = self.mouse_direction_mapping_idx {
                        if self.show_settings_dialog {
                            // Editing existing mapping - add to existing target keys
                            if let Some(temp_config) = &mut self.temp_config
                                && let Some(mapping) = temp_config.mappings.get_mut(idx)
                            {
                                mapping.add_target_key(selected);
                            }
                        } else {
                            // ★v20.3: 连发页内联入口 (设置弹窗未开) — 直接写正式配置并热重载
                            // ★R2.14: 走 backend (Reload 档 = 落盘+热重载)
                            let _ = self.backend.update_config(
                                crate::ui_api::Commit::Reload,
                                |c| {
                                    if let Some(mapping) = c.mappings.get_mut(idx) {
                                        mapping.add_target_key(selected.clone());
                                    }
                                },
                            );
                        }
                    } else {
                        // New mapping - add to target keys list
                        self.new_mapping_target = selected.clone();
                        if !self.new_mapping_target_keys.contains(&selected) {
                            self.new_mapping_target_keys.push(selected);
                        }
                    }
                }
                self.mouse_direction_dialog = None;
                self.mouse_direction_mapping_idx = None;
            }
        }

        // Handle mouse scroll dialog
        if let Some(dialog) = &mut self.mouse_scroll_dialog {
            let should_close = dialog.render(ctx, self.dark_mode, &self.translations);

            if should_close {
                if let Some(selected) = dialog.get_selected_direction() {
                    if let Some(idx) = self.mouse_scroll_mapping_idx {
                        if self.show_settings_dialog {
                            if let Some(temp_config) = &mut self.temp_config
                                && let Some(mapping) = temp_config.mappings.get_mut(idx)
                            {
                                mapping.add_target_key(selected);
                            }
                        } else {
                            // ★v20.3: 连发页内联入口 (设置弹窗未开) — 直接写正式配置并热重载
                            // ★R2.14: 走 backend (Reload 档 = 落盘+热重载)
                            let _ = self.backend.update_config(
                                crate::ui_api::Commit::Reload,
                                |c| {
                                    if let Some(mapping) = c.mappings.get_mut(idx) {
                                        mapping.add_target_key(selected.clone());
                                    }
                                },
                            );
                        }
                    } else {
                        self.new_mapping_target = selected.clone();
                        if !self.new_mapping_target_keys.contains(&selected) {
                            self.new_mapping_target_keys.push(selected);
                        }
                    }
                }
                self.mouse_scroll_dialog = None;
                self.mouse_scroll_mapping_idx = None;
            }
        }

        // Handle switch key
        self.handle_keyboard_input(ctx);
        // ★v20.3: 预设切换键 (组合键切连发预设)
        self.handle_preset_switch_keys();

        // 手柄可视化页快速捕获 + 连发页内联编辑捕获（均在设置弹窗关闭时生效）
        if !self.show_settings_dialog {
            self.handle_gamepad_flow(ctx);
            self.handle_turbo_edit_capture(ctx);
            self.handle_sequence_step_capture(ctx);
            self.handle_preset_switch_capture(ctx);
        }

        // Render main content
        self.render_shell(ctx, &frame_state);

        /* ★v24.55 检查更新: 先拉快照/驱动浮窗计时, 再叠绘浮窗与面板
         * (放在 render_shell 之后 = 永远画在主界面之上, 但不占据任何布局)。 */
        self.tick_update();
        self.render_update_overlay(ctx);

        // Check exit
        if frame_state.should_exit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}


impl SorahkGui {

    /// Handles close dialog display and interaction logic.
    pub(super) fn handle_close_dialog(&mut self, ctx: &egui::Context, frame_state: &FrameState) {
        if ctx.input(|i| i.viewport().close_requested()) {
            if frame_state.should_exit {
                // Allow close
            } else if self.minimize_on_close {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);

                if !self.show_close_dialog {
                    self.show_close_dialog = true;
                    self.dialog_highlight_until = None;
                    // Restore window when showing close dialog
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                } else {
                    self.dialog_highlight_until =
                        Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
                    ctx.request_repaint();
                }
            }
        }

        if self.show_close_dialog {
            self.render_close_dialog(ctx);
        }
    }


    /// Renders the close confirmation dialog.
    pub(super) fn render_close_dialog(&mut self, ctx: &egui::Context) {
        let t = &self.translations;
        let th = self.theme();
        let should_highlight = self
            .dialog_highlight_until
            .map(|until| std::time::Instant::now() < until)
            .unwrap_or(false);

        if should_highlight {
            ctx.request_repaint();
        }

        let window = egui::Window::new("")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size([400.0, 300.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(th.card)
                    .corner_radius(egui::CornerRadius::same(20))
                    .stroke(if should_highlight {
                        egui::Stroke::new(3.0, th.warn)
                    } else {
                        egui::Stroke::NONE
                    })
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 10,
                        spread: 2,
                        color: egui::Color32::from_rgba_premultiplied(0, 0, 0, 40),
                    }),
            );

        window.show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(25.0);

                ui.label(
                    egui::RichText::new(t.close_window_title())
                        .size(22.0)
                        .strong()
                        .color(th.title),
                );

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(t.close_subtitle())
                        .size(13.0)
                        .italics()
                        .color(th.hint),
                );

                ui.add_space(30.0);

                let button_width = 320.0;
                let button_height = 32.0;
                let tray_enabled = self.backend.tray_available();

                if tray_enabled {
                    let minimize_btn = egui::Button::new(
                        egui::RichText::new(t.minimize_to_tray_button())
                            .size(14.0)
                            .color(egui::Color32::WHITE)
                            .strong(),
                    )
                    .fill(th.btn_primary)
                    .corner_radius(12.0);

                    if ui
                        .add_sized([button_width, button_height], minimize_btn)
                        .clicked()
                    {
                        self.show_close_dialog = false;
                        // 真正的托盘化: 隐藏窗口 (任务栏按钮消失, 只剩托盘图标)。
                        // 旧实现 Minimized(true) 只是最小化到任务栏, 且 winit 的
                        // set_minimized(false) 在 Win11 上恢复经常静默失效。
                        // 隐藏/显示 (Visible) 是 winit 可靠路径; 恢复另有托盘侧
                        // Win32 直连 (TrayIcon::restore_main_window) 双保险。
                        /* ★R2.16: 记账 + 计时。egui 的 ViewportInfo 没有 visible 字段,
                         * 不自己记的话下一帧根本不知道已经藏起来了 (会继续 30fps 跑完整帧)。*/
                        self.hidden_to_tray = true;
                        self.tray_hidden_at = Some(std::time::Instant::now());
                        self.tray_ws_trimmed = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    }

                    ui.add_space(12.0);
                }

                let exit_btn = egui::Button::new(
                    egui::RichText::new(t.exit_program_button())
                        .size(14.0)
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
                .fill(th.btn_danger)
                .corner_radius(12.0);

                if ui
                    .add_sized([button_width, button_height], exit_btn)
                    .clicked()
                {
                    self.show_close_dialog = false;
                    /* ★R2.14: 退出 = backend 落盘 + 通知运行线程收尾 */
                    self.backend.quit();
                    /* ★修复"退出后后台残留": 确认退出后立即终止进程, 不依赖
                     * ViewportCommand::Close → on_exit 的多帧传播 (任一环卡住
                     * 都会留下驻留进程)。落盘已在 quit() 内同步完成。 */
                    crate::util::UI_KEEPALIVE_STOP.store(true, std::sync::atomic::Ordering::Relaxed);
                    #[cfg(not(test))]
                    std::process::exit(0);
                }

                ui.add_space(12.0);

                let cancel_btn = egui::Button::new(
                    egui::RichText::new(t.cancel_close_button())
                        .size(13.0)
                        .color(th.btn_secondary_text),
                )
                .fill(th.btn_secondary)
                .corner_radius(10.0);

                if ui
                    .add_sized([button_width, button_height], cancel_btn)
                    .clicked()
                {
                    self.show_close_dialog = false;
                }

                ui.add_space(15.0);
            });
        });
    }


    /// Handles switch key input detection using GetAsyncKeyState.
    #[inline]
    pub(super) fn handle_keyboard_input(&mut self, _ctx: &egui::Context) {
        use crate::gui::ParsedSwitchKey;
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

        unsafe {
            match &self.parsed_switch_key {
                ParsedSwitchKey::None => (),

                ParsedSwitchKey::Single(vk) => {
                    let is_pressed = GetAsyncKeyState(*vk as i32) < 0;
                    let vk_bit = Self::vk_to_bit(*vk);
                    let was_pressed = (self.last_vk_state & vk_bit) != 0;

                    if is_pressed && !was_pressed {
                        self.last_vk_state |= vk_bit;
                        self.backend.handle_switch_key_toggle();
                    } else if !is_pressed {
                        self.last_vk_state &= !vk_bit;
                    }
                }

                ParsedSwitchKey::Combo { modifiers, keys } => {
                    let has_ctrl = (modifiers & 0b001) != 0;
                    let has_shift = (modifiers & 0b010) != 0;
                    let has_alt = (modifiers & 0b100) != 0;

                    let ctrl_pressed =
                        !has_ctrl || GetAsyncKeyState(0xA2) < 0 || GetAsyncKeyState(0xA3) < 0;
                    let shift_pressed =
                        !has_shift || GetAsyncKeyState(0xA0) < 0 || GetAsyncKeyState(0xA1) < 0;
                    let alt_pressed =
                        !has_alt || GetAsyncKeyState(0xA4) < 0 || GetAsyncKeyState(0xA5) < 0;

                    if crate::util::unlikely(!ctrl_pressed || !shift_pressed || !alt_pressed) {
                        return;
                    }

                    for &vk in keys {
                        let is_pressed = GetAsyncKeyState(vk as i32) < 0;
                        let vk_bit = Self::vk_to_bit(vk);
                        let was_pressed = (self.last_vk_state & vk_bit) != 0;

                        if is_pressed && !was_pressed {
                            self.last_vk_state |= vk_bit;

                            let all_down = keys.iter().all(|&k| GetAsyncKeyState(k as i32) < 0);

                            if all_down {
                                self.backend.handle_switch_key_toggle();
                                return;
                            }
                        } else if !is_pressed {
                            self.last_vk_state &= !vk_bit;
                        }
                    }
                }
            }
        }
    }


    /// ★v20.3: 预设切换键轮询 (全局热键, 游戏内也生效)。
    /// 冲突在保存时已校验 (预设互异 + 不撞连发切换键 + 不撞任何映射触发键); 此处只做
    /// 按压边缘检测 + 切换。
    ///
    /// ★v21.7: 键盘切换键仍在本线程用 `GetAsyncKeyState` 轮询; **手柄切换键**改由
    /// 输入线程 (XInput/RawInput) 全速检测, 经 `pending_preset_switches` 队列送回本线程
    /// 执行真正的切换 (落盘 + 热重载只能发生在 UI 线程)。
    pub(super) fn handle_preset_switch_keys(&mut self) {
        /* 1) 先取走输入线程排队的手柄切换请求 (FIFO) */
        for name in self.backend.take_pending_preset_switches() {
            self.switch_to_turbo_preset(&name);
        }

        // 长度和绑定在同一次读取中获取，避免两次锁之间预设被增删而下标越界。
        // 只复制真正需要本线程轮询的键盘项；手柄由输入线程处理。
        let states = &mut self.preset_switch_key_states;
        let entries = self.backend.with_config(|c| {
            if c.presets.len() != states.len() { *states = vec![false; c.presets.len()]; }
            let mut keys = Vec::new();
            for (i, preset) in c.presets.iter().enumerate() {
                let key = &preset.switch_key;
                if key.trim().is_empty() || crate::gui::utils::key_kind(key) == crate::gui::utils::KeyKind::Gamepad {
                    states[i] = false;
                } else {
                    keys.push((i, preset.name.clone(), key.clone()));
                }
            }
            keys
        });
        for (i, name, key) in entries {
            let pressed = Self::poll_switch_key_down(&key);
            let was = self.preset_switch_key_states[i];
            self.preset_switch_key_states[i] = pressed;
            if pressed && !was {
                self.switch_to_turbo_preset(&name);
            }
        }
    }

    /// ★R2.14: 旧 sync_preset_switch_bindings 已废除 —— 手柄类预设切换键绑定
    /// 由 backend 在构造与每次 `Commit::Reload` 时重建 (config_store::build_preset_bindings)。

    /// ★v20.3: 轮询一个组合键当前是否处于按下状态 (不含边缘检测)。
    fn poll_switch_key_down(key: &str) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        let parsed = Self::parse_switch_key(key);
        unsafe {
            match &parsed {
                crate::gui::ParsedSwitchKey::None => false,
                crate::gui::ParsedSwitchKey::Single(vk) => GetAsyncKeyState(*vk as i32) < 0,
                crate::gui::ParsedSwitchKey::Combo { modifiers, keys } => {
                    if keys.is_empty() {
                        return false;
                    }
                    let has_ctrl = (modifiers & 0b001) != 0;
                    let has_shift = (modifiers & 0b010) != 0;
                    let has_alt = (modifiers & 0b100) != 0;
                    (!has_ctrl || GetAsyncKeyState(0xA2) < 0 || GetAsyncKeyState(0xA3) < 0)
                        && (!has_shift || GetAsyncKeyState(0xA0) < 0 || GetAsyncKeyState(0xA1) < 0)
                        && (!has_alt || GetAsyncKeyState(0xA4) < 0 || GetAsyncKeyState(0xA5) < 0)
                        && keys.iter().all(|&k| GetAsyncKeyState(k as i32) < 0)
                }
            }
        }
    }


    /// Convert VK code to bit position using modulo mapping.
    /// Uses 16 bits to track key states with collision handling.
    #[inline(always)]
    pub(super) fn vk_to_bit(vk: u32) -> u16 {
        1u16 << (vk % 16)
    }


    /// 应用外壳: 顶栏 + 侧边栏导航 + 内容区 (现代桌面应用三段式)。
    pub(super) fn render_shell(&mut self, ctx: &egui::Context, frame_state: &FrameState) {
        let th = self.theme();
        /* ★R2.14: guide_seen 从 backend 读 */
        let guide_seen = self.backend.with_config(|c| c.guide_seen);

        /* 首次运行: 第 1 弹问「是否 DFO 玩家」→ (是) 第 1.5 弹问「S1 ACT / S4+ 新版」
         * → 第 2 弹使用说明; 非 DFO 玩家跳过版本询问; 「?」重跑完整流程 (旁路 guide_seen) */
        if (!guide_seen || self.first_run_rerun)
            && !self.dfo_ask_answered
            && !self.show_guide
        {
            self.render_dfo_ask_window(ctx);
        }
        if self.show_pro_ask {
            /* ★R2.22: 第 1.2 弹「您会进行专业的手柄参数调整吗?」(延迟一帧防穿透) */
            if self.modal_defer > 0 {
                self.modal_defer -= 1;
            } else {
                self.render_pro_ask_window(ctx);
            }
        }
        if self.show_edition_ask {
            /* ★v19: 延迟一帧渲染 —— 防 DFO 询问的同一次点击穿透到版本按钮 */
            if self.modal_defer > 0 {
                self.modal_defer -= 1;
            } else {
                self.render_edition_ask_window(ctx);
            }
        }
        if self.show_guide {
            /* ★v19: 延迟一帧渲染 —— 防版本询问的同一次点击穿透到"开始使用" */
            if self.modal_defer > 0 {
                self.modal_defer -= 1;
            } else {
                self.render_guide_window(ctx);
            }
        }

        /* ★v20.4 经典模式: 老宿主 820×600 单窗 (标题栏 + 三页签), 布局复刻 1.5 版。
         * 尺寸只设一次 + 最小 820×600 (可自由放大, 与老宿主 min_inner_size 一致);
         * 位置记忆 + 短暂锁存。 */
        if self.classic_mode {
            if self.normal_window_size.is_none() {
                // 进入经典时记录完整模式矩形 (退出恢复; 只在大窗时记录, 同极简)
                self.normal_was_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                if let Some(inner) = ctx.input(|i| i.viewport().inner_rect) {
                    if inner.width() > 600.0 {
                        self.normal_window_size = Some(inner.size());
                        if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                            let pos = outer.min;
                            let sz = inner.size();
                            self.normal_window_rect = Some((pos, sz));
                            /* ★R2.14: 窗口几何持久化走 backend (Save 档) */
                            let _ = self.backend.update_config(
                                crate::ui_api::Commit::Save,
                                |c| c.window_rect_normal = Some([pos.x, pos.y, sz.x, sz.y]),
                            );
                        }
                    }
                }
                if self.normal_was_maximized {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
                    crate::gui::classic_mode::CLASSIC_SIZE,
                ));
                /* 启动即经典: 与按钮进入同语义, 最小 900×600 (可放大) */
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(
                    crate::gui::classic_mode::CLASSIC_SIZE,
                ));
                /* 经典窗回到上次位置 (运行时记忆 → 配置持久化) + 位置锁存 */
                let classic = self.classic_window_rect.or_else(|| {
                    self.backend
                        .with_config(|c| c.window_rect_classic)
                        .map(|r| (egui::pos2(r[0], r[1]), egui::vec2(r[2], r[3])))
                });
                if let Some((pos, _)) = classic {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                    self.classic_pos_latch = 12;
                }
            } else {
                /* 记录矩形 (不强制尺寸: 老宿主可自由缩放, 下限由 MinInnerSize 保证) */
                let vp = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
                if let (Some(outer), Some(inner)) = vp {
                    self.classic_window_rect = Some((outer.min, inner.size()));
                    /* 位置锁存: 与 InnerSize 竞争丢失时持续校正 (最多 12 帧) */
                    if self.classic_pos_latch > 0 {
                        self.classic_pos_latch -= 1;
                        if let Some((pos, _)) = self.classic_window_rect {
                            if (outer.min.x - pos.x).abs() > 2.0
                                || (outer.min.y - pos.y).abs() > 2.0
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                            }
                        }
                    }
                }
            }
            egui::TopBottomPanel::top("top_bar")
                .frame(
                    egui::Frame::NONE
                        .fill(th.surface)
                        .inner_margin(egui::Margin::symmetric(10, 9)),
                )
                .show_separator_line(false)
                .show(ctx, |ui| {
                    self.render_classic_top_bar(ui, ctx);
                });
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::central_panel(&ctx.style())
                        .fill(th.bg)
                        .inner_margin(egui::Margin::same(16)),
                )
                .show(ctx, |ui| {
                    widgets::paint_top_glow(ui, &th);
                    egui::ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            self.render_classic_tabs(ui);
                            ui.add_space(theme::SP_M);
                            self.render_classic_content(ui, ctx, frame_state);
                        });
                });
            return;
        }

        /* 极简模式: 小窗 + 顶栏(返回/主题/预设) + 两个总开关 */
        if self.minimal_mode {
            // 进入极简时自动缩窗 (记录原尺寸/位置, 退出恢复; 100% 小窗兜底)
            if self.normal_window_size.is_none() {
                self.normal_was_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                /* 只在大窗 (>600px) 时记录原尺寸: 防止重复切换把小窗尺寸记成"原尺寸" */
                if let Some(inner) = ctx.input(|i| i.viewport().inner_rect) {
                    if inner.width() > 600.0 {
                        self.normal_window_size = Some(inner.size());
                        /* ViewportInfo 的 rect 已是逻辑坐标, 无需 DPI 换算 */
                        if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                            let pos = outer.min;
                            let sz = inner.size();
                            self.normal_window_rect = Some((pos, sz));
                            /* ★R2.14: 窗口几何持久化走 backend (Save 档) */
                            let _ = self.backend.update_config(
                                crate::ui_api::Commit::Save,
                                |c| c.window_rect_normal = Some([pos.x, pos.y, sz.x, sz.y]),
                            );
                        }
                    }
                }
                if self.normal_was_maximized {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(430.0, 520.0)));
                /* 极简窗回到上次的位置 (运行时记忆 → 配置持久化记忆) + 位置锁存 */
                let mini = self
                    .minimal_window_rect
                    .or_else(|| {
                        self.backend
                            .with_config(|c| c.window_rect_minimal)
                            .map(|r| (egui::pos2(r[0], r[1]), egui::vec2(r[2], r[3])))
                    });
                if let Some((pos, _)) = mini {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                    self.minimal_pos_latch = 12;
                }
            } else {
                /* 每帧校验小窗尺寸: 有概率丢 InnerSize 命令时兜底, 确保百分百小窗 */
                let _ppp = ctx.pixels_per_point();
                let vp = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
                if let (Some(outer), Some(inner)) = vp {
                    let sz = inner.size();
                    if (sz.x - 430.0).abs() > 1.5 || (sz.y - 520.0).abs() > 1.5 {
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(430.0, 520.0)));
                    }
                    self.minimal_window_rect = Some((outer.min, sz));
                    /* 位置锁存: 与 InnerSize 竞争丢失时持续校正 (最多 12 帧) */
                    if self.minimal_pos_latch > 0 {
                        self.minimal_pos_latch -= 1;
                        if let Some((pos, _)) = self.minimal_window_rect {
                            if (outer.min.x - pos.x).abs() > 2.0 || (outer.min.y - pos.y).abs() > 2.0 {
                                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                            }
                        }
                    }
                }
            }
            egui::TopBottomPanel::top("top_bar")
                .frame(
                    egui::Frame::NONE
                        .fill(th.surface)
                        .inner_margin(egui::Margin::symmetric(10, 6)),
                )
                .show_separator_line(false)
                .show(ctx, |ui| {
                    self.render_minimal_top_bar(ui, ctx);
                });
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::central_panel(&ctx.style())
                        .fill(th.bg)
                        .inner_margin(egui::Margin::symmetric(12, 8)),
                )
                .show(ctx, |ui| {
                    widgets::paint_top_glow(ui, &th);
                    egui::ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            self.render_minimal_page(ui, frame_state);
                        });
                });
            return;
        }

        /* 顶栏: 品牌 + 预设 + 图标按钮组 */
        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::NONE
                    .fill(th.surface)
                    .inner_margin(egui::Margin::symmetric(14, 9)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                self.render_top_bar(ui, ctx, frame_state);
            });

        /* 侧边栏: 页面导航 + 底部全局状态 */
        egui::SidePanel::left("nav_rail")
            .exact_width(188.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(th.surface)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                self.render_nav_rail(ui, frame_state);
            });

        /* 内容区: 每页独立滚动 */
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(th.bg)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                widgets::paint_top_glow(ui, &th);
                widgets::page_header(ui, &th, self.active_page.title(), self.active_page.hint());
                // DFO 功能关闭/智能模式时不可达页签回退（与导航过滤同一判定）
                let (dfo_player, smart_mode) = self
                    .backend
                    .with_config(|c| (c.dfo_player, c.dfo_smart_mode));
                if !self.active_page.visible_for(dfo_player, smart_mode) {
                    self.active_page = if dfo_player && smart_mode {
                        Page::DfoSmart
                    } else {
                        Page::Gamepad
                    };
                }
                match self.active_page {
                    Page::Gamepad => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                /* ★v24.9: 手柄页不追加尾部空距 —— 一屏放下 (实测内容刚好贴底) */
                                self.render_gamepad_page(ui, ctx);
                            });
                    }
                    Page::Turbo => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                self.render_turbo_page(ui, ctx, frame_state);
                                ui.add_space(16.0);
                            });
                    }
                    Page::Whitelist => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                self.render_whitelist_page(ui);
                                ui.add_space(12.0);
                            });
                    }
                    Page::Vibration => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                self.render_vibration_full_page(ui, frame_state, false);
                                ui.add_space(12.0);
                            });
                    }
                    Page::JobPresets => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                self.render_vibration_full_page(ui, frame_state, true);
                                ui.add_space(12.0);
                            });
                    }
                    Page::AudioHaptics => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                self.render_audio_haptics_page(ui, ctx);
                                ui.add_space(12.0);
                            });
                    }
                    Page::DfoSmart => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                self.render_dfo_smart_page(ui, ctx);
                                ui.add_space(12.0);
                            });
                    }
                    Page::TriggerRumble => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                self.render_trigger_rumble_page(ui);
                                ui.add_space(12.0);
                            });
                    }
                    Page::ForceFeedback => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                self.render_force_feedback_page(ui);
                                ui.add_space(12.0);
                            });
                    }
                }
            });
    }



    /// 预设下拉 (垂直居中版): ComboBox 内部嵌 18px 条带且 combo 在条带内顶部锚定,
    /// 直接放进居中的行会整体下沉 ~3.6px。用与 combo 等高的显式矩形包裹
    /// (高度跨帧记忆, 首帧默认 25.2), 使其最终中心与行中心重合。
    pub(super) fn render_preset_switch_centered(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let combo_h = self.preset_combo_h.unwrap_or(25.2);
        // x: RTL + main Min → 贴当前光标右缘 (正常流式排布);
        // y: 全部 Min — 包裹块被父布局放置后, 内嵌 18px 条带居中于块内,
        //    combo 顶部锚定于条带 → 实测 combo 中心收敛于栏内容中线 (对 combo_h 微差鲁棒)
        let out = ui
            .allocate_ui_with_layout(
                egui::vec2(130.0, combo_h),
                egui::Layout::right_to_left(egui::Align::Min).with_main_align(egui::Align::Min),
                |ui| self.render_preset_switch(ui),
            )
            .response;
        self.preset_combo_h = Some(out.rect.height());
        out
    }

    /// 顶栏: 品牌 | 预设快切 …… 图标按钮组 (设置/设备/关于/主题)。
    pub(super) fn render_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, _frame_state: &FrameState) {
        let app_title = self.translations.app_title().to_owned();
        let page_label = self.active_page.label();
        let th = self.theme();

        // 拖动区必须先于按钮注册: egui hit-test 平局取"后注册者"(最上层)胜,
        // 若后注册会盖住按钮导致全部点不了 (极简顶栏同理)
        self.render_title_bar_drag(ui, ctx);

        // 品牌: 强调色方块 + 名称
        // horizontal_centered: 占满整条顶栏高度再垂直居中 —— ui.horizontal 只有
        // interact_size.y (18px) 的条带且顶在内容区顶部, 各控件会以不同基准居中
        ui.horizontal_centered(|ui| {
            ui.add_space(2.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 5, th.accent);
            // 标题与页面标签合并为单一 galley: 共享一条基线,
            // 标题用真粗体族, 消除不同字号/字体各自 rect 居中导致的视觉错位
            let mut title_job = egui::text::LayoutJob::default();
            title_job.append(
                &app_title,
                0.0,
                egui::TextFormat::simple(
                    egui::FontId::new(15.0, Theme::font_bold()),
                    th.title,
                ),
            );
            title_job.append(
                "·",
                8.0,
                egui::TextFormat::simple(egui::FontId::proportional(12.0), th.hint),
            );
            title_job.append(
                &page_label,
                6.0,
                egui::TextFormat::simple(egui::FontId::proportional(12.0), th.hint),
            );
            let title_galley = ui.painter().layout_job(title_job);
            let (galley_rect, _) =
                ui.allocate_exact_size(title_galley.size(), egui::Sense::hover());
            ui.painter()
                .galley(galley_rect.left_top(), title_galley, th.title);

            // 预设快切 (右对齐: 按钮组最右, 预设在其左)
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.render_window_controls(ui, ctx);
                ui.add_space(theme::SP_S);
                self.render_top_bar_actions(ui, ctx);
                let has_presets = self.backend.with_config(|c| !c.presets.is_empty());
                if has_presets {
                    self.render_preset_switch_centered(ui);
                }
            });
        });
    }


    /// 顶栏右侧图标按钮组。
    pub(super) fn render_top_bar_actions(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let minimal_tip = "极简模式: 只保留连发/震动两个开关的小窗";
        let theme_tip = self.translations.light_theme().to_owned();
        let th = self.theme();

        // 使用说明 (标题栏「?」: 重新运行首次向导 —— DFO 询问 → 版本询问 → 使用说明,
        // 方便玩家随时重选; 说明末尾「开始使用」后结束)
        if widgets::icon_button(ui, &th, widgets::Icon::Question, "使用说明 / 重新选择向导 (DFO·版本)")
            .clicked()
        {
            self.first_run_rerun = true;
            self.dfo_ask_answered = false;
            self.show_pro_ask = false;
            self.show_edition_ask = false;
            self.show_guide = false;
            self.modal_defer = 0;
        }

        // 主题切换 (半月图标)
        if widgets::icon_button(ui, &th, widgets::Icon::Theme, &theme_tip).clicked() {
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
        if widgets::icon_button(ui, &th, widgets::Icon::Info, &self.translations.about_button().to_owned()).clicked() {
            self.show_about_dialog = true;
        }
        if widgets::icon_button(ui, &th, widgets::Icon::Devices, &self.translations.devices_button().to_owned()).clicked() {
            self.show_device_manager = true;
        }

        // 典 / 简 模式切换收进同一个紧凑圆角槽（保持原色与 RADIUS_CTRL）
        egui::Frame::NONE
            .fill(th.faint)
            .stroke(egui::Stroke::new(1.0, th.stroke))
            .corner_radius(egui::CornerRadius::same(theme::RADIUS_CTRL))
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("简").size(13.0).color(th.btn_secondary_text))
                            .fill(egui::Color32::TRANSPARENT)
                            .corner_radius(egui::CornerRadius::same(theme::RADIUS_CHIP))
                            .min_size(egui::vec2(28.0, 26.0)),
                    )
                    .on_hover_text(minimal_tip)
                    .clicked()
                {
                    self.set_minimal_mode(ctx, true);
                }
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("典").size(13.0).strong().color(th.heading))
                            .fill(th.card)
                            .corner_radius(egui::CornerRadius::same(theme::RADIUS_CHIP))
                            .min_size(egui::vec2(28.0, 26.0)),
                    )
                    .on_hover_text("经典模式: 老版布局窗口 (820×600, 连发映射/通用型震动设定/全职业预设 三页签)")
                    .clicked()
                {
                    if self.minimal_mode {
                        self.set_minimal_mode(ctx, false);
                    }
                    self.set_classic_mode(ctx, true);
                }
            });

        // 设置降级为描边次级按钮，避免在各功能页抢走主开关/主行动的视觉焦点
        let settings_btn = egui::Button::new(
            egui::RichText::new(format!(
                "{} {}",
                egui_phosphor::variants::regular::GEAR_SIX,
                self.translations.settings_button()
            ))
                .size(12.5)
                .color(th.heading),
        )
        .fill(th.card)
        .stroke(egui::Stroke::new(1.0, th.stroke_strong))
        .corner_radius(egui::CornerRadius::same(theme::RADIUS_CTRL))
        .min_size(egui::vec2(0.0, 30.0));
        let settings_resp = ui.add(settings_btn);
        if settings_resp.clicked() {
            self.open_settings_dialog();
        }
    }


    /// ★v20.5: 打开设置弹窗 (完整顶栏与经典标题栏共用入口)。
    /// 前置缺一不可: 记录暂停状态并暂停连发 (关闭时恢复) / 暂存配置快照 temp_config
    /// (弹窗渲染直接解包它, None = 崩溃 —— 经典齿轮最初漏了这步就是这个崩溃) /
    /// 清理预设重命名暂存。
    pub(super) fn open_settings_dialog(&mut self) {
        // 设置是非模态的。再次点齿轮不能把临时暂停当成原状态，也不能丢掉未保存的编辑。
        if self.show_settings_dialog { return; }
        let was_paused = self.backend.is_paused();
        self.was_paused_before_settings = Some(was_paused);
        if !was_paused {
            self.backend.set_paused(true);
        }
        self.show_settings_dialog = true;
        self.temp_config = Some(self.backend.with_config(|c| c.clone()));
        self.preset_rename_target.clear();
        self.preset_rename_input.clear();
    }


    /// 预设快切下拉 (切换即保存并热重载; 完整顶栏与极简页面共用)。
    pub(super) fn render_preset_switch(&mut self, ui: &mut egui::Ui) -> egui::Response {
        self.render_preset_switch_sized(ui, 130.0)
    }

    /// 可指定宽度的预设快切下拉（极简模式按卡片剩余宽度撑满对齐）。
    pub(super) fn render_preset_switch_sized(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
    ) -> egui::Response {
        let no_preset = self.translations.no_preset().to_owned();
        // 收起时不应为一个标题克隆所有预设里的键位、序列和说明。
        let current_preset = self.backend.with_config(|c| c.current_preset.clone());
        let current_name = if current_preset.is_empty() {
            no_preset.clone()
        } else {
            current_preset.clone()
        };
        /* 选择结果暂存 (UI 闭包只记意图, 统一走 backend 提交) */
        let mut picked: Option<Option<String>> = None; // None = 切"无"; Some(名字) = 切预设
        let combo_ir = egui::ComboBox::from_id_salt("titlebar_preset_selector")
            .selected_text(current_name)
            .width(width)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(current_preset.is_empty(), &no_preset)
                    .clicked()
                {
                    /* 切"无": 仅清空当前预设名, 保留现有映射 (防止误删用户配置) */
                    picked = Some(None);
                }
                let names: Vec<_> = self.backend.with_config(|c| {
                    c.presets.iter().map(|p| p.name.clone()).collect()
                });
                for name in names {
                    let is_selected = current_preset == name;
                    if ui.selectable_label(is_selected, &name).clicked() {
                        /* ★空预设合法: 预设里没有任何键位/映射时, 切换后当前映射就清空,
                         * 作为"长期不触发任何连发映射"的正式状态使用 (保存/加载/热重载全链路已安全)。 */
                        picked = Some(Some(name));
                    }
                }
            });
        let mut changed = false;
        let mut now_current = current_preset;
        match picked {
            Some(None) => {
                let _ = self
                    .backend
                    .update_config(crate::ui_api::Commit::Reload, |c| {
                        c.current_preset.clear();
                    });
                now_current.clear();
                changed = true;
            }
            Some(Some(name)) => {
                match self.backend.apply_mapping_preset(&name) {
                    Ok(()) => {
                        now_current = name;
                        changed = true;
                    }
                    Err(e) => eprintln!("Failed to switch preset: {e}"),
                }
            }
            None => {}
        }
        if changed {
            /* ★R2.12: 切预设会整份替换 mappings (可能来自手改配置/导入),
             * 补一次组合键体检并就近提示; 只提示, 不改动用户配置。 */
            let (chord_issues, presets_now) = self.backend.with_config(|c| {
                (
                    crate::gui::gamepad_mapping::validate_all_chords(c),
                    c.presets.clone(),
                )
            });
            for issue in &chord_issues {
                crate::backend::BackendService::log(&format!(
                    "[chord] preset-check | preset={} | {issue}",
                    now_current
                ));
            }
            if let Some(first) = chord_issues.first() {
                self.gamepad_warn = Some(format!(
                    "预设「{}」的组合键有 {} 处需要注意: {}",
                    now_current,
                    chord_issues.len(),
                    first
                ));
                self.gamepad_warn_until = Some(
                    std::time::Instant::now() + std::time::Duration::from_secs(8),
                );
            }
            if let Some(temp_config) = &mut self.temp_config {
                temp_config.current_preset = now_current;
                temp_config.presets = presets_now;
            }
        }
        combo_ir.response
    }


    /// 侧边栏: 页面导航 (手柄映射第一) + 底部全局运行状态。
    pub(super) fn render_nav_rail(&mut self, ui: &mut egui::Ui, frame_state: &FrameState) {
        let th = self.theme();

        ui.add_space(4.0);
        ui.label(th.hint_text("导航"));
        ui.add_space(theme::SP_XS);

        for page in Page::TABS {
            // DFO 非玩家隐藏两个专业页; 专业/智能模式互换「通用震动+全职业预设」与「DFO智能震动」
            let (dfo_player, smart_mode) = self
                .backend
                .with_config(|c| (c.dfo_player, c.dfo_smart_mode));
            if !page.visible_for(dfo_player, smart_mode) {
                continue;
            }
            let icon = page.icon();
            if widgets::nav_item(ui, &th, icon, page.label(), self.active_page == *page) {
                self.active_page = *page;
            }
            ui.add_space(2.0);
        }

        /* 底部: 全局运行状态 (常驻, 任何页面都能看到) */
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.add_space(theme::SP_S);

            let th = self.theme();
            th.panel(ui, None, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = theme::SP_XS;
                        // 震动状态小胶囊与运行状态左边缘严格对齐
                        // ★R2.14: 运行态从 backend 快照读
                        let vib_on = self.backend.vibration_enabled();
                        let (vtext, vcolor) = if vib_on {
                            ("震动 开", th.good)
                        } else {
                            ("震动 关", th.hint)
                        };
                        th.badge(ui, vtext, vcolor, if vib_on { th.good_soft } else { th.faint });

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = theme::SP_XS;
                            let (color, text, pulsing) = if frame_state.is_paused {
                                (th.warn, "已暂停", false)
                            } else {
                                (th.good, "运行中", true)
                            };
                            widgets::status_dot(ui, color, pulsing, 4.0);
                            ui.label(egui::RichText::new(text).size(12.5).strong().color(th.heading))
                                .on_hover_text("仅表示连发与映射状态；游戏震动、音频震动各自独立开关。");
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (icon, tip) = if frame_state.is_paused {
                            (widgets::Icon::Play, "恢复连发")
                        } else {
                            (widgets::Icon::Pause, "暂停连发")
                        };
                        if widgets::icon_button(ui, &th, icon, tip).clicked() {
                            self.toggle_with_notify();
                        }
                    });
                });

                /* ★R2.12 (优化 7): 后台线程彻底挂掉必须让用户看得见 ——
                 * 原来只在 crash.log 写一行, 玩家可能几天后才发现"震动悄悄没了"。
                 * ★R2.14: 看护线程名单/重启走 backend。 */
                let stopped = self.backend.stopped_threads();
                if !stopped.is_empty() {
                    ui.add_space(theme::SP_XS);
                    th.badge(
                        ui,
                        &format!("{} 个后台功能已停止", stopped.len()),
                        th.warn,
                        th.warn_soft,
                    );
                    if ui
                        .add(th.ghost_button("重启该功能"))
                        .on_hover_text(format!("已停止: {}", stopped.join(", ")))
                        .clicked()
                    {
                        for name in &stopped {
                            self.backend.restart_thread(name);
                        }
                    }
                }

                /* ★R2.12 (优化 5): 注入保险正在冷却 → 让用户知道"按键没反应"是保护而非卡死 */
                let (_, _, protecting) = crate::state::injection_guard_stats();
                if protecting {
                    ui.add_space(theme::SP_XS);
                    th.badge(ui, "注入保护中", th.warn, th.warn_soft);
                }
            });
        });
    }


    /// 暂停/恢复连发并发送系统通知 (侧边栏与 hero 共用)。
    pub(super) fn toggle_with_notify(&mut self) {
        /* ★R2.14: 暂停切换走 backend；通知经 backend 透传 (托盘气泡) */
        let was_paused = self.backend.toggle_paused();
        let msg = if was_paused {
            "Sorahk activating"
        } else {
            "Sorahk paused"
        };
        self.backend.notify_info(msg);
    }

    /* ═══════════════════ 连发映射页 (v2) ═══════════════════ */


    /// 顶栏拖动区 + 双击最大化 (在顶栏内容渲染完成后调用)。
    pub(super) fn render_title_bar_drag(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let drag_rect = ui.max_rect();
        let drag = ui.interact(
            drag_rect,
            ui.id().with("title_bar_drag"),
            egui::Sense::click_and_drag(),
        );
        if drag.dragged_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
    }


    /// 窗口控制三按钮: 最小化 / 最大化还原 / 关闭 (关闭走确认弹窗)。
    pub(super) fn render_window_controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let th = self.theme();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        use egui_phosphor::variants::regular as ic;
        let ctrl = |ui: &mut egui::Ui, glyph: &str, hover: &str, danger: bool| -> bool {
            let fg = if danger { th.bad } else { th.text_weak };
            let btn = egui::Button::new(
                egui::RichText::new(glyph).size(13.0).color(fg),
            )
            .fill(egui::Color32::TRANSPARENT)
            .corner_radius(egui::CornerRadius::same(6))
            .min_size(egui::vec2(34.0, 26.0));
            let resp = ui.add(btn);
            let hovered = resp.hovered();
            // 悬停底色渐入渐出 (150ms)
            let hover_t = ui.ctx().animate_bool_with_time(
                egui::Id::new("win_ctrl_hover").with(resp.rect.min.x.to_bits()).with(resp.rect.min.y.to_bits()),
                hovered,
                0.15,
            );
            if hover_t > 0.01 {
                let (r, g, b) = if danger { (th.bad.r(), th.bad.g(), th.bad.b()) } else { (th.faint.r(), th.faint.g(), th.faint.b()) };
                let a = (hover_t * if danger { 230.0 } else { 26.0 }) as u8;
                let bg = egui::Color32::from_rgba_unmultiplied(r, g, b, a);
                ui.painter()
                    .rect_filled(resp.rect, egui::CornerRadius::same(6), bg);
                // 重画字形 (背景覆盖后); 悬停色随 hover_t 淡入淡出
                // 危险钮/深色 → 白字; 浅色普通钮 → 白字在浅灰底上不可见, 用 title
                let target = if danger || th.dark {
                    egui::Color32::WHITE
                } else {
                    th.title
                };
                let glyph_alpha = (hover_t * 255.0) as u8;
                ui.painter().text(
                    resp.rect.center(),
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    egui::FontId::proportional(13.0),
                    target.gamma_multiply(f32::from(glyph_alpha) / 255.0),
                );
            }
            resp.on_hover_text(hover).clicked()
        };

        // RTL 布局: 先添加的在最右。Windows 惯例从左到右 = ─ □ ✕
        if ctrl(ui, ic::X, "关闭", true) {
            // 触发 close_requested → 走已有的关闭确认弹窗
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctrl(
            ui,
            if maximized { ic::CORNERS_OUT } else { ic::SQUARE },
            if maximized { "还原" } else { "最大化" },
            false,
        ) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        if ctrl(ui, ic::MINUS, "最小化", false) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }


    /// 无边框窗口的边缘缩放热区 (8 方向, 最大化时不启用)。
    pub(super) fn render_resize_hotspots(&mut self, ctx: &egui::Context) {
        use egui::viewport::ResizeDirection;
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if maximized {
            return;
        }
        let screen = ctx.screen_rect();
        let w = 6.0;
        let c = 16.0;
        let spots: Vec<(ResizeDirection, egui::Rect)> = vec![
            (ResizeDirection::North, egui::Rect::from_min_size(screen.left_top(), egui::vec2(screen.width(), w))),
            (ResizeDirection::South, egui::Rect::from_min_size(egui::pos2(screen.left(), screen.bottom() - w), egui::vec2(screen.width(), w))),
            (ResizeDirection::West, egui::Rect::from_min_size(screen.left_top(), egui::vec2(w, screen.height()))),
            (ResizeDirection::East, egui::Rect::from_min_size(egui::pos2(screen.right() - w, screen.top()), egui::vec2(w, screen.height()))),
            (ResizeDirection::NorthWest, egui::Rect::from_min_size(screen.left_top(), egui::vec2(c, c))),
            (ResizeDirection::NorthEast, egui::Rect::from_min_size(egui::pos2(screen.right() - c, screen.top()), egui::vec2(c, c))),
            (ResizeDirection::SouthWest, egui::Rect::from_min_size(egui::pos2(screen.left(), screen.bottom() - c), egui::vec2(c, c))),
            (ResizeDirection::SouthEast, egui::Rect::from_min_size(egui::pos2(screen.right() - c, screen.bottom() - c), egui::vec2(c, c))),
        ];
        for (i, (dir, rect)) in spots.iter().enumerate() {
            let cursor = match dir {
                ResizeDirection::North => egui::CursorIcon::ResizeNorth,
                ResizeDirection::South => egui::CursorIcon::ResizeSouth,
                ResizeDirection::West => egui::CursorIcon::ResizeWest,
                ResizeDirection::East => egui::CursorIcon::ResizeEast,
                ResizeDirection::NorthWest => egui::CursorIcon::ResizeNorthWest,
                ResizeDirection::NorthEast => egui::CursorIcon::ResizeNorthEast,
                ResizeDirection::SouthWest => egui::CursorIcon::ResizeSouthWest,
                ResizeDirection::SouthEast => egui::CursorIcon::ResizeSouthEast,
            };
            egui::Area::new(egui::Id::new("resize_hotspot").with(i))
                .fixed_pos(rect.min)
                .order(egui::Order::Foreground)
                .interactable(true)
                .show(ctx, |ui| {
                    ui.set_min_size(rect.size());
                    ui.set_max_size(rect.size());
                    let resp = ui.allocate_rect(ui.max_rect(), egui::Sense::drag());
                    if resp.dragged_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(*dir));
                    }
                    resp.on_hover_cursor(cursor);
                });
        }
    }

}
