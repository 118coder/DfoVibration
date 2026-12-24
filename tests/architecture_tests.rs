//! 架构守卫 + 持久化契约快照 (★R1.1, 2026-09-27 — 长期保障层)。
//!
//! 这组测试不测"功能对不对", 测的是**结构契约有没有被无意识地破坏**:
//! 1. `no_gui_dep_outside_gui`: 除 src/gui/** 之外, 任何文件禁止 `crate::gui`
//!    —— GUI 是表现层, 驱动/引擎/装配层反向依赖 GUI 是缠结的开始
//!    (历史病历: XInputDeviceInfo/HidDeviceInfo 曾住在 gui 里被 rawinput/xinput 引用)。
//! 2. `gui_dependency_allowlist`: gui 只允许消费清单内的 crate 模块
//!    —— 钩子线程/托盘/信号/急退等"接线与系统层"禁止从 GUI 直接伸手。
//! 3. `config_stays_leaf`: config.rs 只允许依赖 i18n + util —— 配置是叶子,
//!    不许长成依赖枢纽。
//! 4. `toml_contract_*`: serde 序列化键集合快照 —— **TOML 字段名 = 老配置文件的
//!    兼容契约** (无迁移机制)。新增字段 = 有意扩展 (更新 EXPECTED 清单即可);
//!    改名/删除字段 = 破坏用户已有 TOML = 必须先过 ADR。
//!
//! 新增合法依赖时的操作: 更新对应 ALLOWED 清单 + 在提交信息里写明理由
//! (这是"有意识的决定", 不是随手 import)。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// 生产门控不能绕过八组合测试的入口，音频采集也不得重新引用连发暂停。
#[test]
fn haptics_do_not_depend_on_turbo_pause_and_keep_shutdown_zero() {
    let vibration = fs::read_to_string(src_dir().join("vibration/mod.rs")).unwrap();
    let production = vibration.split("/* ---------------- 测试 ---------------- */").next().unwrap();
    assert!(!production.contains("is_paused"), "游戏/音频输出不得依赖连发暂停");
    assert!(production.contains("let (enabled, audio_on) = haptic_output_gates(&state);"));
    let shutdown = production.split("if state.should_exit.load(Ordering::Relaxed) {")
        .nth(1).unwrap().split("break;").next().unwrap();
    assert!(shutdown.contains("state.audio_hap.output_arbiter.stop();"));
    let core = fs::read_to_string(src_dir().join("vibration/core.rs")).unwrap();
    assert!(core.contains("state.stop_and_flush(now, &*self.sink)"));
    assert!(shutdown.contains("set_idle(crate::state::AUDIO_STATUS_OFF)"));
    assert!(shutdown.contains("vibration_out_l.store(0"));
    assert!(shutdown.contains("vibration_out_r.store(0"));
    let audio = fs::read_to_string(src_dir().join("audio_haptics/mod.rs")).unwrap();
    let engine = audio.split("fn engine_loop(state: Arc<AppState>) {").nth(1).unwrap();
    assert!(!engine.contains("is_paused"), "音频采集和自检不得依赖连发暂停");
    assert!(!engine.contains("AUDIO_STATUS_PAUSED"));
    assert!(engine.contains("state.audio_hap.set_idle(AUDIO_STATUS_OFF);"));
}

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// 递归收集 src 下全部 .rs 文件
fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("读目录失败 {:?}: {}", dir, e));
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_rs(&p, out);
        } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
            out.push(p);
        }
    }
}

/// 去掉行内 `//` 之后的部分 (注释里出现 crate::xxx 不算依赖)
fn strip_comment(line: &str) -> &str {
    match line.find("//") {
        Some(i) => &line[..i],
        None => line,
    }
}

/// 提取一段源码里引用的全部 crate 模块名
fn crate_modules(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let code = strip_comment(line);
        let mut rest = code;
        while let Some(i) = rest.find("crate::") {
            let after = &rest[i + 7..];
            let name: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if !name.is_empty() {
                out.insert(name);
            }
            rest = after;
        }
    }
    out
}

/// ── 1: GUI 外禁止 crate::gui ─────────────────────────────────────────────
#[test]
fn no_gui_dep_outside_gui() {
    let mut files = Vec::new();
    collect_rs(&src_dir(), &mut files);
    let mut offenders = Vec::new();
    for f in &files {
        let path = f.to_string_lossy().replace('\\', "/");
        /* 豁免: GUI 自身 + **装配根**。
         * 本项目有两个二进制 (`sorahk` / `sorahk-lite`)，各自的装配根都必须能同时
         * 触碰"表现层"与"系统层"(起引擎/挂钩子/开窗) —— 这正是 `main.rs` 一直享有的
         * 豁免。`src/lite.rs` 是第二个装配根, 同理豁免; 规则本意(库模块不得反向依赖
         * 表现层)对它不适用, 因为它本身就不被任何库模块依赖。 */
        if path.contains("/src/gui/")
            || path.ends_with("/src/main.rs")
            || path.ends_with("/src/lite.rs")
        {
            continue; // GUI 自身与装配根豁免
        }
        let text = fs::read_to_string(f).unwrap();
        for (i, line) in text.lines().enumerate() {
            if strip_comment(line).contains("crate::gui") {
                offenders.push(format!("{}:{}: {}", path, i + 1, line.trim()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "发现 GUI 外的 crate::gui 反向依赖 (表现层只能被消费, 不能被依赖):\n{}",
        offenders.join("\n")
    );
}

/// ── 2: gui 的模块依赖允许清单 ────────────────────────────────────────────
/// 允许 = 当前真实图 (2026-09-27 R1.1 审计)。不在清单内 = 禁止,
/// 特别是: keyboard/mouse (钩子线程), tray/signal/safety (系统接线),
/// input_ownership (设备仲裁内部), hidhide (冻结资产)。
/// ★R2.14 前后端分离收紧: **输入层/引擎/系统层全部对 GUI 断供** ——
/// rawinput / xinput / vibration / auto_inject / input_manager 已移出清单,
/// GUI 的设备枚举/马达测试/日志/时间基准/HID 激活/注入查询一律走 backend 门面;
/// 数据读写唯一入口 = backend (配置权威 RwLock + 三档提交 + 快照/事件/命令)。
/// 清单内剩余模块只允许**契约词汇类型与纯函数** (AppConfig/InputDevice 等类型、
/// 键名/序列解析、预设表、状态名), 不含任何可变状态入口。
#[test]
fn gui_dependency_allowlist() {
    const ALLOWED: &[&str] = &[
        "gui",          // gui 内部互引
        "ui_api",       // ★R2.14 契约层 (UiSnapshot/UiEvent/UiCommand/Commit)
        "backend",      // ★R2.14 后端服务门面 (配置权威/快照/事件/命令/领域 API)
        "config",       // 契约词汇类型 (AppConfig/KeyMapping/... 仅类型, 数据读写走 backend)
        "state",        // 契约词汇类型 (InputDevice/LiveHidState/... 同上)
        "i18n", "util", "job_presets", "sequence",
        "hid_layout",   // 键名映射纯函数
        "audio_haptics",// 音频状态名/模式常量/预设表 (纯展示词汇)
        "haptics_xbox", // 独立测试程序的配置与Controller门面；GUI不直接调用XInput/WASAPI
        "pad_identity", // ★R2.24: VID/PID→手柄身份的纯数据层 (无 hidapi/系统依赖); GUI 图形切换只用它
        "update",       // 更新快照类型/版本常量 (操作走 backend)
    ];
    let mut files = Vec::new();
    collect_rs(&src_dir().join("gui"), &mut files);
    let mut offenders = Vec::new();
    for f in &files {
        let text = fs::read_to_string(f).unwrap();
        for m in crate_modules(&text) {
            if !ALLOWED.contains(&m.as_str()) {
                offenders.push(format!("{}: crate::{}", f.display(), m));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "gui 引用了允许清单之外的模块 (接线/系统层不得被 GUI 直接触碰; 确需新增请更新本清单并在提交里写明理由):\n{}",
        offenders.join("\n")
    );
}

/// ── 3: config 是叶子 (只许依赖 i18n + util) ──────────────────────────────
#[test]
fn config_stays_leaf() {
    /* ★R2.23: 允许 "pack" —— DfoVibration.pack 单文件存储层:
     * config 通过它读写压缩单文件 (含旧 toml 迁移), pack 只管存储格式, 不碰 GUI。 */
    const ALLOWED: &[&str] = &["i18n", "util", "pack"];
    let text = fs::read_to_string(src_dir().join("config.rs")).unwrap();
    let deps = crate_modules(&text);
    let unexpected: Vec<_> = deps.iter().filter(|m| !ALLOWED.contains(&m.as_str())).collect();
    assert!(
        unexpected.is_empty(),
        "config.rs 长出了新依赖 {:?} —— 配置模块必须保持叶子 (只许 i18n/util); 确需新增请先过 ADR",
        unexpected
    );
}

/// ── 4: TOML 持久化契约快照 ───────────────────────────────────────────────
/// 键集合按字典序固化。差异 = 有人动了字段名/增删字段:
///   * 新增字段 → 把新键加入 EXPECTED (有意的契约扩展, 提交写明理由);
///   * 改名/删除 → 破坏用户已有 TOML 兼容 (无迁移机制) → 必须先过 ADR。
fn toml_keys<T: serde::Serialize>(value: &T) -> Vec<String> {
    let v = toml::Value::try_from(value).expect("序列化为 toml::Value 失败 (存在非字符串键?)");
    let mut keys: Vec<String> = v.as_table().expect("顶层必须是 table").keys().cloned().collect();
    keys.sort();
    keys
}

/// 快照基线 = R1.1 (2026-09-27)。变更流程见本文件头注释。
const EXPECTED_VIBRATION_KEYS: &[&str] = &[
    "abs_freq_enabled", "abs_freq_max", "abs_freq_window_ms", "adapt_enabled",
    "advanced", "advanced_enabled", "algo_windows_enabled", "attack_gain",
    "damage_gain", "decay_enabled", "decay_ms", "density_enabled", "enabled",
    "font_attack", "font_effect", "font_hit", "font_hp", "font_interval",
    "font_special", "font_state", "font_strength", "hit_boost",
    "hitcap_enabled", "hitcap_max", "hitcap_win_ms", "hitmerge_ms",
    "independent_test", "item_lr", "kill_pulse", "legacy_output_mode",
    "master_gain", "max_strength", "merge_cap", "merge_enabled", "merge_hold",
    "merge_keep", "monster_abnormal_gain", "motor_l_gain", "motor_r_gain",
    "move_charge_enabled", "move_gain", "move_independent", "out_smooth",
    "out_threshold", "pulse_enabled", "random_gain", "rank_decay_delay_ms",
    "rank_decay_enabled", "rank_decay_max_mul", "rank_decay_min_mul",
    "rank_decay_speed", "rank_duration", "rank_level_gain", "rank_lr",
    "rank_type_gain", "remap_enabled", "remap_min", "rhythm", "shake_gain",
    "split_enabled", "split_thr", "start_pulse", "storm_enabled",
    "storm_keep_pct", "storm_mute_abnormal", "storm_mute_rank",
    "storm_pause_ms", "storm_thr", "storm_unified_enabled", "storm_unified_ms",
    "storm_win_ms", "sustain_enabled", "sustain_reduce", "sustain_secs",
    "tail_land_enabled", "tail_land_pct", "throttle_dense_ratio",
    "throttle_max_hits", "throttle_window_ms",
];

const EXPECTED_APP_KEYS: &[&str] = &[
    "always_on_top", "audio_haptics", "chord_exclusive_keys", "classic_mode", "combo_key_gap_ms",
    "current_preset", "dark_mode", "device_api_preferences", "dfo_player", "dfo_smart_mode",
    "event_duration", "force_feedback_trigger", "guide_seen", "hid_baselines", "hid_slot_usages",
    "input_timeout", "interval", "language", "mappings", "minimal_mode",
    "minimal_vib_preset_job", "native_haptics", "presets", "process_whitelist",
    "rawinput_capture_mode", "show_notifications", "show_tray_icon",
    "trigger_rumble", "trigger_rumble_presets",
    "switch_key", "universal_macros", "update", "vib_edition_asked", "vib_legacy_client",
    "whitelist_enabled", "whitelist_simple_mode", "worker_count",
    "xinput_capture_mode",
];

fn check_contract(name: &str, actual: &[String], expected: &[&str]) {
    let expected: BTreeSet<&str> = expected.iter().copied().collect();
    let actual_set: BTreeSet<&str> = actual.iter().map(|s| s.as_str()).collect();
    let missing: Vec<_> = expected.difference(&actual_set).collect();
    let extra: Vec<_> = actual_set.difference(&expected).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "{} 契约快照不一致!\n  丢失键 (有人删了/改名字段): {:?}\n  新增键 (有意扩展请加入对应 EXPECTED 常量): {:?}",
        name, missing, extra
    );
}

#[test]
fn toml_contract_vibration_config() {
    let actual = toml_keys(&sorahk::config::VibrationConfig::default());
    check_contract("VibrationConfig (Vibration.toml / Vibration-ACT.toml)", &actual, EXPECTED_VIBRATION_KEYS);
}

#[test]
fn toml_contract_app_config() {
    let actual = toml_keys(&sorahk::config::AppConfig::default());
    check_contract("AppConfig (Config.toml)", &actual, EXPECTED_APP_KEYS);
}

/// ── 5: Lite 托盘必须和完整版托盘分离 ────────────────────────────────────
/// R2.19 病历: 简版复用了完整版 `TrayIcon`，而后者依赖键盘钩子注册的全局
/// `AppState`。简版不装键盘钩子 ⇒ 托盘线程启动即失败 ⇒ 窗口隐藏后无法恢复。
/// 这条守卫把"简版托盘直接持有 state、不读全局态、不带连发暂停项"钉死，
/// 防止后续有人图省事又接回完整版托盘。
#[test]
fn lite_tray_is_independent_from_full_tray() {
    let lite = fs::read_to_string(src_dir().join("lite.rs")).unwrap();
    let tray = fs::read_to_string(src_dir().join("lite_tray.rs")).unwrap();

    assert!(
        lite.contains("lite_tray::LiteTray::new"),
        "Lite 装配必须使用自己的 LiteTray"
    );
    assert!(
        !lite.contains("crate::tray::TrayIcon"),
        "Lite 不得再复用完整版 TrayIcon (它依赖键盘钩子的全局态)"
    );
    assert!(
        !tray.contains("get_global_state"),
        "LiteTray 不得读取全局 AppState，必须由装配层直接传入 Arc<AppState>"
    );
    assert!(
        tray.contains("Arc<AppState>"),
        "LiteTray 必须直接持有 Arc<AppState>"
    );
    assert!(
        !tray.contains("tray_pause"),
        "简版不装输入钩子，托盘菜单不得出现连发暂停项"
    );
    assert!(
        tray.contains("LITE_WINDOW_TITLE") && lite.contains("crate::lite_tray::LITE_WINDOW_TITLE"),
        "Lite 托盘恢复窗口与 ViewportBuilder 必须共用同一个窗口标题常量"
    );
}

/// ── 6: Lite 与完整版共用同一套音频震动算法 ──────────────────────────────
/// 音频震动是两条线程接力：`audio_haptics::spawn` 采集/ DSP 写原子量，
/// `vibration::run` 每 15ms 写 XInput。两个装配根必须都起、顺序一致；
/// `gui/lite` 只能调用主版卡片，不准另写一份 DSP/映射，避免"界面像、手感不像"。
#[test]
fn lite_shares_full_audio_haptics_engine() {
    let full = fs::read_to_string(src_dir().join("main.rs")).unwrap();
    let lite = fs::read_to_string(src_dir().join("lite.rs")).unwrap();
    for needle in ["vibration::run(", "audio_haptics::spawn("] {
        assert!(
            full.contains(needle) && lite.contains(needle),
            "两个装配根都必须启动 {needle}"
        );
    }
    // 只看 run() 之后的真正装配代码，文件头的 //! 文档与 /* */ 注释里也提到了线程名
    let full_code = full.split("fn run(").nth(1).unwrap_or(&full);
    let lite_code = lite.split("fn run(").nth(1).unwrap_or(&lite);
    let full_vib = full_code.find("vibration::run(").unwrap();
    let full_audio = full_code.find("audio_haptics::spawn(").unwrap();
    let lite_vib = lite_code.find("vibration::run(").unwrap();
    let lite_audio = lite_code.find("audio_haptics::spawn(").unwrap();
    assert!(
        (full_vib < full_audio) == (lite_vib < lite_audio),
        "两个装配根的震动/音频线程启动顺序必须一致"
    );

    let mut lite_gui = Vec::new();
    collect_rs(&src_dir().join("gui/lite"), &mut lite_gui);
    for f in lite_gui {
        let text = fs::read_to_string(&f).unwrap();
        for forbidden in ["dsp::", "EngineParams", "SmartEnhancer", "fn engine_loop"] {
            assert!(
                !text.contains(forbidden),
                "{} 不得自带音频算法 ({forbidden})，必须复用主版引擎",
                f.display()
            );
        }
    }

    let lite_audio_page = fs::read_to_string(src_dir().join("gui/lite/audio.rs")).unwrap();
    for card in [
        "audio_hero(",
        "audio_smart_card(",
        "audio_presets_card(",
        "audio_monitor_card(",
        "audio_mode_params_card(",
        "audio_tuning_card(",
    ] {
        assert!(
            lite_audio_page.contains(card),
            "Lite 音频页必须复用主版卡片 {card}"
        );
    }

    let page = fs::read_to_string(src_dir().join("gui/audio_page.rs")).unwrap();
    assert!(
        page.contains("presets_for_mode("),
        "预设宫格必须按当前模式分表：A 经典六档 / B·C 三档"
    );
}

/// ── 7: 首次启动必须是干净的「无」状态 ──────────────────────────────────
/// 病历: 旧版 `AppConfig::default()` 自带 Q→Q 连发映射 + 一个空的「默认」预设，
/// 新用户第一次启动就在按 Q 时自动连发。这里同时钉住运行时默认值、源码出厂块
/// 与仓库里的示例 Config.toml，防止哪天又顺手把出厂映射写回去。
#[test]
fn first_run_has_no_turbo_mapping_or_preset() {
    let cfg = sorahk::config::AppConfig::default();
    assert!(
        cfg.mappings.is_empty(),
        "首次启动不得自带任何连发映射（历史故障：Q→Q）"
    );
    assert!(
        cfg.presets.is_empty() && cfg.current_preset.is_empty(),
        "首次启动不得预置/选中连发预设"
    );
    assert!(
        !cfg.mappings.iter().any(|m| m.turbo_enabled),
        "首次启动不得存在已开启的连发"
    );

    let config_rs = fs::read_to_string(src_dir().join("config.rs")).unwrap();
    let default_impl = config_rs
        .split("impl Default for AppConfig")
        .nth(1)
        .unwrap()
        .split("\n}")
        .next()
        .unwrap();
    assert!(default_impl.contains("mappings: Vec::new()"));
    assert!(default_impl.contains("presets: Vec::new()"));
    assert!(
        !default_impl.contains("trigger_key: \"Q\""),
        "出厂默认块不得再写死 Q→Q 映射"
    );

    let sample = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Config.toml")).unwrap();
    assert!(!sample.contains("[[mappings]]") && !sample.contains("[[presets]]"));
}
