//! Core modules for the Sorahk auto key press application.
//!
//! This library exposes internal modules for testing purposes.
//! It is not intended for external use as a library.

pub mod audio_haptics;
/// 独立 Xbox 音频处理、配置和事件驱动运行时。
pub mod haptics_xbox;
pub mod config;
pub mod gui;
pub mod hid_layout;
/* ★v24.19b 手柄隐藏暂时下线 (用户决策 2026-09-14: 全部注释, 避免影响主功能)。
 * ★2026-09-27 重构 G: 实现已整体移出编译目录 → docs/frozen/hidhide.rs。
 * 未来重启: 先把该文件移回 src/hidhide.rs, 再取消下行与 main.rs 的注释,
 * 并还原 config.rs / gui 三处接线 (详见 docs/frozen/hidhide.rs 文件头)。 */
// pub mod hidhide;
pub mod i18n;
/// ★R2.19 简版 (Lite) 装配层: 起引擎 + 开窗 (GUI 层不许碰 crate::vibration, 故独立)
pub mod lite;
/// ★R2.14 前后端分离: UI↔后端 契约层 (UiSnapshot/UiEvent/UiCommand)
pub mod ui_api;
/// ★R2.14 前后端分离: 后端服务门面 (配置权威/快照/事件/命令/领域 API)
pub mod backend;
pub mod native_haptics;
pub mod pad_identity;
/// ★R2.23 单文件配置打包 (DfoVibration.pack: gzip TOML + 旧 toml 自动迁移)
pub mod pack;
pub mod input_manager;
pub mod input_ownership;
pub mod job_presets;
pub mod auto_inject;
pub mod rawinput;
pub mod sequence;
pub mod state;
/// 系统托盘 (完整版用; 简版**不用**这一份 —— 它依赖键盘钩子注册的全局态)
pub mod tray;
/// ★R2.19b 简版专用托盘: 直接持有 AppState，不读全局态、无连发暂停项、用 Lite 标题恢复窗口
pub mod lite_tray;
/// ★v24.55 检查更新 (WinHTTP + 多源清单, 不强制、不自动替换 exe)
pub mod update;
pub mod util;
pub mod vibration;
pub mod xinput;

// Re-export types for test modules
pub use config::{AppConfig, KeyMapping};
pub use i18n::{CachedTranslations, Language};
