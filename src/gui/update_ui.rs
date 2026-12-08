//! ★v24.55 检查更新界面 —— 右下角淡入淡出小浮窗 + 手动更新面板 + 设置区入口。
//!
//! 三条硬约束 (Owner 需求原文): 有新版本只弹小浮窗、自动淡出、**不强制更新**。
//! 因此这里没有任何 Modal 遮罩、没有"必须更新才能继续"的分支; 浮窗 16 秒后自己
//! 淡掉, 用户点 ✕ 立刻消失, 之后的入口留在「设置 → 检查更新」里, 想找才找得到。
//!
//! ★R2.21 面板里三个下载入口: 跟随当前版本 / 完整版(Sorahk) / Lite 音频震动版。
//! 下载落盘到 `updates\` 后, 可点「解压并准备升级」→「重启并升级」:
//! 脚本等本进程退出 → 只覆盖 exe → 拉起新版, 配置文件一律不动。
//! 替换 exe 由用户点击触发, **绝不自动替换正在运行的 exe**。

use std::time::{Duration, Instant};

use eframe::egui;

use crate::gui::SorahkGui;
use crate::update::{APP_VERSION, Edition, Phase, Snapshot, same_version};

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

fn open_in_explorer(path: &std::path::Path) {
    /* 文件 → 选中该文件; 目录 → 直接打开。explorer 的返回码不可信, 一律忽略。 */
    let _ = std::process::Command::new("explorer").arg(path).spawn();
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
        self.render_update_toast(ctx);
        if self.show_update_dialog {
            self.render_update_dialog(ctx);
        }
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
        let mut start_download: Option<(crate::update::Edition, crate::update::Package)> = None;
        let mut do_prepare_upgrade = false;
        let mut do_restart_upgrade = false;

        egui::Window::new("update_dialog")
            .id(egui::Id::new("update_dialog_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size([560.0, 540.0])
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
                    ui.label(egui::RichText::new("检查更新").size(18.0).strong().color(th.title));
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
                ui.label(th.hint_text(
                    "只提示、不强制。下载由你决定，程序不会自动替换正在运行的 exe。",
                ));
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

                /* ── 检查失败提示 (不阻断任何操作) ── */
                if let Some(err) = &snap.error {
                    ui.add_space(8.0);
                    egui::Frame::NONE
                        .fill(th.bad_soft)
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                egui::RichText::new(format!("检查失败：{err}"))
                                    .size(12.0)
                                    .color(th.bad),
                            );
                            ui.label(th.hint_text(
                                "无网络/被拦截都属正常，不影响软件使用。可在设置里填自定义清单地址（镜像）。",
                            ));
                        });
                }

                /* ── 更新说明 ── */
                if let Some(rel) = &latest
                    && newer
                {
                    ui.add_space(8.0);
                    th.panel(ui, Some("更新说明"), |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(110.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                let body = if rel.notes.trim().is_empty() {
                                    "（该版本未提供说明）"
                                } else {
                                    rel.notes.trim()
                                };
                                ui.label(
                                    egui::RichText::new(body).size(12.0).color(th.text),
                                );
                            });
                    });

                    /* ── ★R2.21 三个下载选项: 跟随当前版本 / 完整版 / Lite版 ── */
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("选择要下载的版本").size(13.0).strong().color(th.heading));
                    ui.add_space(2.0);
                    ui.label(th.hint_text(
                        "默认跟随你正在用的版本；也可以主动下载另一个版本备用。下载后可一键重启升级。",
                    ));
                    ui.add_space(6.0);

                    // 三个入口: (版本, 标题, 说明, 是否推荐)
                    let options: [(Edition, &str, &str, bool); 3] = [
                        (my_edition, "跟随当前版本（推荐）", "下载与你正在使用的版本一致的安装包", true),
                        (Edition::Sorahk, "完整版（Sorahk）", "全功能：连发 / 映射 / DLL 震动 / 音频震动", false),
                        (Edition::Lite, "Lite 音频震动版", "只有白名单 + 音频震动两页，轻巧", false),
                    ];
                    for (ed, title, desc, recommended) in options {
                        let Some(pkg) = rel.package_for(ed) else { continue };
                        // "跟随当前版本"可能与其他两项重复, 只在不是重复项时展示独立卡
                        let is_active = snap.active == Some(pkg.channel) && busy_download;
                        egui::Frame::NONE
                            .fill(if is_active { th.accent_soft } else if recommended { th.accent_soft } else { th.card_alt })
                            .stroke(egui::Stroke::new(1.0, th.stroke))
                            .corner_radius(egui::CornerRadius::same(10))
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(title)
                                                    .size(13.0).strong().color(th.heading),
                                            );
                                            if recommended {
                                                th.badge(ui, "当前", th.accent, th.accent_soft);
                                            }
                                        });
                                        ui.label(th.hint_text(format!("{} · {desc}", fmt_size(pkg.size))));
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let btn = egui::Button::new(
                                            egui::RichText::new("下载").size(13.0).strong()
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(if busy_download { th.faint } else { th.btn_primary })
                                        .corner_radius(9.0);
                                        if ui.add_enabled(!busy_download && !busy_check, btn).clicked() {
                                            start_download = Some((ed, pkg.clone()));
                                        }
                                    });
                                });
                            });
                        ui.add_space(6.0);
                    }
                }

                /* ── 下载进度 / 结果 ── */
                ui.add_space(4.0);
                match snap.phase {
                    Phase::Downloading => {
                        let frac = if snap.total > 0 {
                            (snap.done as f32 / snap.total as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        ui.horizontal(|ui| {
                            let bar = egui::ProgressBar::new(frac).text(format!(
                                "{} / {}",
                                fmt_size(snap.done),
                                fmt_size(snap.total)
                            ));
                            ui.add_sized([ui.available_width() - 78.0, 16.0], bar);
                            if ui.button("取消").clicked() {
                                self.backend.update_cancel_download();
                            }
                        });
                    }
                    Phase::Downloaded => {
                        if let Some(path) = &snap.saved {
                            egui::Frame::NONE
                                .fill(th.good_soft)
                                .corner_radius(egui::CornerRadius::same(8))
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "已下载：{}",
                                            path.file_name()
                                                .map(|n| n.to_string_lossy().to_string())
                                                .unwrap_or_default()
                                        ))
                                        .size(12.0)
                                        .strong()
                                        .color(th.good),
                                    );
                                    /* ★R2.21: 解压准备升级 / 打开文件夹 */
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if self.pending_upgrade.is_none()
                                            && ui.button("解压并准备升级").clicked()
                                        {
                                            do_prepare_upgrade = true;
                                        }
                                        if let Some(dir) = path.parent()
                                            && ui.button("打开所在文件夹").clicked()
                                        {
                                            open_in_explorer(dir);
                                        }
                                    });
                                    if !crate::update::installer::can_auto_upgrade() {
                                        ui.label(th.hint_text(
                                            "程序目录不可写（可能装在 Program Files），请手动解压替换 exe。Config.toml / Vibration.toml 不用动。",
                                        ));
                                    }
                                });
                        }
                    }
                    _ => {}
                }

                /* ── ★R2.21 待升级: 点"重启并升级"完成替换 ── */
                ui.add_space(4.0);
                if let Some(pending) = &self.pending_upgrade {
                    egui::Frame::NONE
                        .fill(th.accent_soft)
                        .stroke(egui::Stroke::new(1.0, th.accent))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                egui::RichText::new(format!("新版已就绪（v{}）", pending.version))
                                    .size(13.0).strong().color(th.accent),
                            );
                            ui.label(th.hint_text(
                                "点下面按钮：程序会退出，自动用新版覆盖旧 exe 并重新启动。\n你的配置、白名单、预设和映射全部保留，不会丢失。",
                            ));
                            ui.add_space(4.0);
                            if ui.button("重启并升级").clicked() {
                                do_restart_upgrade = true;
                            }
                        });
                }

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
        if let Some((ed, pkg)) = start_download {
            let configured = self.backend.with_config(|c| c.update.download_dir.clone());
            let dir = crate::update::resolve_download_dir(&configured);
            let _ = self.backend.update_config(crate::ui_api::Commit::Save, |c| {
                c.update.channel = ed.key().to_string();
            });
            let ver = snap.latest.as_ref().map(|r| r.version.clone()).unwrap_or_default();
            self.backend.update_download(ver, pkg, dir);
        }
        if do_prepare_upgrade {
            if let (Some(path), Some(rel)) = (&snap.saved, &snap.latest) {
                let ed = crate::update::current_edition();
                match crate::update::installer::prepare(path, &rel.version, ed) {
                    Ok(p) => {
                        crate::util::crash_log("update", &format!("升级已就绪: {}", p.new_exe.display()));
                        self.pending_upgrade = Some(p);
                    }
                    Err(e) => {
                        crate::util::crash_log("update", &format!("准备升级失败: {e}"));
                    }
                }
            }
        }
        if do_restart_upgrade {
            if let Some(pending) = self.pending_upgrade.take() {
                match crate::update::installer::launch_upgrade(&pending) {
                    Ok(()) => {
                        // 脚本已独立启动, 它等本进程退出后覆盖+拉起新版。这里关闭主窗口。
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(e) => {
                        crate::util::crash_log("update", &format!("启动升级失败: {e}"));
                    }
                }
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
                    if ui.button("打开更新面板").clicked() {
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
