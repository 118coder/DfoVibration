//! ★R2.19 简易版 (Lite) 的**装配层**：读配置 → 起引擎 → 开窗 → 退出落盘。
//!
//! ## 为什么单独一个模块，而不是塞进 `gui::lite`
//! `tests/architecture_tests.rs` 的 `gui_dependency_allowlist` 规定
//! **GUI 层不得直接引用 `crate::vibration`**（钩子/引擎/托盘这类"接线与系统层"
//! 只能由启动层触碰）。简版需要起震动线程，所以装配放在这里，
//! `gui::lite` 退化成纯界面（`lite_frame` + 两个页面）。
//!
//! ## 与完整版 `main.rs` 的差别（只有"少了什么"）
//! 不装键盘/鼠标钩子、不起连发 worker、不注入、不做自动注入。
//! 因此简版在系统层面**零全局按键拦截**。
//!
//! 保留的是"用得上"的那几样（★R2.19）：**系统托盘**（显示窗口 / 关于 / 退出）、
//! **检查更新**（到期自动检查 + 设置页手动检查 + 右下角小浮窗）、
//! **设置页**（外观语言 / 设备管理 / 更新 / 关于）。
//! ★R2.19b 起托盘走 `lite_tray::LiteTray`（独立实现），不再复用完整版那份
//! 依赖键盘钩子全局态的托盘；简版 UI/引擎/白名单/更新一行未改。
//!
//! ## 但引擎一条都不能少（★R2.19 的教训）
//! ```text
//! audio_haptics::spawn  →  采集 + 频谱 + 算左右马达电平（只写原子量）
//! vibration::run        →  每 15ms 把电平真正写进 XInput 马达（max 合流）
//! ```
//! R2.17/R2.18 的简版只起了前者：界面上频谱在跳、手柄一动不动。
//! 简版没有 DLL 共享内存可读，游戏通道恒 0，等价于"纯音频输出"。

use std::sync::Arc;

use eframe::egui;

use crate::backend::{Backend, BackendService};
use crate::config::AppConfig;
use crate::gui::lite::{LiteState, apply_lite_defaults};
use crate::gui::{SorahkGui, show_error};
use crate::state::AppState;

/// Lite 主窗口。内部只持有一个 `SorahkGui`（拿 backend/主题）+ 自己的瞬态。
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
        // 落盘 + 通知运行线程收尾（与完整版同一语义）
        self.gui.backend.quit();
        /* ★修复"退出后后台残留": 与完整版一致, 落盘后强制终止进程,
         * 确保所有后台线程随进程一并结束, 不留下驻留内存。 */
        #[cfg(not(test))]
        std::process::exit(0);
    }
}

/// 简版入口：装配 → 开窗。`src/lite_main.rs` 只调这一行。
pub fn run() -> anyhow::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!(" @ {}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        crate::util::crash_log("PANIC", &format!("{}{loc}", info));
    }));

    let start_in_tray = crate::backend::startup::prepare_launch()?;
    let existing_config = std::path::Path::new(crate::pack::PACK_FILE).exists()
        || std::path::Path::new("Config.toml").exists();
    let mut config = match AppConfig::load_or_create(crate::pack::PACK_FILE) {
        Ok(cfg) => cfg,
        Err(e) => return show_error(&format!("Failed to load configuration: {e}")),
    };

    // 仅新建配置选 B；已有旧配置的 None 仍按原 smart_enabled 推导，不能升级时改手感。
    if !existing_config {
        apply_lite_defaults(&mut config);
    }

    // 旧配置只补模式记忆和稳定身份；显示别名由界面处理。
    config.audio_haptics.capture_active_mode();

    // 保留用户的原生震动总开关；旧版蓝牙设置在读配置时已统一为开启。
    crate::native_haptics::set_enabled(config.native_haptics.enabled);
    crate::native_haptics::set_bluetooth(config.native_haptics.bluetooth);
    if !existing_config {
        config.save_config_only(crate::pack::PACK_FILE)?;
    }

    let (language, always_on_top) = (config.language, config.always_on_top);

    let state = match AppState::new(config.clone()) {
        Ok(state) => Arc::new(state),
        Err(e) => {
            return show_error(&format!("Failed to initialize application state: {e}"));
        }
    };

    /* 两个线程缺一不可（见文件头）。少了 vibration::run 就是"界面在动、手柄不震"。
     * 顺序与完整版 main.rs 保持一致：先起写出线程，再起采集线程。 */
    crate::vibration::run(state.clone());
    crate::audio_haptics::spawn(state.clone());

    /* ★R2.19b 简版专用托盘 (与完整版分流):
     * 老代码复用完整版托盘模块（crate::tray），而那份实现依赖键盘钩子注册的全局 AppState ——
     * 简版不装键盘钩子，托盘线程必然 `TRAY_INIT Failed to get app state`，窗口一隐藏
     * 就没有任何恢复入口。现在 `LiteTray` 直接持 state，菜单也去掉连发暂停项。
     * 真正退出仍走托盘菜单 / 关闭确认弹窗里的「退出」。 */
    let backend: Backend = Arc::new(BackendService::new(
        state.clone(),
        config,
        crate::pack::PACK_FILE,
    ));
    if state.show_tray_icon() || start_in_tray {
        let service = backend.clone();
        crate::util::spawn_supervised("lite-tray", move || {
            match crate::lite_tray::LiteTray::new(
                state.clone(),
                state.should_exit.clone(),
                start_in_tray,
            ) {
                Ok(tray) => {
                    let _session = service.tray_online();
                    if let Err(e) = tray.run_message_loop() {
                        crate::util::crash_log("LITE_TRAY_LOOP", &e.to_string());
                    }
                }
                Err(e) => crate::util::crash_log("LITE_TRAY_INIT", &e.to_string()),
            }
        });
    }
    if start_in_tray && !backend.wait_for_window() {
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1000.0, 760.0])
        .with_min_inner_size([880.0, 620.0])
        .with_resizable(true)
        .with_title(crate::lite_tray::LITE_WINDOW_TITLE)
        .with_icon(crate::gui::utils::create_icon())
        .with_taskbar(true)
        .with_visible(true)
        /* ★R2.19 自绘标题栏（与完整版一致）：无系统边框，
         * 品牌/页签/窗口按钮全在顶栏里画。
         * 拖动 = `render_title_bar_drag`，三按钮 = `render_window_controls`。 */
        .with_decorations(false);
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
            crate::gui::load_app_fonts(&cc.egui_ctx, language);
            Ok(Box::new(LiteApp::new(backend)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Failed to run Lite GUI: {e}"))
}
