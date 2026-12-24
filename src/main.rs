// Hide console window in release mode
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// ★R2.16 内存: 全局分配器 = mimalloc。
///
/// Windows 默认系统堆在多线程小对象场景下碎片重、空闲后不归还, 表现为
/// 「用着用着内存往上涨」。mimalloc 在同样负载下 RSS 更低、曲线更平。
/// 体积代价实测 +98 KB; 回退方式: 删掉这三行 + Cargo.toml 里的 mimalloc 依赖。
#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod audio_haptics;
/// 独立 Xbox 音频处理/运行时（与 lib.rs 同步声明；主版不启动它）。
mod haptics_xbox;
/// ★R2.14 前后端分离: 后端服务门面 (与 lib.rs 同步声明)
mod backend;
mod config;
mod gui;
mod hid_layout;
/* ★v24.19b 手柄隐藏暂时下线 —— 与 lib.rs 同步 (实现已移至 docs/frozen/hidhide.rs)。 */
// mod hidhide;
mod i18n;
/// ★R2.22 原生手柄震动 (与 lib.rs 同步声明; bin 各自编译一份模块树)
mod native_haptics;
mod pad_identity;
/// ★R2.23 单文件配置打包 (与 lib.rs 同步声明)
mod pack;
mod input_manager;
mod input_ownership;
mod job_presets;
mod keyboard;
mod auto_inject;
mod mouse;
mod rawinput;
mod safety;
mod sequence;
mod signal;
mod state;
mod tray;
/// ★v24.55 检查更新 (与 lib.rs 同步声明)
mod update;
/// ★R2.14 前后端分离: UI↔后端 契约层 (与 lib.rs 同步声明)
mod ui_api;
mod util;
mod vibration;
mod xinput;

use std::sync::Arc;
use std::thread;

use anyhow::Result;
use config::AppConfig;
use gui::{SorahkGui, show_error};
use input_manager::InputManager;
use keyboard::KeyboardHook;
use mouse::MouseHook;
use state::AppState;
use tray::TrayIcon;

/// 全局 panic hook: 任何线程的未捕获 panic 先写崩溃日志(SorahkDFO_crash.log),
/// 再按 panic = "unwind" 策略解栈 —— 进程绝不被单个 panic 直接杀掉。
fn setup_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!(" @ {}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        util::crash_log("PANIC", &format!("{}{loc}", info));
    }));
}

/// 截图只读，不得走正常启动的建档、路线迁移或坏文件隔离流程。
fn read_headless_config(path: &std::path::Path) -> AppConfig {
    let mut cfg = AppConfig::load_from_file(path).unwrap_or_default();
    if !cfg.load_vibration_from_file(AppConfig::vibration_path_for(path)).unwrap_or(false) {
        cfg.vibration = config::VibrationConfig::default();
        cfg.vibration_presets = config::default_vibration_presets();
    }
    cfg
}

#[test]
fn preview_never_creates_repairs_or_migrates_user_files() {
    let dir = std::env::temp_dir().join(format!("sorahk_preview_{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("Config.toml");
    let vib = AppConfig::vibration_path_for(&path);
    let _ = read_headless_config(&path);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    std::fs::write(&vib, "[broken").unwrap();
    for legacy in [false, true] {
        let mut cfg = AppConfig::default();
        cfg.vib_legacy_client = legacy;
        cfg.save_config_only(&path).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert_eq!(read_headless_config(&path).vib_legacy_client, legacy);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(std::fs::read_to_string(&vib).unwrap(), "[broken");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(vib).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

/// `--headless-shots` 的实现: 读配置 → 批量渲染导出 → 打印清单后退出。
fn run_headless_shots(plan: &gui::headless_shots::ShotPlan) -> Result<()> {
    let pack_path = std::path::Path::new(crate::pack::PACK_FILE);
    let cfg_path = if pack_path.exists() {
        pack_path
    } else {
        std::path::Path::new("Config.toml")
    };
    let config = read_headless_config(cfg_path);

    println!(
        "[headless] 输出目录: {} · 尺寸 {}x{} @{}x · 主题 {:?}",
        plan.opts.out_dir.display(),
        plan.opts.width,
        plan.opts.height,
        plan.opts.pixels_per_point,
        plan.themes
    );

    let shots = gui::headless_shots::run(plan, &config)?;
    for s in &shots {
        println!(
            "[headless] {} -> {} ({}x{})",
            s.name,
            s.path.display(),
            s.width,
            s.height
        );
    }
    println!("[headless] 完成, 共 {} 张", shots.len());
    Ok(())
}

fn main() -> Result<()> {
    /* ★R2.21 声明本 exe 版本, 供更新面板"跟随当前版本"识别 (主程序 = 完整版) */
    update::set_edition(update::Edition::Sorahk);
    setup_panic_hook();

    /* 无头截图模式: 在任何钩子/引擎/托盘起线程之前分流。
     * 这条路径完全不碰输入钩子、震动引擎与托盘, 只读配置 + 渲染 PNG,
     * 所以可在 CI / 无桌面的远程机器上跑。 */
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if let Some(plan) = gui::headless_shots::ShotPlan::from_args(&argv) {
        return run_headless_shots(&plan);
    }

    signal::set_control_ctrl_handler()?;

    // 紧急保险键: Ctrl+Alt+Shift+A 强制退出。
    // 独立线程注册全局热键, 即使注入/连发失控导致键盘鼠标几乎无法操作,
    // 此热键仍能生效并立即终止进程(注册失败时静默跳过, 不影响正常运行)。
    safety::start_emergency_hotkey();

    // Load config or create default if not exists
    let mut config = match AppConfig::load_or_create(crate::pack::PACK_FILE) {
        Ok(cfg) => cfg,
        Err(e) => {
            let error_msg = format!("Failed to load configuration: {}", e);
            return show_error(&error_msg);
        }
    };

    // 旧配置只补模式记忆和稳定身份；精确数值及自定义名称保持原样。
    config.audio_haptics.capture_active_mode();

    /* ★R2.22: 应用原生手柄震动开关 (PS5/NS)。默认开、蓝牙关。 */
    native_haptics::set_enabled(config.native_haptics.enabled);
    native_haptics::set_bluetooth(config.native_haptics.bluetooth);

    /* ★R2.14: 「仅用连发」(dfo_player=false) → 震动关闭并落盘 (原 SorahkGui::new 的启动修正
     * 移到装配处、AppState 构造前 —— 保证运行态镜像的就是修正后的配置)。 */
    if !config.dfo_player && config.vibration.enabled {
        config.vibration.enabled = false;
        let _ = config.save_vibration_to_file(AppConfig::vibration_path_for(crate::pack::PACK_FILE));
    }

    /* ★R2.12: 手改 Config.toml / 导入配置都绕过了 GUI 建键时的组合键校验,
     * 启动后补一次只读体检。有问题只写运行日志, 绝不改动或丢弃用户配置。 */
    for issue in crate::gui::gamepad_mapping::validate_all_chords(&config) {
        crate::vibration::vib_log(&format!("[chord] config-check | {issue}"));
    }

    let app_state = Arc::new(match AppState::new(config.clone()) {
        Ok(state) => state,
        Err(e) => {
            let error_msg = format!("Failed to initialize application state: {}", e);
            return show_error(&error_msg);
        }
    });

    // Start keyboard hook in a separate thread BEFORE GUI
    // Create hook INSIDE the thread to ensure proper message loop
    let keyboard_state = app_state.clone();
    util::spawn_supervised("keyboard_hook", move || {
        let _ = match KeyboardHook::new(keyboard_state.clone()) {
            Ok(hook) => hook.run_message_loop(),
            Err(e) => {
                util::crash_log("KEYBOARD_HOOK_INIT", &e.to_string());
                Err(e)
            }
        };
    });

    // Start mouse hook in a separate thread
    let mouse_state = app_state.clone();
    util::spawn_supervised("mouse_hook", move || {
        if let Err(e) = MouseHook::run_message_loop(&mouse_state) {
            util::crash_log("MOUSE_HOOK_INIT", &e.to_string());
        }
    });

    // Start input manager
    let _input_manager = match InputManager::new(
        app_state.clone(),
        config.hid_baselines.clone(),
        config.device_api_preferences.clone(),
    ) {
        Ok(manager) => manager,
        Err(e) => {
            let error_msg = format!("Failed to initialize input manager: {}", e);
            return show_error(&error_msg);
        }
    };

    // Start vibration engine (reads DFO battle events via shared memory)
    vibration::run(app_state.clone());

    // ★v24.50 音频震动引擎 (独立可选, 默认关; 关闭态空转零副作用)
    audio_haptics::spawn(app_state.clone());

    // ★S1 ACT1 老方案: 免 Loader 自动注入线程 (路线关闭时线程待机不注入;
    // 检测到 DNF.exe 且 DLL 就位才注入, 普通连发玩家零影响)
    auto_inject::run(app_state.clone());

    // Give hooks and input managers time to initialize
    thread::sleep(std::time::Duration::from_millis(200));

    // Start tray icon if enabled
    if app_state.show_tray_icon() {
        let tray_state = app_state.clone();
        util::spawn_supervised("tray", move || {
            match TrayIcon::new(tray_state.should_exit.clone()) {
                Ok(mut tray) => {
                    let language = tray_state.language();
                    let translations = crate::i18n::CachedTranslations::new(language);
                    let msg = translations.tray_notification_launched().to_string();
                    let _ = tray.show_info(&msg);
                    let _ = tray.run_message_loop();
                }
                Err(e) => {
                    util::crash_log("TRAY_INIT", &e.to_string());
                }
            }
        });
    }

    /* ★R2.14 前后端分离: 后端服务门面 —— 配置权威/保存调度/命令分派全归它。
     * AppState/钩子/引擎的接线保持不变 (app_state 照旧共享)。 */
    let backend = std::sync::Arc::new(backend::BackendService::new(
        app_state.clone(),
        config,
        crate::pack::PACK_FILE,
    ));

    let gui_result = SorahkGui::run(backend);

    gui_result
}
