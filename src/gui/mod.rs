//! GUI module for application interface components.
//!
//! This module provides the graphical user interface using the `egui` framework,
//! including the main window, dialogs, and utility functions.

mod about_dialog;
mod device_info;
pub mod device_manager_dialog;
mod error_dialog;
mod fonts;
mod audio_devices;
mod audio_page;
/* ★R2.12: 组合键纯逻辑 (validate_chord_trigger / validate_all_chords / chord_* )
 * 要能被 tests/ 下的集成测试直接调用, 这里从私有模块放开为 pub。
 * 模块内部仍按 mod.rs 的 pub use 导出, 不改变任何运行时行为。 */
pub mod gamepad_mapping;
mod keyboard_quick;
mod hid_activation_dialog;
mod guide;
mod main_window;
mod minimal;
mod turbo_page;
mod vibration_page;
mod trigger_rumble_page;
mod trigger_preset_dialog;
mod whitelist_page;
mod mouse_direction_dialog;
mod mouse_scroll_dialog;
mod settings_dialog;
mod classic_mode;
mod theme;
/// ★v24.55 检查更新界面 (右下淡入淡出浮窗 + 更新面板)
mod update_ui;
pub mod types;
mod widgets;
pub(crate) mod utils;
/// 无头渲染 + 截图: 无窗口/无 GPU 也能把整套界面逐帧渲染成 PNG。
/// 命令行入口见 `main.rs` 的 `--headless-shots`。
pub mod headless;
/// 批量导出编排 (全部页面 × 明暗主题 + 弹窗 + 分段滚动)。
pub mod headless_shots;
/// ★R2.17 简易版 (Lite) 界面壳: 只保留白名单 + 音频震动两页。
/// 独立 bin `sorahk-lite` 从这里进入; 主版 `main.rs` 不受影响。
pub mod lite;

use crate::config::AppConfig;
use crate::gui::theme::Theme;
use crate::gui::types::{GpFlow, KeyCaptureMode, Page};
use crate::i18n::CachedTranslations;
use eframe::egui;
use smallvec::SmallVec;

pub use error_dialog::show_error;

/// ★R2.19 供顶层装配入口（如 `src/lite.rs`）复用同一套字体加载。
///
/// `fonts` 模块本身对 `gui` 外部不可见（避免 GUI 细节外泄），这里只开一个
/// "装字体"的窄口子 —— 与 `SorahkGui::run` 内部调用的是同一个函数。
pub fn load_app_fonts(ctx: &egui::Context, language: crate::i18n::Language) {
    fonts::load_fonts(ctx, language);
}

/// Pre-parsed switch key configuration.
#[derive(Clone, Debug)]
enum ParsedSwitchKey {
    /// No switch key configured
    None,
    /// Single key
    Single(u32),
    /// Key combination with modifiers
    Combo {
        /// Modifier flags: bit0=ctrl, bit1=shift, bit2=alt
        modifiers: u8,
        /// Main keys (VK codes)
        keys: SmallVec<[u32; 4]>,
    },
}

/// ★v24.36 后台预热的 SVG 纹理回传消息 (带主题标记; 主题已变则丢弃)。
pub enum PrewarmTex {
    Keyboard(bool, Option<egui::TextureHandle>),
    Gamepad(bool, Option<egui::TextureHandle>),
}

/// Main GUI application structure.
///
/// Manages the application window state, dialogs, and user interactions.
pub struct SorahkGui {
    /// ★R2.14 前后端分离: 后端服务句柄 —— 配置权威/运行态/命令全走它。
    /// UI 侧不再直接持有 AppConfig / AppState / UpdateManager。
    pub(crate) backend: crate::backend::Backend,
    /// Cached translations for rendering
    translations: CachedTranslations,
    /// 当前激活的页面 (顶部选项卡, 见 types::Page)
    pub active_page: Page,
    /// 手柄 SVG 渲染后的纹理
    pub gamepad_texture: Option<egui::TextureHandle>,
    /// gamepad_texture 对应的主题 (false=亮色变体, true=深色变体)
    pub gamepad_texture_dark: bool,
    /// ★R2.22 手柄映射页当前图形布局 (按识别到的手柄 vid:pid 自动切换)
    pub gamepad_layout: gamepad_mapping::layout::PadLayout,
    /// ★v22.0: 手柄映射页交互状态机 (唯一真相; 取代旧的 selected_slot/pending/delete_arm 散落字段)
    pub gp_flow: GpFlow,
    /// ★v23.1: 本次会话是否已跑过手柄映射清理 (进页面时一次, 清掉历史坏/重复条目)
    pub gp_cleanup_done: bool,
    pub vib_preset_idx: usize,
    pub vib_preset_name: String,
    /// 全职业预设 (v21): 基础职业/转职选择索引
    pub vib_job_base: usize,
    pub vib_job_class: usize,
    /// 已应用的职业 (基础职业, 转职)
    pub vib_job_active: Option<(String, String)>,
    /// 已加载预览的职业索引 (用于检测切换, 刷新专属设置)
    pub vib_job_loaded: Option<(usize, usize)>,
    /// 全职业预设应用开关 (开=应用, 关=不应用; 存 JobVibration.toml applied)
    pub vib_job_enabled: bool,
    /// 上次保存的职业参数快照 (用于检测滑块修改后自动落盘)
    pub vib_job_snapshot: Vec<u32>,
    /// 全职业预设页: 高级调校允许开关 (默认开, 独立于全局 advanced_enabled)
    pub vib_job_adv_on: bool,
    /// ★v20: 高级调校内的「专家参数」显示开关 (会话内瞬态, 默认关) ——
    /// 关时只显示各算法的高层旋钮, 低频微调收进专家模式, 减少参数噪音
    pub vib_show_expert: bool,
    /// ★v24.61 排版: 参数说明小字显示开关 (会话内瞬态, 默认开) ——
    /// 关掉即紧凑模式: 每行只留 名称 + 数值 + 滑轨, 方便快速对比数值。
    pub vib_show_hints: bool,
    /// 导出提示 (显示最近一次导出文件名)
    pub vib_export_msg: Option<String>,
    /// 导入文件选择索引 (通用震动设定页 / 全职业预设页共用布局)
    pub vib_import_sel: usize,
    pub job_import_sel: usize,
    /// 导入提示
    pub vib_import_msg: Option<String>,
    /// Close confirmation dialog visibility
    show_close_dialog: bool,
    /// Settings dialog visibility
    show_settings_dialog: bool,
    /// About dialog visibility
    show_about_dialog: bool,
    /// 使用说明浮窗 (标题栏「?」触发; 首次运行由 guide_seen 驱动)
    pub show_guide: bool,
    /// 首次运行 DFO 询问已回答 (会话内瞬态, 不持久化)
    dfo_ask_answered: bool,
    /// 标题栏「?」触发的首次流程重跑 (旁路 guide_seen, 让玩家重选 DFO/版本;
    /// 会话内瞬态, 使用说明「开始使用」后清除)
    pub first_run_rerun: bool,
    /// 首次运行 · 第 1.2 弹「您会进行专业的手柄参数调整吗?」(仅 DFO 玩家):
    /// 选「是」→ config.dfo_smart_mode=false + 进现有客户端版本询问;
    /// 选「否」→ config.dfo_smart_mode=true + 自动套 S1/ACT1特供/混合震动30%/音频震动, 跳过版本询问
    pub show_pro_ask: bool,
    /// 首次运行 · 第 1.5 弹「客户端版本」询问窗 (仅 DFO 玩家; 选完写入
    /// config.vib_legacy_client / vib_edition_asked 并进使用说明)
    pub show_edition_ask: bool,
    /// ★v19: 向导弹窗串接延迟帧数 —— 新弹窗晚一帧渲染, 防"同帧点击穿透"
    /// (一次点击被刚弹出的新窗口按钮再吃一遍, 导致版本询问被瞬间跳过)
    pub modal_defer: u8,
    /// 白名单页: 添加输入草稿 + 错误提示 (会话内瞬态)
    new_whitelist_name: String,
    whitelist_error: Option<String>,
    /* ★v24.19b 手柄隐藏暂时下线 —— 控制器字段注释 (代码见 src/hidhide.rs)。 */
    // /// ★v24.19 手柄隐藏 (HidHide) 控制器 —— 仅 GUI 线程使用。
    // /// 运行态/错误/已定位游戏路径都在这里; 持久化部分走 config.hidhide_*。
    // pub hidhide: crate::hidhide::HidHideController,
    /// ★v20.3: 连发页「新增映射」置顶后滚动到编辑面板 (一次性标志)
    pub scroll_to_edit_row: bool,
    /// ★v20.3: 经典模式页当前子页签 (0=连发映射 1=通用型震动设定 2=全职业预设)
    pub classic_tab: usize,
    /// ★v20.4: 经典模式窗口 (与极简模式同级, 820×600 复刻老宿主; config.classic_mode 默认 true)
    pub classic_mode: bool,
    /// 经典模式窗口矩形记忆 (运行时)
    pub classic_window_rect: Option<(egui::Pos2, egui::Vec2)>,
    /// 经典模式位置锁存帧数 (与 InnerSize 竞争时校正)
    pub classic_pos_latch: u8,
    /// ★v20.3: 预设切换键的逐键按压状态 (与 config.presets 下标一一对应, 边缘检测用)
    pub preset_switch_key_states: Vec<bool>,
    /// ★v20.3: 预设切换键编辑 — 目标预设下标 / 键位标签 / 冲突错误
    pub preset_key_target: usize,
    /// ★v21.7c: 切换键构建器 —— 按顺序保存的键位标签 (可追加成组合键; 只捕获不手输, 天然禁汉字)
    pub preset_key_parts: Vec<String>,
    /// 标签对应的已存切换键原文 (用于切换 preset/外部改动时重新分解标签)
    pub preset_key_parts_signature: String,
    pub preset_key_error: Option<String>,
    /// ★v21.7d: 上一帧第三方手柄实时状态 (识别态下检测"新按下"的槽位, 自动选中/打开编辑)
    pub gamepad_live_prev: crate::state::LiveHidState,
    /// ★v24.2: 手柄页捕获合并器 —— 一次物理按压可能被原始通道与 XInput 通道各上报一次,
    /// 校准向导/校键必须折叠成一步 (否则一次按压连吞两个槽位)。
    pub gp_pad_capture: crate::gui::gamepad_mapping::PadCaptureReconciler,
    /// ★v24.2: 「手柄按键快速映射」监听态 —— 按一个已校对的手柄键就直接选中槽位并开始键盘捕获。
    pub gp_quick_listen: bool,
    /// ★v24.6: 上一帧 XInput 实时输入位图 (识别态下检测"新按下"的 XInput 命名槽位)。
    pub gp_prev_xinput: Option<(u16, u32)>,
    /// ★v21.8: 手柄页轻提示 (一条成功/引导文案, 数秒后自动消失)
    pub gamepad_toast: Option<String>,
    /// 轻提示过期时刻
    pub gamepad_toast_until: Option<std::time::Instant>,
    /// ★v22.0: 手柄页就近警告 (如"先识别手柄"), 与成功提示分开配色
    pub gamepad_warn: Option<String>,
    /// 就近警告过期时刻
    pub gamepad_warn_until: Option<std::time::Instant>,
    /// ★v21.9: 「鼠标映射」小菜单是否展开 (滚动 / 点击)
    pub gamepad_mouse_menu: bool,
    /// ★R2.14: 旧 preset_switch_bindings_sig 绑定签名推送已废除 (backend 在
    /// 构造/Commit::Reload 时重建绑定表)。
    /// ★v21.7 方案A: 原始 HID 手柄 (标准布局一键生成) —— 设备缓存/时刻/选中/提示
    pub raw_hid_pads: Vec<crate::backend::RawHidGamepad>,
    pub raw_hid_pads_fetched: Option<std::time::Instant>,
    pub raw_hid_selected: usize,
    pub raw_hid_status: Option<String>,
    /// Device manager dialog visibility
    show_device_manager: bool,
    /// Device manager dialog
    device_manager_dialog: Option<device_manager_dialog::DeviceManagerDialog>,
    /// HID device activation dialog
    hid_activation_dialog: Option<hid_activation_dialog::HidActivationDialog>,
    /// HID activation dialog creation time (for 10ms debounce)
    hid_activation_creation_time: Option<std::time::Instant>,
    /// Mouse direction selection dialog
    mouse_direction_dialog: Option<mouse_direction_dialog::MouseDirectionDialog>,
    /// Mouse scroll selection dialog
    mouse_scroll_dialog: Option<mouse_scroll_dialog::MouseScrollDialog>,
    /// Index of mapping being edited for mouse direction (None for new mapping)
    mouse_direction_mapping_idx: Option<usize>,
    /// Index of mapping being edited for mouse scroll (None for new mapping)
    mouse_scroll_mapping_idx: Option<usize>,
    /// Whether to minimize to tray on close
    minimize_on_close: bool,
    /// Current theme mode
    dark_mode: bool,
    /// Temporary config during settings edit
    temp_config: Option<AppConfig>,
    /// New mapping trigger key input
    new_mapping_trigger: String,
    /// ★v24.31 通用宏: 新增行草稿 (名字 + 序列文本)
    new_macro_name: String,
    new_macro_text: String,
    /// ★v24.31 序列录制结果提示 (消息, 显示时刻) —— 成败都要给反馈, 4 秒后消失
    seq_record_hint: Option<(String, std::time::Instant)>,
    /// ★v24.32 通用宏引用选择器展开状态 (序列编辑器里点「＋ 引用通用宏」)
    seq_macro_picker_open: bool,
    /// ★v24.33 键盘快捷连发: 键盘纹理 (双主题缓存)
    keyboard_texture: Option<egui::TextureHandle>,
    keyboard_texture_dark: bool,
    /// ★v24.36 SVG 纹理预热: 后台线程回传通道 + 已请求的主题。
    /// 键盘 SVG 有 102 个 `<text>` 字形 (需扫描全系统字体) + 2x 光栅化
    /// 750 万像素 —— 曾是"首次进连发页卡一下"的根因, 现在启动阶段就在后台做完。
    tex_prewarm_rx: Option<std::sync::mpsc::Receiver<PrewarmTex>>,
    tex_prewarm_dark: Option<bool>,
    /// ★v24.33 键盘卡片: 已选按键 (待「确认修改连发」添加)
    kbd_selected: Vec<String>,
    /// ★v24.33 键盘卡片: 待覆盖的冲突按键 (确认对话框打开中)
    kbd_conflicts: Option<Vec<String>>,
    /// ★v24.33 键盘卡片: 非冲突的待添加按键 (覆盖/跳过时一并处理)
    kbd_pending_free: Vec<String>,
    /// ★v24.33 键盘卡片: 点绿键标记移除的同名映射 (点「确认修改连发」才生效)
    kbd_removals: Vec<String>,
    /// New mapping target key input (single key for capture)
    new_mapping_target: String,
    /// New mapping target keys (multiple keys)
    new_mapping_target_keys: Vec<String>,
    /// New mapping interval input
    new_mapping_interval: String,
    /// New mapping duration input
    new_mapping_duration: String,
    /// New mapping turbo enabled state
    new_mapping_turbo: bool,
    /// New mapping double-tap enabled state (v22.2: DNF run on first press)
    new_mapping_double_tap: bool,
    /// New mapping move speed input
    new_mapping_move_speed: String,
    /// New mapping note input
    new_mapping_note: String,
    /// New process name input
    new_process_name: String,
    /// Current key capture state
    key_capture_mode: KeyCaptureMode,
    /// Flag to prevent re-entering capture mode immediately after capturing
    just_captured_input: bool,
    /// Keys currently pressed during capture (VK codes)
    capture_pressed_keys: std::collections::HashSet<u32>,
    /// Keys that were pressed when capture mode started (noise baseline)
    capture_initial_pressed: std::collections::HashSet<u32>,
    /// Pre-parsed switch key configuration
    parsed_switch_key: ParsedSwitchKey,
    /// VK key states for switch key detection (16 bits using modulo mapping)
    last_vk_state: u16,
    /// Close dialog highlight expiration time
    dialog_highlight_until: Option<std::time::Instant>,
    /// Pause state before entering settings
    was_paused_before_settings: Option<bool>,
    /// Error message for duplicate mapping
    duplicate_mapping_error: Option<String>,
    /// Error message for duplicate process
    duplicate_process_error: Option<String>,
    /// Preset save name input visibility
    show_preset_name_input: bool,
    /// Preset save name input text
    preset_name_input: String,
    /// Preset rename target name (old name to replace)
    preset_rename_target: String,
    /// Preset rename input text
    preset_rename_input: String,
    /// 极简模式: 只保留 连发/震动 两个总开关
    pub minimal_mode: bool,
    /// 顶栏预设下拉的实测高度 (跨帧记忆, 用于等高包裹使其垂直居中)
    pub preset_combo_h: Option<f32>,
    /// 完整模式窗口矩形记忆 (逻辑 pos+size, 退出极简时精确还原)
    pub normal_window_rect: Option<(egui::Pos2, egui::Vec2)>,
    /// 极简模式小窗矩形记忆 (逻辑 pos+size, 再进极简时各回各位)
    pub minimal_window_rect: Option<(egui::Pos2, egui::Vec2)>,
    /// 极简位置还原锁存帧数 (进入极简后前 12 帧持续校正位置, 抵御与 InnerSize 的竞争)
    pub minimal_pos_latch: u8,
    /// 极简全职业两级 combo 块的实测宽度 (跨帧记忆, 用于精确居中)
    pub minimal_job_block_w: f32,
    /// 极简模式震动预设来源: false=通用预设 / true=全职业预设 (互斥)
    pub minimal_vib_preset_job: bool,
    /// ★R2.14: 滑杆落盘去抖已下沉 backend 保存调度线程, GUI 脏标字段废除。
    /// (vib/audio 页改参数走 backend.update_vibration_config / update_audio_config,
    ///  自动打脏标 + 静默 1s 原子落盘, 语义与旧 GUI 一致。)
    /// ★v24.51 音频白名单编辑框缓冲 (逗号/换行分隔的进程名或完整路径)
    pub audio_whitelist_edit: String,
    audio_devices: audio_devices::DeviceList,
    /// ★v24.61 音频自定义预设「保存为」名称输入框缓冲
    pub audio_preset_name: String,
    /// ★v24.61 音频自定义预设下拉选中项 (config.audio_haptics.presets 下标)
    pub audio_user_sel: usize,
    /// ★v24.61 音频导出文件下拉选中项
    pub audio_import_sel: usize,
    /// ★v24.61 音频导出/导入结果提示 (文件名或错误)
    pub audio_export_msg: Option<String>,
    /// 连发映射页预设管理卡状态
    pub page_preset_name_input: String,
    pub page_preset_rename_input: String,
    pub page_preset_rename_show: bool,
    pub page_preset_delete_arm: bool,
    /// 进入极简前的窗口尺寸 (退出时恢复)
    normal_window_size: Option<egui::Vec2>,
    /// 进入极简前窗口是否最大化 (退出时恢复)
    normal_was_maximized: bool,
    /// 连发页内联编辑: 正在编辑的映射下标
    pub edit_mapping_idx: Option<usize>,
    /// 进入编辑时的映射快照 (取消时还原)
    pub edit_mapping_snapshot: Option<crate::config::KeyMapping>,
    /// 该映射是否为本次新增 (取消时删除)
    pub edit_mapping_is_new: bool,
    /// 上一帧窗口聚焦状态 (用于检测后台→前台跳变, 驱动白帧 workaround)
    was_focused: bool,
    /* ═══════ ★R2.16 待机/托盘态优化 ═══════ */
    /// 是否已隐藏到托盘 (Visible(false))。
    ///
    /// egui 的 `ViewportInfo` **没有 visible 字段** (只有 minimized/focused), 所以
    /// "自己已经藏起来了"这件事只能自己记账 —— 不记的话隐藏后照样 30fps 跑完整帧。
    hidden_to_tray: bool,
    /// 进入托盘隐藏的时刻 (用于"隐藏满 N 秒后收缩工作集")
    tray_hidden_at: Option<std::time::Instant>,
    /// 本轮隐藏是否已收缩过工作集 (一次隐藏只收缩一次, 避免反复换页)
    tray_ws_trimmed: bool,
    /// 当前已应用的样式主题 (None = 还没应用过)。
    /// `ctx.set_style(style.clone())` 每帧克隆整个 Style 纯属浪费, 只在主题变化时应用。
    applied_style_dark: Option<bool>,
    /// Cached dark theme style (visuals + type scale + spacing)
    cached_dark_style: egui::Style,
    /// Cached light theme style
    cached_light_style: egui::Style,
    /* ═══════ ★v24.55 检查更新 (浮窗/面板/设置区共用) ═══════ */
    /// ★R2.14: UpdateManager 所有权归 backend, 这里只留本帧快照 (tick 时同步, 绘制只读)
    pub(crate) update_state: crate::update::Snapshot,
    /// 启动自动检查只跑一次
    pub(crate) update_started: bool,
    /// 更新面板可见性 (非模态, 不阻断主界面)
    pub(crate) show_update_dialog: bool,
    /// 右下浮窗出现时刻 (None = 不显示); 16 秒后自动淡出
    pub(crate) update_toast_at: Option<std::time::Instant>,
    /// 已为哪个版本弹过浮窗 (同版本每会话只弹一次, 免得反复打扰)
    pub(crate) update_toast_ver: Option<String>,
    /// 仅收起已结束的下载提示，不清除任务；下一次下载重新显示。
    pub(crate) download_notice_hidden: bool,
    pub(crate) update_action_error: Option<String>,
    /// ★R2.21 已解压就绪的升级包 (点"重启并升级"时执行)
    pub(crate) pending_upgrade: Option<crate::update::installer::PendingUpgrade>,
}

impl SorahkGui {
    /// Creates a new GUI instance with the given backend handle.
    ///
    /// ★R2.14 前后端分离: 配置权威已归 backend (含「仅用连发→震动关」启动修正,
    /// 该修正移到 main.rs 装配处、AppState 构造前), GUI 只从 backend 读初值。
    pub fn new(backend: crate::backend::Backend) -> Self {
        let (dark_mode, language, switch_key, minimal_cfg, classic_cfg, minimal_vib_preset_job, audio_whitelist_edit) =
            backend.with_config(|c| {
                (
                    c.dark_mode,
                    c.language,
                    c.switch_key.clone(),
                    c.minimal_mode,
                    c.classic_mode,
                    c.minimal_vib_preset_job,
                    c.audio_haptics.whitelist_processes.join(", "),
                )
            });
        let translations = CachedTranslations::new(language);
        let cached_dark_style = Self::create_dark_style();
        let cached_light_style = Self::create_light_style();
        let parsed_switch_key = Self::parse_switch_key(&switch_key);
        let minimal_mode = minimal_cfg;
        /* ★v24.18: 首次运行进完整界面 (classic 默认关); 显式设置的极简模式优先 (双标记同真时极简赢) */
        let classic_mode = classic_cfg && !minimal_cfg;

        /* ★v24.19b 手柄隐藏暂时下线 (2026-09-14 用户决策: 代码整体注释, 避免影响主功能)。
         * 原启动两步 (崩溃自愈 + 恢复意图) 与落盘块全部注释; 用户配置里没有遗留快照
         * (实测驱动状态 S0、hidhide_enabled=false), 无需迁移。未来重启时还原此块。 */
        // let hidhide_recovery = crate::hidhide::HidHideController::startup_recovery(&mut config);
        // let mut hidhide = crate::hidhide::HidHideController::default();
        // let mut hidhide_consumed_snapshot = false;
        // if let Some(msg) = hidhide_recovery {
        //     crate::util::crash_log("hidhide-recovery", &msg);
        //     hidhide_consumed_snapshot = true;
        // }
        // hidhide.restore_intent(&mut config);
        // if hidhide_consumed_snapshot
        //     || config.hidhide_snapshot.is_some()
        //     || hidhide.take_learned_dirty()
        // {
        //     let _ = config.save_to_file("Config.toml");
        // }

        Self {
            backend,
            translations,
            active_page: Page::Gamepad,
            gamepad_texture: None,
            gamepad_texture_dark: false,
            gamepad_layout: gamepad_mapping::layout::PadLayout::Xbox,
            tex_prewarm_rx: None,
            tex_prewarm_dark: None,
            gp_flow: GpFlow::Idle,
            gp_cleanup_done: false,
            vib_preset_idx: 0,
            vib_preset_name: String::new(),
            vib_job_base: 0,
            vib_job_class: 0,
            vib_job_active: None,
            vib_job_loaded: None,
            vib_job_enabled: false,
            vib_job_snapshot: Vec::new(),
            vib_job_adv_on: true,
            vib_show_expert: false,
            vib_show_hints: true,
            vib_export_msg: None,
            vib_import_sel: 0,
            job_import_sel: 0,
            vib_import_msg: None,
            show_close_dialog: false,
            show_settings_dialog: false,
            show_about_dialog: false,
            show_guide: false,
            dfo_ask_answered: false,
            first_run_rerun: false,
            show_pro_ask: false,
            show_edition_ask: false,
            modal_defer: 0,
            new_whitelist_name: String::new(),
            whitelist_error: None,
            // hidhide,
            scroll_to_edit_row: false,
            classic_tab: 0,
            classic_mode,
            classic_window_rect: None,
            classic_pos_latch: 0,
            preset_switch_key_states: Vec::new(),
            preset_key_target: 0,
            preset_key_parts: Vec::new(),
            preset_key_parts_signature: String::new(),
            preset_key_error: None,
            gamepad_live_prev: crate::state::LiveHidState::default(),
            gp_pad_capture: crate::gui::gamepad_mapping::PadCaptureReconciler::default(),
            gp_quick_listen: false,
            gp_prev_xinput: None,
            gamepad_toast: None,
            gamepad_toast_until: None,
            gamepad_warn: None,
            gamepad_warn_until: None,
            gamepad_mouse_menu: false,
            raw_hid_pads: Vec::new(),
            raw_hid_pads_fetched: None,
            raw_hid_selected: 0,
            raw_hid_status: None,
            show_device_manager: false,
            device_manager_dialog: None,
            hid_activation_dialog: None,
            hid_activation_creation_time: None,
            mouse_direction_dialog: None,
            mouse_scroll_dialog: None,
            mouse_direction_mapping_idx: None,
            mouse_scroll_mapping_idx: None,
            minimize_on_close: true,
            dialog_highlight_until: None,
            dark_mode,
            temp_config: None,
            new_mapping_trigger: String::new(),
            new_macro_name: String::new(),
            new_macro_text: String::new(),
            seq_record_hint: None,
            seq_macro_picker_open: false,
            keyboard_texture: None,
            keyboard_texture_dark: false,
            kbd_selected: Vec::new(),
            kbd_conflicts: None,
            kbd_pending_free: Vec::new(),
            kbd_removals: Vec::new(),
            new_mapping_target: String::new(),
            new_mapping_target_keys: Vec::new(),
            new_mapping_interval: String::new(),
            new_mapping_duration: String::new(),
            new_mapping_turbo: true,
            new_mapping_double_tap: false,
            new_mapping_move_speed: "5".to_string(),
            new_mapping_note: String::new(),
            new_process_name: String::new(),
            key_capture_mode: KeyCaptureMode::None,
            just_captured_input: false,
            capture_pressed_keys: std::collections::HashSet::new(),
            capture_initial_pressed: std::collections::HashSet::new(),
            parsed_switch_key,
            last_vk_state: 0,
            minimal_mode,
            preset_combo_h: None,
            normal_window_rect: None,
            minimal_window_rect: None,
            minimal_pos_latch: 0,
            minimal_vib_preset_job,
            minimal_job_block_w: 0.0,
            audio_whitelist_edit,
            audio_devices: Default::default(),
            audio_preset_name: String::new(),
            audio_user_sel: 0,
            audio_import_sel: 0,
            audio_export_msg: None,
            page_preset_name_input: String::new(),
            page_preset_rename_input: String::new(),
            page_preset_rename_show: false,
            page_preset_delete_arm: false,
            normal_window_size: None,
            normal_was_maximized: false,
            edit_mapping_idx: None,
            edit_mapping_snapshot: None,
            edit_mapping_is_new: false,
            was_focused: false,
            hidden_to_tray: false,
            tray_hidden_at: None,
            tray_ws_trimmed: false,
            applied_style_dark: None,
            was_paused_before_settings: None,
            duplicate_mapping_error: None,
            duplicate_process_error: None,
            show_preset_name_input: false,
            preset_name_input: String::new(),
            preset_rename_target: String::new(),
            preset_rename_input: String::new(),
            cached_dark_style,
            cached_light_style,
            update_state: crate::update::Snapshot::default(),
            update_started: false,
            show_update_dialog: false,
            update_toast_at: None,
            update_toast_ver: None,
            download_notice_hidden: false,
            update_action_error: None,
            pending_upgrade: None,
        }
    }

    /* ═══════════ ★v24.36 SVG 纹理后台预热 (消除首次进页卡顿) ═══════════ */

    /// 启动/主题切换时, 在**后台线程**完成键盘与手柄 SVG 的光栅化。
    ///
    /// 背景: 键盘 SVG 有 102 个 `<text>` 键帽字形, resvg 必须
    /// `load_system_fonts()` (枚举并解析本机全部字体), 再按 2x 渲染
    /// 2240×840 ≈ 750 万像素 —— 原实现在"首次进入连发页"的那一帧同步做完,
    /// 于是表现为卡一下。现在把这段重活整体挪出 UI 线程, 页面首帧直接命中缓存。
    /// 主题切换同理: 后台重渲染, 期间旧纹理继续显示 (不阻塞、不空白)。
    pub(crate) fn ensure_texture_prewarm(&mut self, ctx: &egui::Context) {
        if self.tex_prewarm_dark == Some(self.dark_mode) {
            return;
        }
        self.tex_prewarm_dark = Some(self.dark_mode);
        let (tx, rx) = std::sync::mpsc::channel();
        self.tex_prewarm_rx = Some(rx);
        let ctx = ctx.clone();
        let dark = self.dark_mode;
        let spawned = std::thread::Builder::new()
            .name("svg-prewarm".into())
            .spawn(move || {
                /* 手柄先来 (体积小、依赖少), 键盘随后 (重活) —— 谁先好谁先上屏 */
                let gp = crate::gui::gamepad_mapping::load_gamepad_texture(&ctx, dark);
                if tx.send(PrewarmTex::Gamepad(dark, gp)).is_err() {
                    return; // 已切主题或进托盘，无需继续光栅化大键盘图。
                }
                ctx.request_repaint();
                let kb = crate::gui::keyboard_quick::load_keyboard_texture(&ctx, dark);
                let _ = tx.send(PrewarmTex::Keyboard(dark, kb));
                ctx.request_repaint();
            });
        if spawned.is_err() {
            /* 线程创建失败 → 退回页面内的同步渲染兜底 */
            self.tex_prewarm_rx = None;
            self.tex_prewarm_dark = None;
        }
    }

    /// 收编后台预热结果 (每帧非阻塞轮询; 主题已变则丢弃)。
    pub(crate) fn poll_texture_prewarm(&mut self) {
        let Some(rx) = &self.tex_prewarm_rx else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(PrewarmTex::Keyboard(dark, tex)) => {
                    if dark == self.dark_mode {
                        if let Some(t) = tex {
                            self.keyboard_texture = Some(t);
                            self.keyboard_texture_dark = dark;
                        }
                    }
                }
                Ok(PrewarmTex::Gamepad(dark, tex)) => {
                    // 后台只预热 Xbox，不能覆盖已切换好的其它手柄布局。
                    if dark == self.dark_mode && self.gamepad_layout == gamepad_mapping::layout::PadLayout::Xbox {
                        if let Some(t) = tex {
                            self.gamepad_texture = Some(t);
                            self.gamepad_texture_dark = dark;
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.tex_prewarm_rx = None;
                    break;
                }
            }
        }
    }

    /// Updates the cached translations for the given language.
    fn update_translations(&mut self, language: crate::i18n::Language) {
        self.translations = CachedTranslations::new(language);
    }

    /// Parse switch key configuration during initialization.
    ///
    /// ★R2.17: 危险键在这里也一并挡掉。除了 LL 钩子那条路径 (`state::handle_key_event`),
    /// GUI 还有一条 `GetAsyncKeyState` 轮询路径 (`handle_keyboard_input`) —— 它不吞键,
    /// 但按下仍会 toggle 暂停。两条路径必须用同一份"危险键"口径, 否则会出现
    /// "钩子已经不吞 Delete 了, 但按 Delete 还在偷偷暂停"的灵异现象。
    fn parse_switch_key(switch_key: &str) -> ParsedSwitchKey {
        use crate::gui::utils::string_to_vk;

        if switch_key.is_empty() {
            return ParsedSwitchKey::None;
        }

        if !switch_key.contains('+') {
            if crate::state::AppState::switch_key_is_dangerous_name(switch_key) {
                return ParsedSwitchKey::None;
            }
            if let Some(vk) = string_to_vk(switch_key) {
                return ParsedSwitchKey::Single(vk);
            }
            return ParsedSwitchKey::None;
        }

        // Combo key - parse modifiers and keys
        let parts: Vec<&str> = switch_key.split('+').collect();
        let mut modifiers = 0u8;
        let mut keys = SmallVec::new();

        for part in parts {
            let p = part.trim().to_uppercase();
            match p.as_str() {
                "LCTRL" | "RCTRL" | "CTRL" => modifiers |= 0b001,
                "LSHIFT" | "RSHIFT" | "SHIFT" => modifiers |= 0b010,
                "LALT" | "RALT" | "ALT" => modifiers |= 0b100,
                _ => {
                    if let Some(vk) = string_to_vk(part.trim()) {
                        keys.push(vk);
                    }
                }
            }
        }

        ParsedSwitchKey::Combo { modifiers, keys }
    }

    /// Creates dark theme style.
    ///
    /// 视觉/字号/间距统一由 [`theme`] 模块定义, 此处仅做缓存。
    fn create_dark_style() -> egui::Style {
        theme::build_style(true)
    }

    /// Creates light theme style.
    fn create_light_style() -> egui::Style {
        theme::build_style(false)
    }

    /// 当前主题 (渲染函数内的取色入口)。
    pub(crate) fn theme(&self) -> Theme {
        Theme::new(self.dark_mode)
    }

    /// Launches the GUI application.
    ///
    /// ★R2.14 前后端分离: 入参改为后端句柄 (配置权威在 backend)。
    ///
    /// # Errors
    ///
    /// Returns an error if the GUI framework fails to initialize or run.
    pub fn run(backend: crate::backend::Backend) -> anyhow::Result<()> {
        let icon = crate::gui::utils::create_icon();

        let (always_on_top, language) = backend.with_config(|c| (c.always_on_top, c.language));

        let mut viewport = egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([980.0, 680.0])
            .with_resizable(true)
            .with_title("DfoVibration-V3 连发与映射工具")
            .with_icon(icon)
            .with_taskbar(true)
            .with_visible(true)
            .with_decorations(false); // 自绘标题栏 (无系统边框)

        if always_on_top {
            viewport = viewport.with_always_on_top();
        }

        let options = eframe::NativeOptions {
            viewport,
            ..Default::default()
        };

        eframe::run_native(
            "Sorahk",
            options,
            Box::new(move |cc| {
                fonts::load_fonts(&cc.egui_ctx, language);

                // 后台保活线程: 窗口长时间被其他窗口遮挡时, eframe 的重绘循环
                // 可能在取消遮挡后停滞 (表现为激活后白屏, 需点击一次才恢复,
                // 且 update() 内部的任何修复都无效——它根本没被调用)。
                // 线程安全的 request_repaint 每 500ms 唤醒一次渲染循环,
                // 代价为零 (循环本就以 10fps 常驻重绘)。
                let keepalive_ctx = cc.egui_ctx.clone();
                std::thread::Builder::new()
                    .name("ui-keepalive".into())
                    .spawn(move || loop {
                        // ★修复: 退出信号一旦置位就结束保活循环, 不再无限唤醒渲染。
                        if crate::util::UI_KEEPALIVE_STOP.load(std::sync::atomic::Ordering::Relaxed) {
                            break;
                        }
                        keepalive_ctx.request_repaint();
                        std::thread::sleep(std::time::Duration::from_millis(500));
                    })
                    .expect("spawn ui-keepalive thread");

                Ok(Box::new(SorahkGui::new(backend)))
            }),
        )
        .map_err(|e| anyhow::anyhow!("Failed to run GUI: {}", e))
    }
}

/// 无头渲染用的访问器 —— 只暴露 `headless` 模块需要的私有状态。
///
/// 独立成块是为了让"哪些私有字段被无头路径读到"一目了然; 新增方法时请同步
/// 考虑是否真的需要, 避免把无头支持扩散成第二个 GUI 入口。
impl SorahkGui {
    /// 当前主题 (明/暗)。
    pub fn dark_mode(&self) -> bool {
        self.dark_mode
    }

    /// 同步塞入 SVG 纹理 (无头路径用; 正式路径走后台线程 + `poll_texture_prewarm`)。
    pub fn set_prewarmed_textures(
        &mut self,
        gamepad: Option<egui::TextureHandle>,
        keyboard: Option<egui::TextureHandle>,
        dark: bool,
    ) {
        if let Some(t) = gamepad {
            self.gamepad_texture = Some(t);
            self.gamepad_texture_dark = dark;
        }
        if let Some(t) = keyboard {
            self.keyboard_texture = Some(t);
            self.keyboard_texture_dark = dark;
        }
        // 标记预热已完成, 防止 `ensure_texture_prewarm` 又在无头环境里起线程
        self.tex_prewarm_dark = Some(dark);
        self.tex_prewarm_rx = None;
    }

    /// 设置当前页面 (无头导出时逐页切换)。
    pub fn set_page(&mut self, page: Page) {
        self.active_page = page;
    }

    /// 打开/关闭指定弹窗, 供截图覆盖"每个弹窗"。
    pub fn set_dialog(&mut self, dialog: DialogForShot, open: bool) {
        match dialog {
            // 仅设显示位没有编辑快照，弹窗会在第一帧自关，截图实际只有背景。
            DialogForShot::Settings if open => self.open_settings_dialog(),
            DialogForShot::Settings => {
                if self.show_settings_dialog { self.cancel_settings_dialog(); }
            }
            DialogForShot::About => self.show_about_dialog = open,
            DialogForShot::DeviceManager => {
                self.show_device_manager = open;
                if open {
                    self.device_manager_dialog = None; // 让下一帧按配置重建
                }
            }
            DialogForShot::Close => self.show_close_dialog = open,
        }
    }

    /// 跳过首次运行向导 (截图不应被向导遮挡; 正式流程不受影响)。
    pub fn skip_first_run_for_shot(&mut self) {
        let _ = self.backend.update_config(crate::ui_api::Commit::Memory, |c| {
            c.guide_seen = true;
        });
        self.dfo_ask_answered = true;
        self.show_guide = false;
        self.show_pro_ask = false;
        self.show_edition_ask = false;
        self.first_run_rerun = false;
        self.modal_defer = 0;
    }
}

/// 可截图的弹窗集合。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogForShot {
    Settings,
    About,
    DeviceManager,
    Close,
}
