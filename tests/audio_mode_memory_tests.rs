//! 音频模式记忆：精确恢复、旧配置迁移及公共设置不回滚。
use sorahk::config::{AppConfig, AudioHapticsConfig, AudioModeSnapshot, AudioPresetConfig};

fn initialize(a: &mut AudioHapticsConfig, mode: u8) {
    let mut p = AudioPresetConfig::default();
    p.name = format!("first-{mode}");
    p.master_gain_pct = 70 + u32::from(mode);
    p.apply_to(a);
}

fn distinctive(a: &mut AudioHapticsConfig, mode: u8) {
    let n = u32::from(mode);
    a.preset = format!("我的原名-{mode}");
    a.master_gain_pct = 81 + n;
    a.low_gain_pct = 91 + n;
    a.high_gain_pct = 101 + n;
    a.punch_pct = 111 + n;
    a.mask_threshold = 311 + n;
    a.adaptive_threshold = mode % 2 == 0;
    a.auto_profile = mode % 2 != 0;
    a.music_mask_pct = 61 + n;
    a.quiet_mask = mode % 2 == 0;
    a.rhythm_pct = 21 + n;
    a.texture_pct = 31 + n;
    a.attack_pct = 41 + n;
    a.release_pct = 11 + n;
    a.dead_zone_pct = 7 + n;
    a.map_max = 4321 + n;
    a.dual_motor = mode % 2 != 0;
    a.vocal_only = mode % 2 == 0;
    a.bass_high_hz = 511 + n;
    a.vocal_low_hz = 611 + n;
    a.vocal_high_hz = 3211 + n;
    a.smart_strength_pct = 51 + n;
    a.smart_duration_pct = 61 + n;
    a.c_upgrade_pct = 71 + n;
    a.c_sustain_suppress_pct = 81 + n;
    a.c_bgm_filter = mode % 2 == 0;
    a.d_profile_id = if mode == 3 { Some("crisp".into()) } else { None };
    a.d_profile_revision = u8::from(mode == 3);
}

#[test]
fn cycles_restore_every_parameter_without_reapplying_builtins() {
    let mut a = AudioHapticsConfig::default();
    let mut expected = Vec::new();
    for mode in 0..=4 {
        a.switch_mode(mode, initialize);
        distinctive(&mut a, mode);
        expected.push(AudioModeSnapshot::capture(&a));
    }
    for mode in [0, 1, 2, 3, 4, 2, 0, 4, 3, 1] {
        assert!(a.switch_mode(mode, |_, _| panic!("已访问模式不应重新初始化")));
        assert_eq!(AudioModeSnapshot::capture(&a), expected[mode as usize]);
        assert_eq!(a.resolved_mode(), mode);
        assert_eq!(a.smart_enabled, mode != 0);
    }
}

#[test]
fn same_mode_and_invalid_mode_are_exact_noops() {
    let mut a = AudioHapticsConfig::default();
    let before = a.clone();
    assert!(!a.switch_mode(0, |_, _| panic!("same mode")));
    assert!(!a.switch_mode(5, |_, _| panic!("invalid mode")));
    assert!(!a.switch_mode(255, |_, _| panic!("invalid mode")));
    assert_eq!(a, before);
}

#[test]
fn switch_preserves_global_settings_and_preset_library() {
    let mut a = AudioHapticsConfig::default();
    a.capture_active_mode();
    a.switch_mode(1, initialize);
    a.enabled = true;
    a.whitelist_filter = true;
    a.whitelist_enabled = false;
    a.whitelist_source = "custom".into();
    a.whitelist_mode = "foreground".into();
    a.whitelist_include_tree = false;
    a.whitelist_processes = vec!["my-game.exe".into()];
    a.presets.push(AudioPresetConfig::from_audio(&a, "我的库"));
    let public = a.clone();
    a.switch_mode(4, initialize);
    a.switch_mode(0, initialize);
    assert_eq!(a.enabled, public.enabled);
    assert_eq!(a.whitelist_filter, public.whitelist_filter);
    assert_eq!(a.whitelist_enabled, public.whitelist_enabled);
    assert_eq!(a.whitelist_source, public.whitelist_source);
    assert_eq!(a.whitelist_mode, public.whitelist_mode);
    assert_eq!(a.whitelist_include_tree, public.whitelist_include_tree);
    assert_eq!(a.whitelist_processes, public.whitelist_processes);
    assert_eq!(a.presets, public.presets);
}

#[test]
fn legacy_config_migration_preserves_values_and_names() {
    for (mode, smart) in [("a", false), ("b", true), ("c", true), ("d", true)] {
        let text = format!("audio_algorithm_mode = '{mode}'\nsmart_enabled = {smart}\npreset = 'D 多频厚重'\nmaster_gain_pct = 93\npunch_pct = 135\nmusic_mask_pct = 65\nattack_pct = 62\nrelease_pct = 8\ndual_motor = true\n");
        let mut a: AudioHapticsConfig = toml::from_str(&text).unwrap();
        let before = a.clone();
        a.capture_active_mode();
        let mut comparable = a.clone();
        comparable.mode_snapshots = Default::default();
        comparable.d_profile_id = None;
        assert_eq!(comparable, before, "迁移不得按名字改参数");
        if mode == "d" {
            assert_eq!(a.d_profile_id.as_deref(), Some("impact"));
            assert_eq!(a.d_profile_revision, 0);
        }
    }
    let a: AudioHapticsConfig = toml::from_str("smart_enabled = true\nmaster_gain_pct = 89").unwrap();
    assert_eq!(a.resolved_mode(), 1);
    assert!(a.audio_algorithm_mode.is_none());
}

#[test]
fn d_profile_migrates_once_then_survives_fingerprint_edits() {
    let mut a: AudioHapticsConfig = toml::from_str("audio_algorithm_mode = 'd'\npunch_pct = 135\nmusic_mask_pct = 65\nattack_pct = 62\nrelease_pct = 8\ndual_motor = true").unwrap();
    a.capture_active_mode();
    a.punch_pct = 30;
    a.attack_pct = 6;
    a.capture_active_mode();
    assert_eq!(a.d_profile_id.as_deref(), Some("impact"));
    assert_eq!(a.d_profile_revision, 0);
    a.switch_mode(2, initialize);
    a.switch_mode(3, initialize);
    assert_eq!(a.punch_pct, 30);
    assert_eq!(a.d_profile_id.as_deref(), Some("impact"));
}

#[test]
fn custom_preset_roundtrip_retains_enhancements_d_identity_and_name() {
    let mut a = AudioHapticsConfig::default();
    a.switch_mode(3, initialize);
    distinctive(&mut a, 3);
    // 故意与旧内置别名相同；不能因此被重命名或套内置参数。
    a.preset = "D 多频厚重".into();
    let expected = AudioModeSnapshot::capture(&a);
    let p = AudioPresetConfig::from_audio(&a, &a.preset);
    let p: AudioPresetConfig = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
    distinctive(&mut a, 1);
    p.apply_to(&mut a);
    assert_eq!(AudioModeSnapshot::capture(&a), expected);
    assert!(p.user_modified);
    let legacy: AudioPresetConfig = toml::from_str("name = '旧自定义'\npunch_pct = 95\nmusic_mask_pct = 50\nattack_pct = 25\nrelease_pct = 30\ndual_motor = false").unwrap();
    legacy.apply_to(&mut a);
    assert_eq!(a.preset, "旧自定义");
    assert_eq!(a.d_profile_id.as_deref(), Some("full"));
    assert_eq!(a.d_profile_revision, 0);
    assert_eq!(a.smart_strength_pct, expected.smart_strength_pct);
}

#[test]
fn legacy_presets_keep_current_enhancements_while_new_presets_restore_them() {
    let legacy: AudioPresetConfig = toml::from_str("name = '旧预设'\nmaster_gain_pct = 97").unwrap();
    assert_eq!(legacy.schema_version, 0);
    // 旧条目经过一次重新序列化仍必须保留旧格式语义。
    let legacy: AudioPresetConfig = toml::from_str(&toml::to_string(&legacy).unwrap()).unwrap();
    for mode in [1, 2, 3] {
        let mut a = AudioHapticsConfig::default();
        a.switch_mode(mode, initialize);
        a.smart_strength_pct = 25;
        a.smart_duration_pct = 26;
        a.c_upgrade_pct = 27;
        a.c_sustain_suppress_pct = 28;
        a.c_bgm_filter = false;
        legacy.apply_to(&mut a);
        assert_eq!(a.master_gain_pct, 97);
        assert_eq!((a.smart_strength_pct, a.smart_duration_pct, a.c_upgrade_pct,
            a.c_sustain_suppress_pct, a.c_bgm_filter), (25, 26, 27, 28, false));
        let snapshot = AudioModeSnapshot::capture(&a);
        let new = AudioPresetConfig::from_audio(&a, &a.preset);
        assert_eq!(new.schema_version, 1);
        let new: AudioPresetConfig = toml::from_str(&toml::to_string(&new).unwrap()).unwrap();
        a.smart_strength_pct = 80;
        a.smart_duration_pct = 81;
        a.c_upgrade_pct = 82;
        a.c_sustain_suppress_pct = 83;
        a.c_bgm_filter = true;
        new.apply_to(&mut a);
        assert_eq!(AudioModeSnapshot::capture(&a), snapshot);
        a.smart_strength_pct = 99;
        snapshot.restore(&mut a);
        assert_eq!(AudioModeSnapshot::capture(&a), snapshot);
    }
}

#[test]
fn save_restart_keeps_all_slots_and_latest_active_projection() {
    let root = std::env::temp_dir().join(format!("audio_memory_{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("Config.toml");
    let mut c = AppConfig::default();
    for mode in 0..4 {
        c.audio_haptics.switch_mode(mode, initialize);
        distinctive(&mut c.audio_haptics, mode);
        c.audio_haptics.capture_active_mode();
    }
    // 模拟通用配置保存入口：活跃槽陈旧，直接编辑顶层后保存。
    c.audio_haptics.master_gain_pct = 117;
    c.audio_haptics.c_upgrade_pct = 18;
    c.audio_haptics.enabled = true;
    c.save_config_only(&path).unwrap();
    let mut loaded = AppConfig::load_from_file(&path).unwrap().audio_haptics;
    assert_eq!(loaded.master_gain_pct, 117);
    assert_eq!(loaded.mode_snapshots.d.as_ref().unwrap().master_gain_pct, 117);
    for mode in 0..3 {
        loaded.switch_mode(mode, initialize);
        assert_eq!(loaded.master_gain_pct, 81 + u32::from(mode));
        assert!(loaded.enabled);
    }
    loaded.switch_mode(3, initialize);
    assert_eq!(loaded.master_gain_pct, 117);
    assert_eq!(loaded.c_upgrade_pct, 18);
    assert_eq!(loaded.d_profile_id.as_deref(), Some("crisp"));
    assert_eq!(loaded.d_profile_revision, 1);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn separation_is_opt_in_and_independent_of_presets_and_other_modes() {
    use sorahk::state::audio_state::AudioHapState;
    use std::sync::atomic::Ordering::Relaxed;
    let state = AudioHapState::default();
    let mut a: AudioHapticsConfig = toml::from_str("smart_enabled = true").unwrap();
    for mode in 0..=4 {
        assert!(!a.separation_test.enabled(mode));
    }
    a.separation_test.set(1, true);
    state.apply_config(&a);
    assert!(state.separation_test.load(Relaxed));
    a.switch_mode(2, initialize);
    state.apply_config(&a);
    assert!(!state.separation_test.load(Relaxed));
    a.switch_mode(3, initialize);
    a.separation_test.set(3, true);
    a.separation_test.set(0, true);
    a.separation_test.set(4, true);
    a.separation_test.set(255, true);
    let mut a: AudioHapticsConfig = toml::from_str(&toml::to_string(&a).unwrap()).unwrap();
    for (mode, expected) in [(0, false), (1, true), (2, false), (3, true), (4, false)] {
        a.switch_mode(mode, initialize);
        AudioPresetConfig::default().apply_to(&mut a);
        state.apply_config(&a);
        assert_eq!(a.separation_test.enabled(mode), expected);
        assert_eq!(state.separation_test.load(Relaxed), expected);
    }
    a.separation_test.set(3, false);
    assert!(a.separation_test.enabled(1));
    assert!(!a.separation_test.enabled(3));
    assert!(!a.separation_test.enabled(255));
}

#[test]
fn cinema_mode_roundtrips_and_old_configs_stay_sparse() {
    use sorahk::state::audio_state::{AUDIO_ALGO_E, algorithm_mode_name, resolve_algorithm_mode};
    let legacy = "audio_algorithm_mode = 'd'\npreset = '我的游戏'\nmaster_gain_pct = 67";
    let mut a: AudioHapticsConfig = toml::from_str(legacy).unwrap();
    a.capture_active_mode();
    assert!(a.mode_snapshots.e.is_none());
    assert!(!toml::to_string(&a).unwrap().contains("[mode_snapshots.e]"));
    assert_eq!(AUDIO_ALGO_E, 4);
    assert_eq!(resolve_algorithm_mode(Some("E"), false), AUDIO_ALGO_E);
    assert_eq!(algorithm_mode_name(AUDIO_ALGO_E), "E");
    assert!(a.switch_mode(AUDIO_ALGO_E, initialize));
    distinctive(&mut a, AUDIO_ALGO_E);
    a.capture_active_mode();
    let expected = AudioModeSnapshot::capture(&a);
    let text = toml::to_string(&a).unwrap();
    assert!(text.contains("[mode_snapshots.e]"));
    let mut restored: AudioHapticsConfig = toml::from_str(&text).unwrap();
    assert_eq!(restored.audio_algorithm_mode.as_deref(), Some("e"));
    assert_eq!(restored.mode_snapshots.e.as_ref(), Some(&expected));
    assert!(restored.switch_mode(3, initialize));
    assert_eq!(restored.preset, "我的游戏");
    assert_eq!(restored.master_gain_pct, 67);
    assert!(restored.switch_mode(AUDIO_ALGO_E, initialize));
    assert_eq!(AudioModeSnapshot::capture(&restored), expected);
}
