//! ★R2.17 简易版 (Lite) —— 只保留「音频震动」「白名单」「设置」三页。
//! ★R2.18 界面重做: **功能不削减, 只降低门槛**。完整版音频页的 11 张卡片
//! 简版全都在, 但默认只展示最常用的 5 块, 顶部「简单 / 进阶 / 全部」逐级展开。
//! 设计说明见 `docs/design/lite-ui.md`。
//!
//! ## 与主版的关系
//! - **完全复用**: 配置 / 后端门面 / 音频引擎 / 主题 / **以及音频页的每一张卡片**
//!   (`audio_hero` / `audio_smart_card` / `audio_presets_card` / `audio_monitor_card` /
//!   `audio_mode_params_card` / `audio_tuning_card` / `audio_mask_card` /
//!   `audio_advanced_card` / `audio_user_presets_card` / `audio_backup_card`)。
//!   这些函数在 `audio_page.rs` 里是 `pub(super)` —— 简版只是换了个"排列组合",
//!   视觉与手感与完整版逐像素同源, 不存在第二套绘制代码, 也不会各自漂移。
//! - **简版自己写的只有**: 顶栏 (品牌/页签/窗口按钮/状态行)、门槛开关
//!   (简单/进阶/全部)、音频页那一行"生效范围"、以及白名单页。
//! - **装配在 `src/lite.rs`** (不在 gui 里): 起引擎、开窗、退出落盘属于"接线层",
//!   `tests/architecture_tests.rs` 的 `gui_dependency_allowlist` 明确禁止
//!   GUI 直接引用 `vibration` 引擎模块 —— 本文件只负责画界面。
//! - **隔离**: 独立 bin (`sorahk-lite`), `src/main.rs` 一行未改; 不装任何输入钩子。
//!
//! ## 界面结构 (从上到下)
//! ```text
//! ┌ 顶栏: 品牌 · Lite 徽章 · [音频震动][白名单] · 版本 ┐
//! │ 状态行: ● 运行中 · 正在为 dnf.exe 震动 · 名单 3 个 │
//! ├ 提示条 (操作反馈, 4 秒后自动消失)                 ┤
//! │ 音频震动页                                         │
//! │   显示: [简单|进阶|全部]  ← 门槛开关, 默认简单     │
//! │   ① 总开关 (复用主版 hero 卡)                      │
//! │   ①.5 生效范围一行 + 「管理名单 ›」                │
//! │   ② A/B/C 智能模式 (复用主版卡)                    │
//! │   ③ 场景预设宫格  ④ 实时监测                       │
//! │   进阶: 模式参数 + 手感调节                        │
//! │   全部: 预设管理/备份 + 屏蔽 + 高级                │
//! │ 白名单页: 生效范围 + 名单(3 秒捕获添加)            │
//! └ 设置页: 运行状态 / 外观语言 / 设备管理 / 更新 / 关于 ┘
//! ```
//!
//! ## 关键取舍 (R2.18)
//! - **不砍功能, 只分层**: 完整版音频页的 11 张卡片简版全都在, 只是默认先给
//!   最常用的 5 块, 「进阶 / 全部」逐级展开。设计说明见 `docs/design/lite-ui.md`。
//! - **不另做视觉**: 所有卡片调用主版同一批 `audio_*_card` 函数, 主题/控件/间距
//!   与完整版同源; 简版自己只写了窗口壳、门槛开关、生效范围一行、白名单页。

mod audio;
mod settings;
mod whitelist;

use std::time::{Duration, Instant};

use eframe::egui;

use crate::config::{AppConfig, AudioHapticsConfig};
use crate::gui::theme::{SP_L, SP_M, SP_S, SP_XS, Theme};
use crate::gui::{SorahkGui, widgets};
use crate::state::audio_state::{AudioTelemetry, audio_status_name};

/// Lite 的两页。顺序 = 使用频次: 日常在「音频震动」，白名单只设一次。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LitePage {
    /// 音频震动 (开关 / 实时 / 场景 / 强度)
    Audio,
    /// 白名单 (对哪个游戏生效)
    Whitelist,
    /// 设置 (外观与语言 / 设备管理 / 检查更新 / 关于)
    Settings,
    /// 扳机震动 (Xbox LT/RT 曲线 + 音频反馈混合) — 与主版同一套渲染。
    /// 放最后: 保持前三项判别值不变 (id_salt 用 `page as u8`, 避免截图基线漂移)。
    TriggerRumble,
    /// 力反馈扳机 (北通70 系列) — 与主版同一套渲染。放最后避免基线漂移。
    ForceFeedback,
}

impl LitePage {
    // ★力反馈扳机暂不启用（将来要恢复：把 ForceFeedback 加回数组末尾，并把长度改回 5）。
    // 功能代码全部保留, 只是不进导航。
    pub const ALL: [LitePage; 4] = [
        LitePage::Audio,
        LitePage::Whitelist,
        LitePage::Settings,
        LitePage::TriggerRumble,
        // LitePage::ForceFeedback,
    ];

    fn tab(self) -> &'static str {
        match self {
            LitePage::Audio => "音频震动",
            LitePage::Whitelist => "白名单",
            LitePage::Settings => "设置",
            LitePage::TriggerRumble => "扳机震动",
            LitePage::ForceFeedback => "力反馈扳机",
        }
    }
}

/// 音频页的「详细程度」三档 —— 简版降低门槛的唯一机制。
///
/// 功能一个都没砍：`All` 档展开后与完整版音频页的卡片集合完全一致。
/// 差别只是"默认先看哪一层"，让第一次打开的人不必先理解 11 张卡片。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Density {
    /// 默认：开关 / 模式 / 生效范围 / 预设 / 实时
    Simple,
    /// + 模式专属参数 + 手感调节
    Pro,
    /// + 预设管理 / 备份分享 / 屏蔽 / 高级
    All,
}

/// Lite 会话内瞬态 (不进配置、不进主版)。
pub struct LiteState {
    pub page: LitePage,
    /// 音频页详细程度 (会话内记忆; 默认简单)。
    pub density: Density,
    /// 操作反馈 (文案, 出现时刻)。4 秒后自动消失。
    toast: Option<(String, Instant)>,
    /// 「添加游戏」的 3 秒倒计时截止时刻 (None = 没在等)。
    capture_at: Option<Instant>,
    /// 关于弹窗 (复用完整版 `render_about_dialog`)。
    pub(super) show_about: bool,
    /// 设备管理弹窗 (复用完整版 `DeviceManagerDialog`)。
    pub(super) show_device_manager: bool,
    /// 设备管理弹窗实例 (懒创建; 关掉时置 None)。
    pub(super) device_manager: Option<crate::gui::device_manager_dialog::DeviceManagerDialog>,
}

impl Default for LiteState {
    fn default() -> Self {
        Self {
            page: LitePage::Audio,
            density: Density::Simple,
            toast: None,
            capture_at: None,
            show_about: false,
            show_device_manager: false,
            device_manager: None,
        }
    }
}

impl LiteState {
    /// 弹一条 4 秒的反馈。
    pub(super) fn say(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn toast_text(&self) -> Option<&str> {
        self.toast
            .as_ref()
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(4))
            .map(|(m, _)| m.as_str())
    }
}

/* ══════════════════════════ 一帧 ══════════════════════════ */

impl SorahkGui {
    /// Lite 版一帧。`LiteApp::update` 与无头截图走的是**同一段代码**。
    pub fn lite_frame(&mut self, ctx: &egui::Context, st: &mut LiteState) {
        if self.backend.should_exit() {
            self.backend.flush_all();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        // 主题样式只在变化时应用 (与主窗口同口径)
        if self.applied_style_dark != Some(self.dark_mode) {
            let style = if self.dark_mode {
                &self.cached_dark_style
            } else {
                &self.cached_light_style
            };
            ctx.set_style(style.clone());
            self.applied_style_dark = Some(self.dark_mode);
        }

        /* ── 关闭请求: 有托盘时先弹确认 (最小化到托盘 / 退出 / 取消) ──
         * 系统标题栏的 ✕ 已不存在 (自绘), 但托盘"退出"和 Alt+F4 仍会走 close_requested。
         * `should_exit` 已经是真退出 → 放行; 否则拦下来问一句。 */
        let tray_enabled = self.backend.tray_available();
        if ctx.input(|i| i.viewport().close_requested()) && !self.backend.should_exit() {
            if tray_enabled {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.show_close_dialog = true;
            }
        }

        /* ── 隐藏到托盘: 只轮询"显示窗口 / 关于", 整帧不渲染 (省 CPU) ── */
        if self.hidden_to_tray {
            let show = self.backend.take_show_window_request();
            let about = self.backend.take_show_about_request();
            if show || about {
                self.hidden_to_tray = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                if about {
                    self.show_about_dialog = true;
                }
            }
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        // 未隐藏时也要接住托盘的「关于」
        if self.backend.take_show_about_request() {
            self.show_about_dialog = true;
        }

        /* 帧率: 实时条要动 → 聚焦 100ms / 失焦 250ms。
         * Lite 没有主版那套三档降频 (无最小化态)。 */
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        ctx.request_repaint_after(Duration::from_millis(if focused { 100 } else { 250 }));

        let th = self.theme();
        let audio = self.backend.audio_frame();
        let tele = self.backend.audio_telemetry();
        let status = self.backend.audio_status_code();

        self.lite_header(ctx, &th, st, &audio, tele.as_ref(), status);

        let page = st.page;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(th.bg)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                widgets::paint_top_glow(ui, &th);

                // 操作反馈条 (只活 4 秒, 不占常驻版面)
                if let Some(msg) = st.toast_text().map(|s| s.to_string()) {
                    toast_bar(ui, &th, &msg);
                }

                /* ★R2.18 关键: 显式 `max_height(available_height)`。
                 * 只写 `auto_shrink([false; 2])` 时, 内容比窗口高的情况下
                 * 滚动区会按内容高度撑开, 把底栏状态条顶出窗口外
                 * （截图验收发现: 音频页内容长, 底栏消失; 白名单页内容短, 底栏正常）。
                 * 给定上限后滚动区才会真正"内部滚动", 底栏恒在窗口底部。 */
                let view_h = ui.available_height();
                egui::ScrollArea::vertical()
                    .max_height(view_h)
                    .auto_shrink([false; 2])
                    .id_salt(("lite_scroll", page as u8))
                    .show(ui, |ui| match page {
                        LitePage::Audio => {
                            self.lite_audio_page(ui, &th, &audio, &tele, status, st);
                        }
                        LitePage::TriggerRumble => {
                            // 与主版完全同源: 同一套扳机曲线 + 音频反馈混合渲染。
                            self.render_trigger_rumble_page(ui);
                        }
                        LitePage::ForceFeedback => {
                            // 与主版同源: 力反馈扳机独立卡片。
                            self.render_force_feedback_page(ui);
                        }
                        LitePage::Whitelist => {
                            self.lite_whitelist_page(ui, &th, st);
                        }
                        LitePage::Settings => {
                            self.lite_settings_page(ui, &th, st, &audio, tele.as_ref(), status);
                        }
                    });
            });

        /* ── 弹窗与浮窗 (都在 CentralPanel 之后, 盖在最上层) ── */
        // 检查更新: 拉快照 + 到期自动检查 (与完整版同一份) + 右下角小浮窗 + 更新面板
        self.tick_update();
        self.render_update_overlay(ctx);
        // 关于 (完整版同一个弹窗)
        if self.show_about_dialog {
            let dark = self.dark_mode;
            crate::gui::about_dialog::render_about_dialog(
                ctx,
                dark,
                &mut self.show_about_dialog,
                &self.translations,
            );
        }
        // 关闭确认 (完整版同一个弹窗: 最小化到托盘 / 退出 / 取消)
        if self.show_close_dialog {
            self.render_close_dialog(ctx);
        }
        // 设备管理 (完整版同一个弹窗)
        if st.show_device_manager {
            let should_close = self.render_device_manager_dialog(ctx, &mut st.device_manager);
            if should_close {
                st.show_device_manager = false;
                st.device_manager = None;
            }
        }
    }

    /// 顶栏: 品牌 + Lite 徽章 + 页签 + 窗口按钮，下面再跟一行**常驻状态**。
    ///
    /// 状态行为什么放在顶栏而不是底栏：底栏（`TopBottomPanel::bottom`）在本项目里
    /// 遇到"内容比窗口高"时会被顶出可视区（截图验收实测：音频页丢失、白名单页正常），
    /// 排查成本高于收益。挪到顶栏后恒定可见，也少一条横条、多给内容 30px。
    fn lite_header(
        &mut self,
        ctx: &egui::Context,
        th: &Theme,
        st: &mut LiteState,
        audio: &AudioHapticsConfig,
        tele: Option<&AudioTelemetry>,
        status: u8,
    ) {
        egui::TopBottomPanel::top("lite_header")
            .frame(
                egui::Frame::NONE
                    .fill(th.surface)
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                /* 拖动区必须先于按钮注册: egui 命中测试平局取"后注册者"胜,
                 * 后注册会盖住按钮导致点不动 (与完整版 render_top_bar 同一口径)。 */
                self.render_title_bar_drag(ui, ctx);

                ui.horizontal(|ui| {
                    /* 品牌: 强调色方块 + 名称 —— 与完整版标题栏同一套视觉语言,
                     * 简版不再另画一个 18px 大字标题。 */
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 5.0, th.accent);
                    ui.add_space(SP_S);
                    ui.label(
                        egui::RichText::new("DfoVibration")
                            .size(15.0)
                            .family(Theme::font_bold())
                            .color(th.title),
                    );
                    ui.add_space(SP_XS);
                    th.badge(ui, "Lite", th.accent_text, th.accent_soft);
                    ui.add_space(SP_L);

                    // 顶部主标签收进同一个紧凑圆角槽（保持原色与 RADIUS_CTRL）
                    egui::Frame::NONE
                        .fill(th.faint)
                        .stroke(egui::Stroke::new(1.0, th.stroke))
                        .corner_radius(egui::CornerRadius::same(crate::gui::theme::RADIUS_CTRL))
                        .inner_margin(egui::Margin::same(3))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for page in LitePage::ALL {
                                if tab_button(ui, th, st.page == page, page.tab()) {
                                    st.page = page;
                                }
                            }
                        });

                    /* 右侧: 自绘窗口按钮 (最小化/最大化/关闭) + 版本号。
                     * 复用完整版 `render_window_controls`, 三按钮的尺寸/悬停色/
                     * 图标与完整版完全一致; 关闭走 ViewportCommand::Close →
                     * on_exit 里 backend.quit() 落盘退出。 */
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.render_window_controls(ui, ctx);
                        ui.add_space(SP_M);
                        ui.label(th.hint_text(crate::update::APP_VERSION));
                    });
                });

                /* 音频页已在工具栏和 Hero 卡内合并显示状态与范围，不再重复叠一层顶栏。 */
                if st.page != LitePage::Audio {
                    ui.add_space(SP_XS);
                    widgets::hairline(ui, th);
                    ui.add_space(SP_XS);
                    let (color, text) = footer_status(th, audio.enabled, status, tele);
                    let entries = effective_whitelist_count(self);
                    ui.horizontal(|ui| {
                        widgets::status_dot(ui, color, false, 3.5);
                        ui.add_space(SP_XS);
                        ui.label(egui::RichText::new(text).size(11.5).color(th.text_weak));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(th.hint_text(match entries {
                                0 => "名单空 · 所有程序都生效".to_string(),
                                n => format!("名单 {n} 个"),
                            }));
                        });
                    });
                }
            });
    }

}

/* ══════════════════════════ 小工具 ══════════════════════════ */

/// 分段页签按钮 (选中 = 深档主色实底 + 白字; 未选中透明底)。
fn tab_button(ui: &mut egui::Ui, th: &Theme, active: bool, text: &str) -> bool {
    let (fill, fg) = if active {
        (th.btn_primary, egui::Color32::WHITE)
    } else {
        (egui::Color32::TRANSPARENT, th.text_weak)
    };
    ui.add_sized(
        [82.0, 26.0],
        egui::Button::new(egui::RichText::new(text).size(12.5).color(fg))
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(crate::gui::theme::RADIUS_CHIP)),
    )
    .clicked()
}

/// 操作反馈条 (青/绿底一句话)。
fn toast_bar(ui: &mut egui::Ui, th: &Theme, msg: &str) {
    egui::Frame::NONE
        .fill(th.good_soft)
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(egui::RichText::new(msg).size(12.5).color(th.good));
        });
    ui.add_space(SP_S);
}

/// 取文件名的尾段 (`E:\a\dnf.exe` → `dnf.exe`)。
pub(super) fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .trim()
        .to_string()
}

/// 当前**实际生效**的名单 + 是否来自"完整版连发名单"。
///
/// 音频引擎的白名单来源有两种 (`whitelist_source`):
/// - `macro`(默认) → 读 `config.process_whitelist` (完整版那份)；
/// - `custom` → 读 `audio_haptics.whitelist_processes` (Lite 自己这份)。
/// Lite 页面永远显示"实际生效的那一份", 这样"看到的 == 生效的";
/// 一旦用户改动, 就整表落到 custom (见 `BackendService::audio_whitelist_commit`)。
pub(super) fn effective_whitelist(gui: &SorahkGui) -> (Vec<String>, bool) {
    gui.backend.with_config(|c| {
        let (entries, from_macro) = selected_whitelist(c);
        (entries.to_vec(), from_macro)
    })
}

fn selected_whitelist(c: &crate::config::AppConfig) -> (&[String], bool) {
    if c.audio_haptics.whitelist_source.eq_ignore_ascii_case("custom") {
        (&c.audio_haptics.whitelist_processes, false)
    } else {
        (&c.process_whitelist, true)
    }
}

fn effective_whitelist_count(gui: &SorahkGui) -> usize {
    gui.backend.with_config(|c| selected_whitelist(c).0.len())
}

/// 底栏状态文案 + 颜色。
fn footer_status(
    th: &Theme,
    enabled: bool,
    status: u8,
    tele: Option<&AudioTelemetry>,
) -> (egui::Color32, String) {
    if !enabled {
        return (th.hint, "音频震动已关闭".to_string());
    }
    let name = audio_status_name(status);
    let fg = tele
        .map(|t| file_name(&t.wl_foreground))
        .filter(|s| !s.is_empty());
    /* ★R2.18: 开关已开但引擎还没上报状态 (启动后前 200ms) —— 说"启动中",
     * 不能说"已关闭"（那会和 hero 卡的"已开启"自相矛盾, R2.16b 踩过同类坑）。 */
    if status == crate::state::audio_state::AUDIO_STATUS_OFF {
        return (th.warn, "启动中（等引擎接上声音）".to_string());
    }
    let text = match status {
        crate::state::audio_state::AUDIO_STATUS_RUNNING => match fg {
            Some(f) => format!("{name} · 正在为 {f} 震动"),
            None => format!("{name} · 跟随系统声音"),
        },
        _ => name.to_string(),
    };
    let color = if status == crate::state::audio_state::AUDIO_STATUS_RUNNING {
        th.good
    } else {
        th.warn
    };
    (color, text)
}

/* ══════════════════════════ 入口 ══════════════════════════ */

/// ★R2.19 简版启动默认值（`run()` 与无头截图共用，保证"截图 == 真机"）。
///
/// `audio_algorithm_mode` 为 `None` = 用户**从未显式选过**算法模式（新装 / 旧配置）。
/// 只有这种情况才套用 **B（智能增强）**；显式选过 A（`Some("a")`）的用户尊重原选择。
/// 只改内存、不主动落盘 —— 用户一旦在界面上点过模式，就会自然写回配置文件，
/// 因此不会悄悄改掉完整版用户的既有手感。
pub(crate) fn apply_lite_defaults(cfg: &mut AppConfig) {
    if cfg.audio_haptics.audio_algorithm_mode.is_none() {
        cfg.audio_haptics.audio_algorithm_mode = Some("b".to_string());
        cfg.audio_haptics.smart_enabled = true;
    }
}
