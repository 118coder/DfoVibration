//! ★R2.23 单文件配置 (DfoVibration.pack) 集成测试:
//! 新建只有单文件、读写往返、两条震动路线互不串味、职业段保留、旧 toml 迁移。

use sorahk::config::AppConfig;
use sorahk::pack::{LEGACY_BACKUP_DIR, PACK_FILE};
use std::fs;
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "sorahk_pack_it_{}_{}_{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn fresh_pack_creates_only_single_file() {
    let dir = temp_dir("fresh");
    let pack = dir.join(PACK_FILE);
    let mut cfg = AppConfig::load_or_create(&pack).unwrap();
    assert!(pack.exists(), "应生成 DfoVibration.pack");
    assert!(!dir.join("Config.toml").exists(), "不应再生成 Config.toml");
    assert!(!dir.join("Vibration.toml").exists(), "不应再生成 Vibration.toml");
    assert!(!dir.join("Vibration-ACT.toml").exists(), "不应再生成 Vibration-ACT.toml");

    cfg.always_on_top = true;
    cfg.interval = 47;
    cfg.save_to_file(&pack).unwrap();

    let loaded = AppConfig::load_from_file(&pack).unwrap();
    assert!(loaded.always_on_top);
    assert_eq!(loaded.interval, 47);
    assert!(!dir.join("Config.toml").exists());
    assert!(!dir.join("Vibration.toml").exists());
    assert!(!dir.join("Vibration-ACT.toml").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pack_keeps_two_routes_isolated() {
    let dir = temp_dir("routes");
    let pack = dir.join(PACK_FILE);
    let mut cfg = AppConfig::load_or_create(&pack).unwrap();

    // S4 路线: 参数 11
    cfg.vib_legacy_client = false;
    cfg.vibration.attack_gain = 11;
    cfg.save_vibration_to_file(&pack).unwrap();

    // 切到 S1: 首次使用 → 默认
    let had = cfg.switch_vibration_edition_to(&pack, false, true);
    assert!(!had, "S1 首次使用应返回 false");
    cfg.vibration.attack_gain = 22;
    cfg.save_vibration_to_file(&pack).unwrap();

    // 切回 S4: 参数应还是 11
    let had = cfg.switch_vibration_edition_to(&pack, true, false);
    assert!(had, "S4 已有历史段");
    assert_eq!(cfg.vibration.attack_gain, 11);

    // 再切 S1: 参数应还是 22
    let had = cfg.switch_vibration_edition_to(&pack, false, true);
    assert!(had, "S1 已有历史段");
    assert_eq!(cfg.vibration.attack_gain, 22);

    assert!(!dir.join("Vibration.toml").exists());
    assert!(!dir.join("Vibration-ACT.toml").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pack_job_section_survives_config_save() {
    use sorahk::job_presets::{
        JobVibrationConfig, load_job_vibration_from, save_job_vibration_to,
    };
    let dir = temp_dir("job");
    let pack = dir.join(PACK_FILE);
    let job_cfg = JobVibrationConfig {
        base_job: "鬼剑士".into(),
        class_name: "剑魂".into(),
        applied: true,
        params: vec![1, 2, 3],
        rank_duration: 5,
        rank_level_gain: 6,
    };
    save_job_vibration_to(&pack, &job_cfg).unwrap();
    let loaded = load_job_vibration_from(&pack).unwrap().unwrap();
    assert_eq!(loaded.base_job, "鬼剑士");
    assert_eq!(loaded.params, vec![1, 2, 3]);

    // 之后保存配置不能把 [job_vibration] 段冲掉
    let mut app = AppConfig::load_or_create(&pack).unwrap();
    app.save_config_only(&pack).unwrap();
    app.save_to_file(&pack).unwrap();
    let loaded = load_job_vibration_from(&pack).unwrap().unwrap();
    assert_eq!(loaded.class_name, "剑魂");
    assert_eq!(loaded.params, vec![1, 2, 3]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn load_or_create_migrates_legacy_toml_into_pack() {
    let dir = temp_dir("migrate");
    let mut cfg = AppConfig::default();
    cfg.interval = 38;
    cfg.vib_legacy_client = false;
    cfg.save_to_file(dir.join("Config.toml")).unwrap();
    let job_toml = concat!(
        "base_job = \"剑士\"\n",
        "class_name = \"剑魂\"\n",
        "applied = true\n",
        "params = [9]\n",
        "rank_duration = 1\n",
        "rank_level_gain = 2\n",
    );
    fs::write(dir.join("JobVibration.toml"), job_toml).unwrap();

    let pack = dir.join(PACK_FILE);
    let loaded = AppConfig::load_or_create(&pack).unwrap();
    assert_eq!(loaded.interval, 38);
    assert!(pack.exists());
    assert!(dir.join(LEGACY_BACKUP_DIR).join("Config.toml").exists());
    assert!(dir.join(LEGACY_BACKUP_DIR).join("Vibration.toml").exists());
    assert!(dir.join(LEGACY_BACKUP_DIR).join("JobVibration.toml").exists());
    assert!(!dir.join("Config.toml").exists());
    assert!(!dir.join("Vibration.toml").exists());

    let job = sorahk::job_presets::load_job_vibration_from(&pack)
        .unwrap()
        .unwrap();
    assert_eq!(job.class_name, "剑魂");
    assert_eq!(job.params, vec![9]);
    let _ = fs::remove_dir_all(&dir);
}
