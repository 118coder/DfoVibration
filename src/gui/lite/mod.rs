//! ★R2.17 简易版 (Lite) —— 只保留「音频震动」+「白名单」两页。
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
//! - **简版自己写的只有**: 窗口壳 (顶栏/底栏/页签)、门槛开关 (简单/进阶/全部)、
//!   音频页那一行"生效范围"、以及白名单页。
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
//! └ 白名单页: 生效范围 + 名单(3 秒捕获添加) ───────────┘
//! ```
//!
//! ## 关键取舍 (R2.18)
//! - **不砍功能, 只分层**: 完整版音频页的 11 张卡片简版全都在, 只是默认先给
//!   最常用的 5 块, 「进阶 / 全部」逐级展开。设计说明见 `docs/design/lite-ui.md`。
//! - **不另做视觉**: 所有卡片调用主版同一批 `audio_*_card` 函数, 主题/控件/间距
//!   与完整版同源; 简版自己只写了窗口壳、门槛开关、生效范围一行、白名单页。

mod audio;
mod whitelist;

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::backend::{Backend, BackendService};
use crate::config::{AppConfig, AudioHapticsConfig};
use crate::gui::theme::{SP_L, SP_S, SP_XS, Theme};
use crate::gui::{SorahkGui, fonts, widgets};
use crate::state::AppState;
use crate::state::audio_state::{AudioTelemetry, audio_status_name};

/// Lite 的两页。顺序 = 使用频次: 日常在「音频震动」，白名单只设一次。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LitePage {
    /// 音频震动 (开关 / 实时 / 场景 / 强度)
    Audio,
    /// 白名单 (对哪个游戏生效)
    Whitelist,
}

impl LitePage {
    pub const ALL: [LitePage; 2] = [LitePage::Audio, LitePage::Whitelist];

    fn tab(self) -> &'static str {
        match self {
            LitePage::Audio => "音频震动",
            LitePage::Whitelist => "白名单",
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
}

impl Default for LiteState {
    fn default() -> Self {
        Self {
            page: LitePage::Audio,
            density: Density::Simple,
            toast: None,
            capture_at: None,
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

/* ══════════════════════════ 窗口壳 ══════════════════════════ */

/// Lite 主窗口。内部只持有一个 `SorahkGui`(拿 backend/主题) + 自己的瞬态。
pub struct LiteApp {
    gui: SorahkGui,
    st: LiteState,
}

impl LiteApp {
    fn new(backend: Backend) -> Self {
        Self {
            gui: SorahkGui::new(backend),
            st: LiteState::default(),
        }
    }
}

impl eframe::App for LiteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let Self { gui, st } = self;
        gui.lite_frame(ctx, st);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // 落盘 + 通知运行线程收尾 (与主版同一语义)
        self.gui.backend.quit();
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

        /* 帧率: 实时条要动 → 聚焦 100ms / 失焦 250ms。
         * Lite 没有托盘与隐藏态, 不需要主版那套三档降频。 */
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        ctx.request_repaint_after(Duration::from_millis(if focused { 100 } else { 250 }));

        let th = self.theme();
        let audio = self.backend.with_config(|c| c.audio_haptics.clone());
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
                        LitePage::Whitelist => {
                            self.lite_whitelist_page(ui, &th, st);
                        }
                    });
            });
    }

    /// 顶栏: 品牌 + Lite 徽章 + 两页分段 + 版本号，下面再跟一行**常驻状态**。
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
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(th.h2("DfoVibration"));
                    ui.add_space(SP_XS);
                    th.badge(ui, "Lite", th.accent_text, th.accent_soft);
                    ui.add_space(SP_L);

                    for page in LitePage::ALL {
                        if tab_button(ui, th, st.page == page, page.tab()) {
                            st.page = page;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(th.hint_text(crate::update::APP_VERSION));
                    });
                });

                /* 第二行: 常驻事实 (引擎状态 / 名单条数 / 当前前台程序)。
                 * 切到白名单页时也看得见"现在在给谁震"。 */
                ui.add_space(SP_XS);
                widgets::hairline(ui, th);
                ui.add_space(SP_XS);
                let (color, text) = footer_status(th, audio.enabled, status, tele);
                let entries = effective_whitelist(self).0.len();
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
            });
    }

}

/* ══════════════════════════ 小工具 ══════════════════════════ */

/// 分段页签按钮 (选中 = 强调色实底 + 白字)。
fn tab_button(ui: &mut egui::Ui, th: &Theme, active: bool, text: &str) -> bool {
    let (fill, fg) = if active {
        (th.accent, egui::Color32::WHITE)
    } else {
        (th.faint, th.text_weak)
    };
    ui.add_sized(
        [96.0, 30.0],
        egui::Button::new(egui::RichText::new(text).size(13.0).color(fg))
            .fill(fill)
            .corner_radius(9.0),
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
    let (src, macro_list, custom_list) = gui.backend.with_config(|c| {
        (
            c.audio_haptics.whitelist_source.clone(),
            c.process_whitelist.clone(),
            c.audio_haptics.whitelist_processes.clone(),
        )
    });
    if src.eq_ignore_ascii_case("custom") {
        (custom_list, false)
    } else {
        (macro_list, true)
    }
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

/// Lite 版入口: 装配 (配置 → 运行态 → 音频引擎 → 后端) → 开窗。
///
/// 与 `main.rs` 的差别只有"少了什么": 不装键盘/鼠标钩子、不起连发 worker、
/// 不注入、不挂托盘、不检查更新 —— 因此系统层面零全局按键拦截。
pub fn run() -> anyhow::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!(" @ {}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        crate::util::crash_log("PANIC", &format!("{}{loc}", info));
    }));

    let config = match AppConfig::load_or_create("Config.toml") {
        Ok(cfg) => cfg,
        Err(e) => return crate::gui::show_error(&format!("Failed to load configuration: {e}")),
    };

    let (language, always_on_top) = (config.language, config.always_on_top);

    let state = match AppState::new(config.clone()) {
        Ok(state) => Arc::new(state),
        Err(e) => {
            return crate::gui::show_error(&format!("Failed to initialize application state: {e}"));
        }
    };

    // 音频震动引擎 —— Lite 的全部功能都在这里 (关闭态空转, 零副作用)
    crate::audio_haptics::spawn(state.clone());

    let backend: Backend = Arc::new(BackendService::new(state, config, "Config.toml"));

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1000.0, 760.0])
        .with_min_inner_size([880.0, 620.0])
        .with_resizable(true)
        .with_title("DfoVibration Lite —— 音频震动 (简版)")
        .with_icon(crate::gui::utils::create_icon())
        .with_taskbar(true)
        .with_visible(true);
    if always_on_top {
        viewport = viewport.with_always_on_top();
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "DfoVibration Lite",
        options,
        Box::new(move |cc| {
            fonts::load_fonts(&cc.egui_ctx, language);
            Ok(Box::new(LiteApp::new(backend)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Failed to run Lite GUI: {e}"))
}
