//! ★R2.17 简易版 (Lite) —— 只保留「白名单」+「音频震动」两页。
//!
//! ## 定位
//! 给「只想用音频震动、完全不碰连发/映射」的玩家一个零学习成本的入口:
//! 装上就能用, 界面上只有两个开关位置, 没有任何连发/宏/手柄映射的痕迹。
//!
//! ## 复用 (不复制粘贴)
//! 页面渲染直接调用主版的两个页面函数:
//! - `SorahkGui::render_whitelist_page` —— 进程白名单列表
//! - `SorahkGui::render_audio_haptics_page` —— 整套音频震动页 (含它自带的
//!   「听哪些声音」卡片、预设宫格、实时监测、手感调节)
//!
//! 配置 (`AppConfig`)、后端 (`BackendService`)、音频引擎 (`audio_haptics`)
//! 与主版是**同一份代码**。本文件只负责「窗口 + 两页导航」这一层壳, 因此
//! 主版改页面 = Lite 自动跟着改, 不存在两份 UI 各自漂移的问题。
//!
//! ## 隔离 (与主版互不冲突)
//! - 独立 bin (`sorahk-lite`), `src/main.rs` 一行未改。
//! - **不安装键盘/鼠标钩子**, 也不启动连发 worker / 注入 / 托盘:
//!   Lite 版本在系统层面不存在任何全局按键拦截 (连"切换键"都没有),
//!   从根上不可能复现 R2.17 修掉的 Delete 被吞问题。
//! - 与主版共用 `Config.toml` (白名单、音频预设、手感参数全部互通),
//!   但**不要同时运行两个版本** (最后退出的那个会覆盖配置)。

use std::sync::Arc;

use eframe::egui;

use crate::backend::{Backend, BackendService};
use crate::config::AppConfig;
use crate::gui::theme::{SP_L, SP_M, SP_S, Theme};
use crate::gui::{SorahkGui, fonts, widgets};
use crate::state::AppState;

/// Lite 的两页。顺序 = 用户操作顺序: 先决定"对谁生效", 再调"震得怎么样"。
#[derive(Clone, Copy, PartialEq, Eq)]
enum LitePage {
    /// 进程白名单 (哪几个程序才响应音频震动)
    Whitelist,
    /// 音频震动 (开关 / 模式 / 预设 / 手感)
    Audio,
}

impl LitePage {
    const ALL: [LitePage; 2] = [LitePage::Whitelist, LitePage::Audio];

    fn tab(self) -> &'static str {
        match self {
            LitePage::Whitelist => "白名单",
            LitePage::Audio => "音频震动",
        }
    }

    fn title(self) -> &'static str {
        match self {
            LitePage::Whitelist => "进程白名单",
            LitePage::Audio => "音频震动",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            LitePage::Whitelist => "只有名单里的程序才会触发震动；名单为空时对所有程序生效",
            LitePage::Audio => "把游戏声音实时变成手柄震动 —— 开开关、选模式、调手感即可",
        }
    }
}

/// Lite 主窗口状态。内部持有一个 `SorahkGui`, 只是借用它的两个页面渲染器。
pub struct LiteApp {
    gui: SorahkGui,
    page: LitePage,
    /// 已应用的样式对应主题 (None = 还没应用过), 只在主题变化时 set_style。
    applied_style_dark: Option<bool>,
}

impl LiteApp {
    fn new(backend: Backend) -> Self {
        Self {
            gui: SorahkGui::new(backend),
            page: LitePage::Audio,
            applied_style_dark: None,
        }
    }

    /// 顶部条: 品牌 + 两页分段导航 + 版本号。
    fn render_header(&mut self, ctx: &egui::Context, th: &Theme) {
        egui::TopBottomPanel::top("lite_header")
            .frame(
                egui::Frame::NONE
                    .fill(th.surface)
                    .inner_margin(egui::Margin::symmetric(14, 9)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(th.h2("DfoVibration Lite"));
                    ui.add_space(SP_S);
                    ui.label(th.hint_text("简版 · 只有白名单与音频震动"));
                    ui.add_space(SP_L);

                    for page in LitePage::ALL {
                        if tab_button(ui, th, self.page == page, page.tab()) {
                            self.page = page;
                        }
                    }

                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.label(th.hint_text(crate::update::APP_VERSION));
                        },
                    );
                });
            });
    }
}

impl eframe::App for LiteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 退出请求 (backend.quit 由 on_exit 统一做落盘)
        if self.gui.backend.should_exit() {
            self.gui.backend.flush_all();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        /* 主题样式只在变化时应用 (与主窗口同口径: set_style 会整份克隆 Style) */
        let dark = self.gui.dark_mode();
        if self.applied_style_dark != Some(dark) {
            let style = if dark {
                &self.gui.cached_dark_style
            } else {
                &self.gui.cached_light_style
            };
            ctx.set_style(style.clone());
            self.applied_style_dark = Some(dark);
        }

        /* 帧率: 音频页有频谱/马达电平, 需要持续重绘 —— 聚焦 100ms, 失焦 250ms。
         * (Lite 没有托盘/隐藏态, 不需要主版那套三档降频) */
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        ctx.request_repaint_after(std::time::Duration::from_millis(if focused {
            100
        } else {
            250
        }));

        let th = self.gui.theme();
        self.render_header(ctx, &th);

        let page = self.page;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(th.bg)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                widgets::paint_top_glow(ui, &th);
                widgets::page_header(ui, &th, page.title(), page.hint());
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        match page {
                            LitePage::Whitelist => self.gui.render_whitelist_page(ui),
                            LitePage::Audio => {
                                self.gui.render_audio_haptics_page(ui, ctx);
                            }
                        }
                        ui.add_space(SP_M);
                    });
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // 落盘 + 通知运行线程收尾 (与主版同一语义)
        self.gui.backend.quit();
    }
}

/// 分段式页签按钮 (选中 = 强调色实底 + 白字)。
fn tab_button(ui: &mut egui::Ui, th: &Theme, active: bool, text: &str) -> bool {
    let (fill, fg) = if active {
        (th.accent, egui::Color32::WHITE)
    } else {
        (th.faint, th.text_weak)
    };
    ui.add_sized(
        [104.0, 30.0],
        egui::Button::new(egui::RichText::new(text).size(13.0).color(fg))
            .fill(fill)
            .corner_radius(9.0),
    )
    .clicked()
}

/// Lite 版入口: 装配 (配置 → 运行态 → 音频引擎 → 后端) → 开窗。
///
/// 与 `main.rs` 的差别只有"少了什么":
/// 不装键盘/鼠标钩子、不起连发 worker、不注入、不挂托盘、不检查更新。
/// 因此 Lite 版本在系统层面零全局按键拦截。
pub fn run() -> anyhow::Result<()> {
    // 崩溃日志与主版同一套 (Lite 也有 WASAPI 采集线程, 出问题要能查)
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

    /* 音频震动引擎 —— Lite 的全部功能都在这里 (关闭态空转, 零副作用) */
    crate::audio_haptics::spawn(state.clone());

    let backend: Backend = Arc::new(BackendService::new(state, config, "Config.toml"));

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1000.0, 760.0])
        .with_min_inner_size([860.0, 600.0])
        .with_resizable(true)
        .with_title("DfoVibration Lite —— 音频震动 (简版)")
        .with_icon(crate::gui::utils::create_icon())
        .with_taskbar(true)
        .with_visible(true);
    // Lite 用系统标题栏 (没有自绘标题栏那一层, 少一份拖拽/最大化逻辑)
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
