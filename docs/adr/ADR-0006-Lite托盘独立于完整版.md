# ADR-0006: Lite 托盘独立于完整版托盘

- 状态: 已采纳 (2026-12-02)
- 背景: R2.19 给简版补系统托盘时复用了完整版 `src/tray.rs`。完整版托盘在
  `TrayIcon::new()` 里读取全局 `AppState`，而那份全局态只由键盘钩子的
  `KeyboardHook::new()` 注册。简版按设计**不装键盘/鼠标钩子**，所以全局态永远为空；
  实机日志出现 `[thread:tray] [TRAY_INIT] Failed to get app state`，托盘线程启动失败，
  窗口隐藏后没有恢复入口，表现为「点最小化到托盘后程序关了」。
- 决策: 新增 `src/lite_tray.rs` 作为简版专用托盘；`src/lite.rs` 用它替换完整版托盘。
  `LiteTray` 直接持有装配层传入的 `Arc<AppState>`，不读全局态；菜单只保留
  「显示窗口 / 关于 / 退出」（去掉连发暂停项）；恢复窗口使用 Lite 自己的标题常量。
  完整版 `src/tray.rs` 不改。
- 理由:
  1. 根因是跨形态耦合，不是托盘 Win32 调用本身 —— 把耦合点直接删掉比给简版
     装一个假键盘钩子更符合「简版零全局按键拦截」的契约；
  2. 简版 UI（`src/gui/lite/**`）、音频引擎、白名单、设置页、更新逻辑一行不动，
     风险面收敛到新增文件和装配层一处接线；
  3. `tests/architecture_tests.rs::lite_tray_is_independent_from_full_tray` 机器锁定
     这条边界，防止后续再接回完整版托盘。
- 不做的事: 本轮不拆 cargo workspace（仍遵守 ADR-0001），不引入 feature 开关，
  不给简版补连发/映射/注入功能，不改 `APP_VERSION`。
- 重新评估触发条件: 若简版托盘与完整版托盘需要共享新的系统级能力（例如统一的
  Toast/AUMID 注册），再把公共部分抽成独立系统层模块，而不是让简版回头依赖
  键盘钩子负责的全局态。
