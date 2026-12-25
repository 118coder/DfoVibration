//! ★R2.23 单文件打包存储: 把原先散落的 4 个配置文件收进一个 `DfoVibration.pack`
//! (Config.toml / Vibration.toml / Vibration-ACT.toml / JobVibration.toml)。
//!
//! 文件格式: 8 字节魔数 `DFOPK1\n` + gzip(deflate) 压缩的 TOML 文本。
//! 解压后的 TOML 顶层带 `schema = 1`, 各配置以独立子表存放:
//!   [config]        —— 原 Config.toml
//!   [vibration_s4]  —— 原 Vibration.toml      (S4+ 路线)
//!   [vibration_s1]  —— 原 Vibration-ACT.toml  (S1 ACT 路线)
//!   [job_vibration] —— 原 JobVibration.toml
//! 以后新增预设类型只需再加一个子表; 老版本读到不认识的子表会忽略 (向后兼容)。
//!
//! 迁移: 启动发现没有 pack 但有旧 toml 时, 读旧文件 → 生成 pack → 当场读回校验 →
//! 把旧文件收进 `legacy_backup/` 子目录 (不直接删除, 可回退旧版)。

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::{
    AppConfig, VIBRATION_FILE, VIBRATION_FILE_ACT, VibrationConfig, VibrationPreset,
};

/// 新的单文件配置名 (放程序同目录)。
pub const PACK_FILE: &str = "DfoVibration.pack";
/// 迁移后旧 toml 的归属子目录。
pub const LEGACY_BACKUP_DIR: &str = "legacy_backup";
/// 打包内容的结构版本号。
pub const SCHEMA_VERSION: i64 = 1;

pub const SEC_CONFIG: &str = "config";
pub const SEC_VIB_S4: &str = "vibration_s4";
pub const SEC_VIB_S1: &str = "vibration_s1";
pub const SEC_JOB: &str = "job_vibration";

const MAGIC: &[u8] = b"DFOPK1\n";
const LEGACY_CONFIG_FILE: &str = "Config.toml";
const LEGACY_JOB_FILE: &str = "JobVibration.toml";

/// 同进程内所有 pack 写入串行化 (读-改-写跨线程会互相覆盖)。
static PACK_IO_LOCK: Mutex<()> = Mutex::new(());
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 判断一个路径是否指向打包文件 (按文件名 `DfoVibration.pack` 或 `.pack` 扩展名)。
pub fn is_pack_path(path: &Path) -> bool {
    if let Some(n) = path.file_name().and_then(|n| n.to_str()) {
        if n.eq_ignore_ascii_case(PACK_FILE) {
            return true;
        }
    }
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("pack"))
        .unwrap_or(false)
}

/// 路线 → 子表名 (true = S1 ACT 老版本, false = S4 新版)。
pub fn route_section(legacy: bool) -> &'static str {
    if legacy { SEC_VIB_S1 } else { SEC_VIB_S4 }
}

/// 任意 Serialize 结构 → TOML 值 (经由文本中转, 不依赖 Value::try_from 的 API 细节)。
pub fn to_value<T: Serialize>(v: &T) -> Result<toml::Value> {
    let text = toml::to_string(v).context("序列化 TOML 失败")?;
    toml::from_str(&text).context("转 TOML 值失败")
}

/// TOML 值 → 任意 Deserialize 结构。
pub fn from_value<T: serde::de::DeserializeOwned>(v: &toml::Value) -> Result<T> {
    let text = toml::to_string(v).context("序列化 TOML 值失败")?;
    toml::from_str(&text).context("解析 TOML 失败")
}

fn default_doc() -> toml::Value {
    let mut t = toml::map::Map::new();
    t.insert("schema".to_string(), toml::Value::Integer(SCHEMA_VERSION));
    toml::Value::Table(t)
}

/// 取子表 (不存在返回 None)。
pub fn section<'a>(doc: &'a toml::Value, key: &str) -> Option<&'a toml::Value> {
    doc.get(key)
}

fn encode_doc(doc: &toml::Value) -> Result<Vec<u8>> {
    let text = toml::to_string_pretty(doc).context("序列化打包内容失败")?;
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(text.as_bytes())
        .context("压缩打包内容失败")?;
    let compressed = enc.finish().context("压缩打包内容失败")?;
    let mut out = Vec::with_capacity(MAGIC.len() + compressed.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&compressed);
    Ok(out)
}

fn decode_bytes(bytes: &[u8]) -> Result<toml::Value> {
    if !bytes.starts_with(MAGIC) {
        bail!("不是 DfoVibration 打包文件 (文件头不符)");
    }
    let mut dec = flate2::read::GzDecoder::new(&bytes[MAGIC.len()..]);
    let mut text = String::new();
    dec.read_to_string(&mut text)
        .context("解压打包文件失败")?;
    let doc: toml::Value = toml::from_str(&text).context("解析打包内容失败")?;
    if !doc.is_table() {
        bail!("打包内容顶层不是表");
    }
    Ok(doc)
}

/// 读打包文件: 不存在返回 `Ok(None)`; 损坏/格式不符返回 Err。
pub fn read_doc(path: &Path) -> Result<Option<toml::Value>> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(e).with_context(|| format!("读取打包文件 {} 失败", path.display()));
        }
    };
    let doc = decode_bytes(&bytes)
        .with_context(|| format!("打包文件 {} 损坏或格式不符", path.display()))?;
    Ok(Some(doc))
}

fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        }
    }
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = std::path::PathBuf::from(tmp);
    fs::write(&tmp, bytes)?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

fn write_doc(path: &Path, doc: &toml::Value) -> Result<()> {
    let bytes = encode_doc(doc)?;
    write_atomic_bytes(path, &bytes)
}

/// 原子更新打包文件里的一个或多个子表 (读-改-写, 进程内互斥)。
/// 文件不存在时按空包新建 (带 schema 版本号)。
pub fn set_sections(path: &Path, entries: &[(&str, toml::Value)]) -> Result<()> {
    let _guard = PACK_IO_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut doc = read_doc(path)?.unwrap_or_else(default_doc);
    let table = match &mut doc {
        toml::Value::Table(t) => t,
        _ => bail!("打包内容顶层不是表"),
    };
    table
        .entry("schema".to_string())
        .or_insert(toml::Value::Integer(SCHEMA_VERSION));
    for (key, value) in entries {
        table.insert((*key).to_string(), value.clone());
    }
    write_doc(path, &doc)
}

/// 原子更新单个子表。
pub fn set_section(path: &Path, key: &str, value: toml::Value) -> Result<()> {
    set_sections(path, &[(key, value)])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VibSection {
    #[serde(default)]
    vibration: VibrationConfig,
    #[serde(default)]
    vibration_presets: Vec<VibrationPreset>,
}

fn read_legacy_vib_section(path: &Path) -> Result<Option<toml::Value>> {
    match fs::read_to_string(path) {
        Ok(text) => match toml::from_str::<VibSection>(&text) {
            Ok(file) => Ok(Some(to_value(&file)?)),
            Err(e) => {
                // 与旧版"坏震动文件不阻断启动"的纪律一致: 跳过该段, 旧文件仍会进备份。
                eprintln!("pack: 旧震动文件 {} 解析失败, 跳过 ({e})", path.display());
                Ok(None)
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("读取旧震动文件 {} 失败", path.display())),
    }
}

/// 启动时迁移: 没有 `DfoVibration.pack` 但有旧 toml 时, 打包成单文件。
///
/// 返回 `true` 表示本次完成了迁移 (已生成 pack 并把旧文件收进 `legacy_backup/`)。
/// 任何一步失败都会返回 Err, 且**不移动旧文件**, 避免丢配置。
pub fn migrate_legacy_if_needed(dir: &Path) -> Result<bool> {
    let pack_path = dir.join(PACK_FILE);
    if pack_path.exists() {
        return Ok(false);
    }
    let cfg_path = dir.join(LEGACY_CONFIG_FILE);
    let vib_s4_path = dir.join(VIBRATION_FILE);
    let vib_s1_path = dir.join(VIBRATION_FILE_ACT);
    let job_path = dir.join(LEGACY_JOB_FILE);
    let has_legacy = cfg_path.exists()
        || vib_s4_path.exists()
        || vib_s1_path.exists()
        || job_path.exists();
    if !has_legacy {
        return Ok(false);
    }

    // 1) 主配置
    let config = if cfg_path.exists() {
        AppConfig::load_from_file(&cfg_path)
            .with_context(|| format!("读取旧配置 {} 失败", cfg_path.display()))?
    } else {
        AppConfig::default()
    };

    // 2) 两条路线的震动设定 (兼容老布局: S1 用户只有 Vibration.toml 时整份归 S1)
    let mut s4 = read_legacy_vib_section(&vib_s4_path)?;
    let mut s1 = read_legacy_vib_section(&vib_s1_path)?;
    if config.vib_legacy_client && s1.is_none() && s4.is_some() {
        s1 = s4.take();
    }

    // 3) 全职业预设快照
    let job = match fs::read_to_string(&job_path) {
        Ok(text) => match toml::from_str::<crate::job_presets::JobVibrationConfig>(&text) {
            Ok(j) => Some(to_value(&j)?),
            Err(e) => {
                eprintln!("pack: 旧 JobVibration.toml 解析失败, 跳过该段 ({e})");
                None
            }
        },
        Err(_) => None,
    };

    // 4) 组装并写入
    let mut doc = default_doc();
    let table = doc.as_table_mut().expect("default_doc 是表");
    table.insert(SEC_CONFIG.to_string(), to_value(&config)?);
    if let Some(v) = s4 {
        table.insert(SEC_VIB_S4.to_string(), v);
    }
    if let Some(v) = s1 {
        table.insert(SEC_VIB_S1.to_string(), v);
    }
    if let Some(v) = job {
        table.insert(SEC_JOB.to_string(), v);
    }
    write_doc(&pack_path, &doc)?;

    // 5) 读回校验 (解压 + 配置段能反序列化); 不通过就中止, 旧文件不动
    let back = read_doc(&pack_path)?.ok_or_else(|| anyhow::anyhow!("打包文件写入后读回为空"))?;
    let sec = section(&back, SEC_CONFIG)
        .ok_or_else(|| anyhow::anyhow!("打包文件读回缺少 [config] 段"))?;
    let _: AppConfig = from_value(sec).context("打包文件读回校验失败")?;

    // 6) 旧文件收进 legacy_backup/
    let backup = dir.join(LEGACY_BACKUP_DIR);
    fs::create_dir_all(&backup).ok();
    let mut moved = 0usize;
    for name in [
        LEGACY_CONFIG_FILE,
        VIBRATION_FILE,
        VIBRATION_FILE_ACT,
        LEGACY_JOB_FILE,
    ] {
        let src = dir.join(name);
        if !src.exists() {
            continue;
        }
        let mut dst = backup.join(name);
        if dst.exists() {
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            dst = backup.join(format!("{name}.{ts}.bak"));
        }
        match fs::rename(&src, &dst) {
            Ok(_) => moved += 1,
            Err(e) => eprintln!(
                "pack: 旧文件 {} 移入 {} 失败 ({e}), 保留原处",
                src.display(),
                backup.display()
            ),
        }
    }
    eprintln!(
        "pack: 已把 {moved} 个旧配置文件打包为 {} (旧文件收在 {})",
        pack_path.display(),
        backup.display()
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sorahk_pack_{}_{}_{}",
            name,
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
    fn pack_roundtrip_config_and_sections() {
        let dir = temp_dir("roundtrip");
        let path = dir.join(PACK_FILE);
        let mut cfg = AppConfig::default();
        cfg.always_on_top = true;
        cfg.interval = 42;
        let vib = VibrationConfig::default();
        let presets = crate::config::default_vibration_presets();
        let vib_val = to_value(&VibSection {
            vibration: vib.clone(),
            vibration_presets: presets.clone(),
        })
        .unwrap();
        set_sections(
            &path,
            &[
                (SEC_CONFIG, to_value(&cfg).unwrap()),
                (SEC_VIB_S4, vib_val),
            ],
        )
        .unwrap();

        let doc = read_doc(&path).unwrap().unwrap();
        let loaded: AppConfig = from_value(section(&doc, SEC_CONFIG).unwrap()).unwrap();
        assert!(loaded.always_on_top);
        assert_eq!(loaded.interval, 42);
        let s4: VibSection = from_value(section(&doc, SEC_VIB_S4).unwrap()).unwrap();
        assert_eq!(s4.vibration_presets.len(), presets.len());

        // 再更新单个子表: 其他子表保留
        set_section(
            &path,
            SEC_VIB_S1,
            to_value(&VibSection {
                vibration: VibrationConfig::default(),
                vibration_presets: Vec::new(),
            })
            .unwrap(),
        )
        .unwrap();
        let doc = read_doc(&path).unwrap().unwrap();
        assert!(section(&doc, SEC_CONFIG).is_some(), "config 段被覆盖掉了");
        assert!(section(&doc, SEC_VIB_S4).is_some(), "s4 段被覆盖掉了");
        assert!(section(&doc, SEC_VIB_S1).is_some(), "s1 段缺失");

        let bytes = fs::read(&path).unwrap();
        assert!(bytes.starts_with(MAGIC), "文件头魔数不对");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_pack_is_rejected() {
        let dir = temp_dir("corrupt");
        let path = dir.join(PACK_FILE);
        fs::write(&path, b"DFOPK1\nnot-gzip").unwrap();
        assert!(read_doc(&path).is_err(), "坏包应报错");
        fs::write(&path, b"plain text").unwrap();
        assert!(read_doc(&path).is_err(), "无魔数应报错");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_legacy_packs_all_files_and_moves_them_to_backup() {
        let dir = temp_dir("migrate");
        // 造旧文件: Config.toml(S4 路线) + Vibration.toml + Vibration-ACT.toml + JobVibration.toml
        let mut cfg = AppConfig::default();
        cfg.interval = 33;
        cfg.vib_legacy_client = false;
        cfg.save_config_only(dir.join("Config.toml")).unwrap();
        let mut c_s4 = AppConfig::default();
        c_s4.vibration.attack_gain = 77;
        c_s4.save_vibration_exact_file(dir.join("Vibration.toml")).unwrap();
        let mut c_s1 = AppConfig::default();
        c_s1.vibration.attack_gain = 66;
        c_s1.save_vibration_exact_file(dir.join("Vibration-ACT.toml")).unwrap();
        fs::write(
            dir.join("JobVibration.toml"),
            "base_job = \"鬼剑士\"\nclass_name = \"剑魂\"\napplied = true\nparams = [1, 2, 3]\nrank_duration = 5\nrank_level_gain = 6\n",
        )
        .unwrap();

        let migrated = migrate_legacy_if_needed(&dir).unwrap();
        assert!(migrated, "应执行迁移");
        let pack = dir.join(PACK_FILE);
        assert!(pack.exists(), "未生成 pack");
        assert!(!dir.join("Config.toml").exists(), "旧 Config.toml 应移走");
        assert!(!dir.join("Vibration.toml").exists(), "旧 Vibration.toml 应移走");
        assert!(!dir.join("Vibration-ACT.toml").exists(), "旧 Vibration-ACT.toml 应移走");
        assert!(!dir.join("JobVibration.toml").exists(), "旧 JobVibration.toml 应移走");
        for n in ["Config.toml", "Vibration.toml", "Vibration-ACT.toml", "JobVibration.toml"] {
            assert!(dir.join(LEGACY_BACKUP_DIR).join(n).exists(), "备份缺 {n}");
        }

        let doc = read_doc(&pack).unwrap().unwrap();
        let loaded: AppConfig = from_value(section(&doc, SEC_CONFIG).unwrap()).unwrap();
        assert_eq!(loaded.interval, 33);
        let s4: VibSection = from_value(section(&doc, SEC_VIB_S4).unwrap()).unwrap();
        assert_eq!(s4.vibration.attack_gain, 77);
        let s1: VibSection = from_value(section(&doc, SEC_VIB_S1).unwrap()).unwrap();
        assert_eq!(s1.vibration.attack_gain, 66);
        let job: crate::job_presets::JobVibrationConfig =
            from_value(section(&doc, SEC_JOB).unwrap()).unwrap();
        assert_eq!(job.base_job, "鬼剑士");
        assert_eq!(job.params, vec![1, 2, 3]);

        // 二次调用不再迁移
        assert!(!migrate_legacy_if_needed(&dir).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_s1_legacy_single_vibration_file_goes_to_s1_section() {
        // 老布局: S1 用户只有 Vibration.toml → 整份归 S1, S4 段缺省
        let dir = temp_dir("migrate_s1_only");
        let mut cfg = AppConfig::default();
        cfg.vib_legacy_client = true;
        cfg.save_config_only(dir.join("Config.toml")).unwrap();
        let mut c = AppConfig::default();
        c.vibration.attack_gain = 88;
        c.save_vibration_exact_file(dir.join("Vibration.toml")).unwrap();

        assert!(migrate_legacy_if_needed(&dir).unwrap());
        let doc = read_doc(&dir.join(PACK_FILE)).unwrap().unwrap();
        assert!(section(&doc, SEC_VIB_S4).is_none(), "S1 老布局不应产出 S4 段");
        let s1: VibSection = from_value(section(&doc, SEC_VIB_S1).unwrap()).unwrap();
        assert_eq!(s1.vibration.attack_gain, 88);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_noop_when_no_legacy_or_pack_exists() {
        let dir = temp_dir("empty");
        assert!(!migrate_legacy_if_needed(&dir).unwrap());
        assert!(!dir.join(PACK_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

