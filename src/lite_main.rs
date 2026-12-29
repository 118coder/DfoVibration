//! ★R2.17 简易版 (Lite) 可执行入口 —— 只产出「白名单 + 音频震动」两页。
//!
//! 这个 bin 刻意只有装配的三行: 所有逻辑都在库里 (`sorahk::lite` 装配 + `sorahk::gui::lite` 界面),
//! 与主版 `main.rs` 共享同一份 `config` / `backend` / `audio_haptics` 代码。
//!
//! 为什么单独一个 bin 而不是 feature 开关:
//! - 主版 `cargo build --release` 会同时产出两个 exe, 谁都不会腐烂;
//! - 不需要给主版源码插 `#[cfg(feature = "lite")]`, 主版行为零风险;
//! - 发版时两个产物各自打 zip, 互不干扰。

// Hide console window in release mode
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// 全局分配器与主版一致 (mimalloc): 同一套内存曲线, 同一套体积基线。
#[cfg(not(feature = "system-allocator"))]
#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> anyhow::Result<()> {
    /* ★R2.21 声明本 exe 版本, 供更新面板"跟随当前版本"识别 */
    sorahk::update::set_edition(sorahk::update::Edition::Lite);
    sorahk::lite::run()
}
