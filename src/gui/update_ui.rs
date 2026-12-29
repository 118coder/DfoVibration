//! ★v24.55 检查更新界面 —— 右下角淡入淡出小浮窗 + 手动更新面板 + 设置区入口。
//!
//! 三条硬约束 (Owner 需求原文): 有新版本只弹小浮窗、自动淡出、**不强制更新**。
//! 因此这里没有任何 Modal 遮罩、没有"必须更新才能继续"的分支; 浮窗 16 秒后自己
//! 淡掉, 用户点 ✕ 立刻消失, 之后的入口留在「设置 → 检查更新」里, 想找才找得到。
//!
//! 下载任务独立于新版本浮窗：当前版本优先，另一版只下载、不跨版安装。
//! 下载落盘到 `updates\` 后, 可点「解压并准备升级」→「重启并升级」:
//! 脚本等本进程退出 → 只覆盖 exe → 拉起新版, 配置文件一律不动。
//! 替换 exe 由用户点击触发, **绝不自动替换正在运行的 exe**。

use std::time::{Duration, Instant};

use eframe::egui;

use crate::gui::SorahkGui;
use crate::update::{APP_VERSION, DownloadState, Edition, Phase, Snapshot, same_version};

const TOAST_W: f32 = 340.0;
const TOAST_FADE_IN: f32 = 0.30;
const TOAST_HOLD: f32 = 16.0;
const TOAST_FADE_OUT: f32 = 0.60;

/// 按比例调透明度 (egui 颜色是预乘的, 必须走 unmultiplied 重建, 否则会发黑)。
fn fade(c: egui::Color32, a: f32) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        (c.a() as f32 * a.clamp(0.0, 1.0)) as u8,
    )
}

fn fmt_size(bytes: u64) -> String {
    if bytes == 0 {
        return "体积未知".to_string();
    }
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    }
}

fn download_label(state: &DownloadState, done: u64, total: u64) -> String {
    match state {
        DownloadState::Running if total > 0 && done >= total => "正在校验并保存…".into(),
        DownloadState::Running if total > 0 => format!("正在下载 {}%", u128::from(done) * 100 / u128::from(total)),
        DownloadState::Running if done == 0 => "正在连接…".into(),
        DownloadState::Running => format!("已接收 {}", fmt_size(done)),
        DownloadState::Cancelling => "正在取消…".into(),
        DownloadState::Saved => "下载完成".into(),
        DownloadState::Cancelled => "已取消下载".into(),
        DownloadState::Failed(_) => "下载失败".into(),
    }
}

fn download_summary(snap: &Snapshot) -> Option<String> {
    let task = snap.download.as_ref()?;
    let edition = match task.package.edition {
        Edition::Lite => "Lite",
        Edition::Sorahk => "完整版",
    };
    let status = download_label(&task.state, snap.done, snap.total);
    Some(format!("{edition} {} · {status}", task.version))
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

impl SorahkGui {
    /* ═════════════════ 每帧驱动 ═════════════════ */

    /// config.update.last_check_unix 短借读 (tick 节流判断用)。
    fn last_check_unix_cached(&self) -> i64 {
        self.backend.with_config(|c| c.update.last_check_unix)
    }

    /// config.update.skipped_version 短借读 (浮窗抑制判断用)。
    fn skipped_version_cached(&self) -> String {
        self.backend.with_config(|c| c.update.skipped_version.clone())
    }

    /// 拉快照 + 启动自动检查 + 触发浮窗 (逻辑与绘制分离, 绘制在 `render_update_overlay`)。
    pub(crate) fn tick_update(&mut self) {
        if !self.update_started {
            self.update_started = true;
            /* 启动自动检查: 只在开关打开、距上次成功超过 4 小时、且不在失败退避期时跑
             * (省流量, 也避免频繁启动时把 GitHub 的匿名额度烧光)。失败不提示 —— 静默。
             * ★R2.12 (优化 10): 用 manager 自带的 auto_check_due, 断网时按指数退避。 */
            if self.backend.with_config(|c| c.update.auto_check) && self.backend.update_auto_check_due()
            {
                self.backend.update_check();
            }
        }

        let snap = self.backend.update_snapshot_raw();

        /* 成功检查的时间戳回写配置 (节流用; 只在变化时落盘) */
        if snap.last_check_unix > 0 && snap.last_check_unix != self.last_check_unix_cached() {
            let _ = self.backend.update_config(crate::ui_api::Commit::Save, |c| {
                c.update.last_check_unix = snap.last_check_unix;
            });
        }

        /* 发现更新的浮窗: 同一版本每个会话只弹一次, 且尊重"忽略此版本"
         * (★R2.12: 版本比较走 same_version, `R2.11` / `vR2.11` / `2.11` 视为同一版本) */
        if let Some(rel) = &snap.latest
            && crate::update::is_newer(&rel.version, APP_VERSION)
            && !same_version(&rel.version, &self.skipped_version_cached())
            && self.update_toast_ver.as_deref() != Some(rel.version.as_str())
        {
            self.update_toast_ver = Some(rel.version.clone());
            self.update_toast_at = Some(Instant::now());
        }

        self.update_state = snap;
    }

    /// 浮窗 + 面板 (叠在主界面之上, 不拦截主界面操作)。
    pub(crate) fn render_update_overlay(&mut self, ctx: &egui::Context) {
        if self.show_update_dialog {
            self.update_toast_at = None;
            self.render_update_dialog(ctx);
        } else if self.update_state.download.is_some() && !self.download_notice_hidden {
            self.render_download_notice(ctx);
        } else {
            self.render_update_toast(ctx);
        }
    }

    /// 只关闭页面不取消任务。入口跟随后台快照，不受新版本提示的 16 秒计时影响。
    fn render_download_notice(&mut self, ctx: &egui::Context) {
        let Some(label) = download_summary(&self.update_state) else { return };
        let busy = self.update_state.phase == Phase::Downloading;
        let th = self.theme();
        egui::Area::new(egui::Id::new("download_notice"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -16.0])
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).fill(th.surface).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if busy { ui.spinner(); }
                        if ui.add(th.secondary_button(&format!("{label}  ·  查看"))).clicked() {
                            self.show_update_dialog = true;
                        }
                        if !busy && ui.button("✕").on_hover_text("收起后仍可在设置里查看下载").clicked() {
                            self.download_notice_hidden = true;
                        }
                    });
                });
            });
    }

    /// 只在用户点击时解析目录，避免逐帧写可写性探针。
    fn open_download_dir(&mut self) {
        let dir = self.update_state.saved.as_deref().and_then(|p| p.parent()).map(|p| p.to_owned())
            .unwrap_or_else(|| {
                let configured = self.backend.with_config(|c| c.update.download_dir.clone());
                crate::update::resolve_download_dir(&configured)
            });
        let result = std::fs::create_dir_all(&dir)
            .and_then(|_| std::process::Command::new("explorer.exe").arg(&dir).spawn());
        self.update_action_error = result.err().map(|e| format!("无法打开 {}：{e}", dir.display()));
    }

    /* ═════════════════ 右下角小浮窗 ═════════════════ */

    fn render_update_toast(&mut self, ctx: &egui::Context) {
        let Some(started) = self.update_toast_at else {
            return;
        };
        /* 面板已打开 / 正在下载 / 已忽略该版本 → 浮窗没有存在意义, 直接收起 */
        if self.show_update_dialog {
            self.update_toast_at = None;
            return;
        }
        let Some(rel) = self.update_state.latest.clone() else {
            self.update_toast_at = None;
            return;
        };
        if same_version(&rel.version, &self.skipped_version_cached())
            || self.update_state.phase == Phase::Downloading
        {
            self.update_toast_at = None;
            return;
        }

        let t = started.elapsed().as_secs_f32();
        let (alpha, expired) = if t < TOAST_FADE_IN {
            (ease_out(t / TOAST_FADE_IN), false)
        } else if t < TOAST_FADE_IN + TOAST_HOLD {
            (1.0, false)
        } else if t < TOAST_FADE_IN + TOAST_HOLD + TOAST_FADE_OUT {
            (
                1.0 - (t - TOAST_FADE_IN - TOAST_HOLD) / TOAST_FADE_OUT,
                false,
            )
        } else {
            (0.0, true)
        };
        if expired {
            self.update_toast_at = None;
            return;
        }

        let th = self.theme();
        let screen = ctx.screen_rect();
        let dy = (1.0 - alpha) * 14.0;
        let anchor = egui::pos2(screen.right() - 18.0, screen.bottom() - 18.0 + dy);

        let mut open_dialog = false;
        let mut dismiss = false;
        let mut hovered = false;

        egui::Area::new(egui::Id::new("update_toast_area"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(fade(th.card, alpha * 0.98))
                    .stroke(egui::Stroke::new(1.0, fade(th.accent, alpha * 0.55)))
                    .corner_radius(egui::CornerRadius::same(14))
                    .inner_margin(egui::Margin::same(14))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 20,
                        spread: 1,
                        color: egui::Color32::from_rgba_unmultiplied(
                            0,
                            0,
                            0,
                            (60.0 * alpha) as u8,
                        ),
                    })
                    .show(ui, |ui| {
                        ui.set_width(TOAST_W);
                        ui.horizontal(|ui| {
                            let (dot_rect, _) =
                                ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
                            ui.painter().circle_filled(
                                dot_rect.center(),
                                4.5,
                                fade(th.accent, alpha),
                            );
                            ui.label(
                                egui::RichText::new(format!("发现新版本 v{}", rel.version))
                                    .size(14.0)
                                    .strong()
                                    .color(fade(th.title, alpha)),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let x = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("✕")
                                                .size(12.0)
                                                .color(fade(th.hint, alpha)),
                                        )
                                        .frame(false),
                                    );
                                    if x.clicked() {
                                        dismiss = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("不影响当前使用 · 完整版 / Lite 音频震动版均可选")
                                .size(12.0)
                                .color(fade(th.text_weak, alpha)),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let primary = egui::Button::new(
                                egui::RichText::new("查看更新")
                                    .size(13.0)
                                    .strong()
                                    .color(fade(egui::Color32::WHITE, alpha)),
                            )
                            .fill(fade(th.btn_primary, alpha))
                            .corner_radius(10.0);
                            if ui.add_sized([96.0, 30.0], primary).clicked() {
                                open_dialog = true;
                            }
                            let later = egui::Button::new(
                                egui::RichText::new("稍后")
                                    .size(13.0)
                                    .color(fade(th.text_weak, alpha)),
                            )
                            .fill(fade(th.faint, alpha))
                            .corner_radius(10.0);
                            if ui.add_sized([72.0, 30.0], later).clicked() {
                                dismiss = true;
                            }
                        });
                        let rect = ui.min_rect();
                        hovered = ui
                            .ctx()
                            .pointer_hover_pos()
                            .map(|p| rect.contains(p))
                            .unwrap_or(false);
                    });
            });

        if open_dialog {
            self.show_update_dialog = true;
            self.update_toast_at = None;
            return;
        }
        if dismiss {
            self.update_toast_at = None;
            return;
        }
        /* 鼠标停在浮窗上 → 重新计时, 免得读到一半淡掉 */
        if hovered && t > TOAST_FADE_IN + TOAST_HOLD - 1.0 {
            self.update_toast_at = Some(Instant::now());
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    /* ═════════════════ 更新面板 ═════════════════ */

    pub(crate) fn render_update_dialog(&mut self, ctx: &egui::Context) {
        let th = self.theme();
        let snap: Snapshot = self.update_state.clone();
        let current = APP_VERSION.to_string();
        let my_edition = crate::update::current_edition();
        let latest = snap.latest.clone();
        let newer = latest
            .as_ref()
            .map(|r| crate::update::is_newer(&r.version, &current))
            .unwrap_or(false);
        let busy_download = snap.phase == Phase::Downloading;
        let busy_check = snap.phase == Phase::Checking;

        let mut close = false;
        /* ★R2.21: 闭包内只记录意图, 闭包外再执行 backend/升级 (避开 egui 借用冲突) */
        let mut start_download: Option<(String, crate::update::Package)> = None;
        let mut do_prepare_upgrade = false;
        let mut do_restart_upgrade = false;

        egui::Window::new("update_dialog")
            .id(egui::Id::new("update_dialog_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(th.surface)
                    .corner_radius(egui::CornerRadius::same(14))
                    .stroke(egui::Stroke::NONE)
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 24,
                        spread: 2,
                        color: egui::Color32::from_rgba_premultiplied(0, 0, 0, 50),
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("更新与下载").size(18.0).strong().color(th.title));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new("✕").frame(false))
                            .on_hover_text("关闭")
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(th.hint_text(if busy_download {
                    "关闭此页不会中断下载。点右下角查看进度，下载完成前请勿退出程序。"
                } else {
                    "只提示、不强制。不会自动安装，已下载的文件可在设置里找回。"
                }));
                ui.add_space(8.0);
                ui.separator();

                /* ── 版本对比行 ── */
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("当前 v{current}"))
                            .size(13.0)
                            .color(th.text_weak),
                    );
                    ui.label(egui::RichText::new("→").size(13.0).color(th.hint));
                    match (&latest, newer) {
                        (Some(rel), true) => {
                            ui.label(
                                egui::RichText::new(format!("最新 v{}", rel.version))
                                    .size(13.0)
                                    .strong()
                                    .color(th.accent),
                            );
                            th.badge(ui, "有新版本", th.good, th.good_soft);
                            if !rel.published.is_empty() {
                                ui.label(th.hint_text(format!("发布于 {}", rel.published)));
                            }
                        }
                        (Some(rel), false) => {
                            ui.label(
                                egui::RichText::new(format!("最新 v{}", rel.version))
                                    .size(13.0)
                                    .color(th.text_weak),
                            );
                            th.badge(ui, "已是最新", th.text_weak, th.faint);
                        }
                        (None, _) => {
                            ui.label(
                                egui::RichText::new(if busy_check {
                                    "正在获取版本信息…"
                                } else {
                                    "尚未获取到版本信息"
                                })
                                .size(13.0)
                                .color(th.text_weak),
                            );
                        }
                    }
                });

                egui::ScrollArea::vertical()
                    .id_salt("update_content")
                    .max_height((ctx.content_rect().height() - 218.0).clamp(140.0, 390.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        // 下载总在清单之前。清单刷新、检查错误都不会把结果盖掉。
                        if let Some(task) = &snap.download {
                            ui.add_space(6.0);
                            th.panel(ui, Some("下载任务"), |ui| {
                                ui.label(egui::RichText::new(download_summary(&snap).unwrap_or_default())
                                    .strong().color(th.heading));
                                match &task.state {
                                    DownloadState::Running | DownloadState::Cancelling => {
                                        ui.horizontal(|ui| {
                                            if snap.total > 0 {
                                                let frac = (snap.done as f32 / snap.total as f32).clamp(0.0, 1.0);
                                                let done = if snap.done == 0 { "0 KB".into() } else { fmt_size(snap.done) };
                                                ui.add(egui::ProgressBar::new(frac)
                                                    .desired_width((ui.available_width() - 110.0).max(80.0))
                                                    .text(format!("{done} / {}", fmt_size(snap.total))));
                                            } else {
                                                ui.spinner();
                                                ui.label(th.hint_text("服务器未提供总大小"));
                                            }
                                            if ui.add_enabled(task.state == DownloadState::Running,
                                                egui::Button::new("取消下载")).clicked() {
                                                self.backend.update_cancel_download();
                                            }
                                        });
                                    }
                                    DownloadState::Saved => {
                                        if let Some(path) = &snap.saved {
                                            ui.label(th.hint_text(path.display().to_string()));
                                        }
                                        ui.horizontal_wrapped(|ui| {
                                            if ui.button("打开所在文件夹").clicked() { self.open_download_dir(); }
                                            if snap.upgrade_source(my_edition).is_some() {
                                                if self.pending_upgrade.is_none() && ui.button("解压并准备升级").clicked() {
                                                    do_prepare_upgrade = true;
                                                }
                                            } else {
                                                ui.label(th.hint_text("这是另一版本，请打开文件夹手动解压。"));
                                            }
                                        });
                                        if let Some(pending) = &self.pending_upgrade {
                                            ui.label(th.hint_text(format!("{} 已就绪。重启会替换当前程序，保留原配置。", pending.version)));
                                            if ui.add(th.primary_button("重启并升级")).clicked() {
                                                do_restart_upgrade = true;
                                            }
                                        }
                                    }
                                    DownloadState::Failed(_) | DownloadState::Cancelled => {
                                        if let DownloadState::Failed(reason) = &task.state {
                                            ui.colored_label(th.bad, reason);
                                        }
                                        if ui.add_enabled(!busy_check, egui::Button::new("重新下载")).clicked() {
                                            start_download = Some((task.version.clone(), task.package.clone()));
                                        }
                                    }
                                }
                            });
                        }
                        if let Some(err) = &self.update_action_error {
                            ui.colored_label(th.bad, err);
                        }
                        if let Some(err) = &snap.error {
                            ui.colored_label(th.bad, format!("检查失败：{err}"));
                        }
                        if let Some(rel) = &latest && newer && !busy_download {
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new("选择要下载的版本").size(13.0).strong().color(th.heading));
                            let other = if my_edition == Edition::Lite { Edition::Sorahk } else { Edition::Lite };
                            for ed in [my_edition, other] {
                                let Some(pkg) = rel.package_for(ed) else { continue };
                                ui.push_id(ed.key(), |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.add_enabled(!busy_check, th.secondary_button("下载")).clicked() {
                                            start_download = Some((rel.version.clone(), pkg.clone()));
                                        }
                                        ui.label(egui::RichText::new(ed.label()).color(th.heading));
                                        if ed == my_edition { th.badge(ui, "当前", th.accent, th.accent_soft); }
                                        ui.label(th.hint_text(fmt_size(pkg.size)));
                                    });
                                });
                            }
                            if !rel.notes.trim().is_empty() {
                                ui.add_space(6.0);
                                th.panel(ui, Some("更新说明"), |ui| {
                                    ui.label(egui::RichText::new(rel.notes.trim()).size(12.0).color(th.text));
                                });
                            }
                        }
                    });

                /* ── 底部操作区 ── */
                ui.add_space(6.0);
                ui.separator();
                ui.horizontal(|ui| {
                    let mut auto = self.backend.with_config(|c| c.update.auto_check);
                    if ui
                        .checkbox(&mut auto, "启动时自动检查")
                        .on_hover_text("4 小时内最多检查一次；关闭后仍可点「立即检查」")
                        .changed()
                    {
                        let _ = self.backend.update_config(crate::ui_api::Commit::Save, |c| {
                            c.update.auto_check = auto;
                        });
                    }

                    if ui
                        .add_enabled(!busy_check && !busy_download, egui::Button::new("立即检查"))
                        .clicked()
                    {
                        self.backend.update_check();
                    }

                    if let Some(rel) = &latest
                        && newer
                        && ui
                            .button("忽略此版本")
                            .on_hover_text("本版本不再弹浮窗；换新版本或手动检查时仍会显示")
                            .clicked()
                    {
                        let ver = rel.version.clone();
                        let _ = self.backend.update_config(crate::ui_api::Commit::Save, |c| {
                            c.update.skipped_version = ver;
                        });
                        self.update_toast_at = None;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("关闭").clicked() {
                            close = true;
                        }
                        if let Some(src) = &snap.source {
                            ui.label(th.hint_text(
                                if src.contains("githubusercontent") || src.contains("github") {
                                    "源: GitHub"
                                } else {
                                    "源: 镜像"
                                },
                            ))
                            .on_hover_text(src.as_str());
                        }
                    });
                });
                ui.add_space(4.0);
            });

        /* ── ★R2.21 闭包外执行实际动作 ── */
        if let Some((version, pkg)) = start_download {
            let configured = self.backend.with_config(|c| c.update.download_dir.clone());
            let dir = crate::update::resolve_download_dir(&configured);
            let edition = pkg.edition;
            if self.backend.update_download(version, pkg, dir) {
                let _ = self.backend.update_config(crate::ui_api::Commit::Save, |c| {
                    c.update.channel = edition.key().to_string();
                });
            }
            self.pending_upgrade = None;
            self.update_action_error = None;
            self.download_notice_hidden = false;
            self.update_toast_at = None;
            ctx.request_repaint();
        } else if do_prepare_upgrade && let Some((path, version)) = snap.upgrade_source(my_edition) {
            match crate::update::installer::prepare(path, version, my_edition) {
                Ok(p) => {
                    self.pending_upgrade = Some(p);
                    self.update_action_error = None;
                }
                Err(e) => self.update_action_error = Some(format!("准备升级失败：{e}")),
            }
        } else if do_restart_upgrade && let Some(pending) = &self.pending_upgrade {
            match crate::update::installer::launch_upgrade(pending) {
                Ok(()) => {
                    self.backend.quit();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => self.update_action_error = Some(format!("启动升级失败：{e}")),
            }
        }

        if close {
            self.show_update_dialog = false;
        }
    }

    /* ═════════════════ 设置面板入口 ═════════════════ */

    /// 「设置 → 检查更新」区 (★R2.14: 配置读写走 backend, 快照读 self.update_state)。
    pub(super) fn settings_section_update(&mut self, ui: &mut egui::Ui) {
        let th = self.theme();
        let snap = self.update_state.clone();
        let newer = snap
            .latest
            .as_ref()
            .map(|r| crate::update::is_newer(&r.version, APP_VERSION))
            .unwrap_or(false);
        let busy = matches!(snap.phase, Phase::Checking | Phase::Downloading);

        ui.add_space(12.0);
        th.panel(ui, Some("检查更新"), |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("当前版本 {APP_VERSION}"))
                        .size(13.0)
                        .strong()
                        .color(th.heading),
                );
                match (&snap.latest, newer) {
                    (Some(rel), true) => {
                        ui.label(
                            egui::RichText::new(format!("最新 v{}", rel.version))
                                .size(12.0)
                                .color(th.accent),
                        );
                        th.badge(ui, "有新版本", th.good, th.good_soft);
                    }
                    (Some(_), false) => {
                        th.badge(ui, "已是最新", th.text_weak, th.faint);
                    }
                    (None, _) => {
                        ui.label(th.hint_text(if busy {
                            "正在检查…"
                        } else {
                            "未检查过"
                        }));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(if snap.download.is_some() { "查看下载" } else { "打开更新面板" }).clicked() {
                        self.show_update_dialog = true;
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new("立即检查"))
                        .clicked()
                    {
                        self.backend.update_check();
                    }
                });
            });

            ui.horizontal_wrapped(|ui| {
                if ui.button("打开下载目录").clicked() { self.open_download_dir(); }
                if let Some(label) = download_summary(&snap) {
                    if ui.link(label).clicked() { self.show_update_dialog = true; }
                }
            });
            if let Some(err) = &self.update_action_error { ui.colored_label(th.bad, err); }
            ui.add_space(4.0);
            let mut auto = self.backend.with_config(|c| c.update.auto_check);
            if ui
                .checkbox(&mut auto, "启动时自动检查（只弹提示，不强制更新）")
                .changed()
            {
                let _ = self.backend.update_config(crate::ui_api::Commit::Save, |c| {
                    c.update.auto_check = auto;
                });
            }

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(th.hint_text("自定义清单地址"));
                let mut url = self.backend.with_config(|c| c.update.manifest_url.clone());
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut url)
                        .hint_text("留空 = 内置源（jsDelivr / GitHub）")
                        .desired_width(300.0),
                );
                if edit.changed() {
                    /* ★R2.14: 改内存 + 配置文件脏标 (调度线程静默 1s 落盘,
                     * 与旧「写 config + 打脏标」去抖语义一致) */
                    self.backend.update_config_debounced(|c| c.update.manifest_url = url);
                }
            });
            if let Some(err) = &snap.error {
                ui.label(egui::RichText::new(format!("上次检查失败：{err}")).size(11.0).color(th.bad));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_and_reopening_the_panel_keeps_the_same_task() {
        use crate::gui::headless::{HeadlessGui, HeadlessOptions};
        use crate::update::{Channel, Download, Package};
        let mut app = HeadlessGui::new(Default::default(), HeadlessOptions {
            width: 880.0, height: 620.0, ..Default::default()
        }).unwrap();
        app.gui.show_update_dialog = true;
        app.gui.update_state = Snapshot {
            phase: Phase::Downloading,
            done: 38,
            total: 100,
            download: Some(Download {
                version: "R2.23".into(),
                package: Package {
                    channel: Channel::Full, edition: Edition::Lite, label: "Lite".into(),
                    url: "https://example.invalid/Lite.zip".into(), size: 100, sha256: None,
                },
                state: DownloadState::Running,
            }),
            ..Default::default()
        };
        // 只驱动内存中的 egui 事件，不移动真实鼠标，也不跑联网检查。
        fn frame(app: &mut HeadlessGui) -> egui::FullOutput {
            app.headless.frame(|ctx| app.gui.render_update_overlay(ctx))
        }
        fn button(out: &egui::FullOutput, text: &str) -> egui::Pos2 {
            out.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text().contains(text) => Some(t.visual_bounding_rect().center()),
                _ => None,
            }).unwrap_or_else(|| panic!("未找到 {text}"))
        }
        fn click(app: &mut HeadlessGui, pos: egui::Pos2) {
            app.headless.pending_events.push(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                app.headless.pending_events.push(egui::Event::PointerButton {
                    pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default(),
                });
                frame(app);
            }
        }
        for _ in 0..4 { frame(&mut app); }
        let out = frame(&mut app);
        click(&mut app, button(&out, "✕"));
        assert!(!app.gui.show_update_dialog);
        for _ in 0..4 { frame(&mut app); }
        let out = frame(&mut app);
        let notice = button(&out, "正在下载 38%");
        assert!(notice.x > 440.0 && notice.y > 310.0);
        click(&mut app, notice);
        assert!(app.gui.show_update_dialog);
        assert_eq!(app.gui.update_state.done, 38);
        app.gui.update_state.phase = Phase::Downloaded;
        app.gui.update_state.download.as_mut().unwrap().state = DownloadState::Saved;
        app.gui.update_state.saved = Some("updates/Lite.zip".into());
        for _ in 0..4 { frame(&mut app); }
        let out = frame(&mut app);
        button(&out, "下载完成");
        button(&out, "打开所在文件夹");
        button(&out, "这是另一版本");
    }

    #[test]
    fn notice_does_not_claim_completion_before_save() {
        use DownloadState::*;
        assert_eq!(download_label(&Running, 38, 100), "正在下载 38%");
        assert!(download_label(&Running, 2048, 0).contains("2 KB"));
        assert_eq!(download_label(&Running, 0, 0), "正在连接…");
        assert_eq!(download_label(&Running, 100, 100), "正在校验并保存…");
        assert_eq!(download_label(&Saved, 100, 100), "下载完成");
        assert_eq!(download_label(&Cancelled, 38, 100), "已取消下载");
        assert_eq!(download_label(&Failed("断开".into()), 38, 100), "下载失败");
    }
}
