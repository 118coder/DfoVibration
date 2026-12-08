//! ★R2.21 更新自升级 —— 解压 zip → 定位新 exe → 生成升级脚本。
//!
//! 设计红线 (沿用更新功能的"不强制"原则):
//! - 下载完**不自动替换**正在运行的 exe; 只解压到 pending 目录 + 生成脚本;
//! - 真正替换由用户点「重启并升级」触发: 脚本等本进程退出 → 覆盖 exe → 拉起新版;
//! - **只换 exe**: Config.toml / Vibration.toml / 映射等用户数据一律不碰;
//! - 直接覆盖旧 exe, 不留 .bak (用户已确认);
//! - exe 在只读目录 (Program Files) 时提前判定, 不可写就不给"重启升级"按钮,
//!   退回"手动解压"提示, 不静默失败。
//!
//! 升级脚本用 Windows 原生 cmd: `ping` 做 1s 粗等待循环, 最多等 30s。
//! 覆盖用 `copy /Y` (目标在同目录, 不涉及跨卷/权限提升)。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::{Edition, exe_dir};

/// 待升级包解压后的根目录名 (在 updates 下)。
const PENDING_DIR: &str = "pending_upgrade";

/// 升级准备结果 —— UI 拿它显示"重启并升级"按钮。
#[derive(Debug, Clone)]
pub struct PendingUpgrade {
    /// 解压出来的新 exe 路径 (在 pending 目录, 已就绪)
    pub new_exe: PathBuf,
    /// 将被替换的当前 exe 路径
    pub target_exe: PathBuf,
    /// 升级脚本路径 (.cmd), 用户点按钮时执行
    pub script: PathBuf,
    /// 版本 (用于提示)
    pub version: String,
}

/// 判断 zip 内某个条目是不是我们要的新 exe。
/// 只认 `.exe` 且文件名含 Sorahk/Lite 且与目标版本一致, 避免误取配置/说明里的同名文件。
fn is_target_exe(name: &str, edition: Edition) -> bool {
    if !name.to_ascii_lowercase().ends_with(".exe") {
        return false;
    }
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase();
    // 排除升级器自身/测试程序
    if base.contains("probe") || base.contains("test") || base.contains("haptics") {
        return false;
    }
    match edition {
        Edition::Sorahk => base.contains("sorahk") && !base.contains("lite"),
        Edition::Lite => base.contains("lite"),
    }
}

/// 当前 exe 路径 + 所在目录是否可写 (决定能否自动升级)。
pub fn can_auto_upgrade() -> bool {
    let exe = exe_dir(); // 先绑定, 避免临时 PathBuf 在 .parent() 后立刻释放
    let Some(dir) = exe.parent() else { return false; };
    let probe = dir.join(".sorahk_upgrade_probe");
    let ok = std::fs::write(&probe, b"1").is_ok();
    if ok {
        let _ = std::fs::remove_file(&probe);
    }
    ok
}

/// 准备一次升级: 解压 zip → 定位新 exe → 写升级脚本。
/// 失败时返回人话错误, UI 直接显示; 不改动任何现有文件。
pub fn prepare(zip_path: &Path, version: &str, edition: Edition) -> Result<PendingUpgrade> {
    if !can_auto_upgrade() {
        bail!("程序目录不可写（可能装在 Program Files），无法自动升级，请手动解压替换");
    }

    let current_exe = std::env::current_exe().context("取当前 exe 路径失败")?;
    let updates = exe_dir().join("updates");
    let stage = updates.join(PENDING_DIR);

    // 清掉上一次的暂存 (幂等)
    if stage.exists() {
        std::fs::remove_dir_all(&stage).context("清理旧升级暂存失败")?;
    }
    std::fs::create_dir_all(&stage).context("创建升级暂存目录失败")?;

    // 解压
    let file = std::fs::File::open(zip_path).context("打开更新包失败")?;
    let mut archive = zip::ZipArchive::new(file).context("更新包不是合法 zip")?;
    let mut found: Option<PathBuf> = None;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).context("读取更新包条目失败")?;
        let raw = entry.name().to_string();
        let rel = Path::new(&raw);
        // 拒绝 zip slip: 条目名不能含 .. 或绝对路径
        if rel.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_))) {
            bail!("更新包含非法路径条目，已拒绝: {raw}");
        }
        if !is_target_exe(&raw, edition) {
            continue;
        }
        let dest = stage.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).context("创建解压目录失败")?;
        }
        let mut out = std::fs::File::create(&dest).context("写入新 exe 失败")?;
        std::io::copy(&mut entry, &mut out).context("解压新 exe 失败")?;
        found = Some(dest);
    }
    let new_exe = found.context("更新包里找不到对应版本的新 exe（完整版找 Sorahk，Lite 找 Lite）")?;

    // 生成升级脚本 (.cmd)
    let script_path = updates.join(format!("upgrade_{version}_{}.cmd", edition.key()));
    let script = build_upgrade_script(&new_exe, &current_exe);
    std::fs::write(&script_path, script).context("写升级脚本失败")?;

    Ok(PendingUpgrade {
        new_exe,
        target_exe: current_exe,
        script: script_path,
        version: version.to_string(),
    })
}

/// 生成 cmd 脚本内容。
/// 关键: 用 wscript 弹一个 msgbox 确认? 不 —— 用户已在界面点过按钮, 这里直接执行。
/// 等待循环: `ping 127.0.0.1 -n 2 >nul` ≈ 1s, 最多 30 次。
fn build_upgrade_script(new_exe: &Path, target_exe: &Path) -> String {
    // 路径统一转 Windows 反斜杠, 并加引号包裹 (中文路径安全)
    let quoted = |p: &Path| -> String { format!("\"{}\"", p.to_string_lossy().replace('/', "\\")) };
    let new_q = quoted(new_exe);
    let target_q = quoted(target_exe);
    // 脚本里 %% 是 cmd 变量转义; 写入文件用单层 %
    format!(
        "@echo off\r\n\
chcp 65001 >nul\r\n\
title DfoVibration 升级\r\n\
set \"NEW={new_q}\"\r\n\
set \"TARGET={target_q}\"\r\n\
echo 正在等待程序退出...\r\n\
set /a N=0\r\n\
:WAIT\r\n\
ping 127.0.0.1 -n 2 >nul\r\n\
set /a N+=1\r\n\
if %N% GEQ 30 goto REPLACE\r\n\
tasklist /FI \"IMAGENAME eq %~nx2\" 2>nul | find /I \"%~nx2\" >nul && goto WAIT\r\n\
:REPLACE\r\n\
echo 正在替换程序...\r\n\
copy /Y %NEW% %TARGET% >nul\r\n\
if errorlevel 1 (\r\n\
  echo 替换失败，请手动解压更新包覆盖。\r\n\
  pause\r\n\
  exit /b 1\r\n\
)\r\n\
echo 启动新版本...\r\n\
start \"\" %TARGET%\r\n\
timeout /t 2 >nul\r\n\
del \"%~f0\" >nul 2>&1\r\n\
exit /b 0\r\n"
    )
}

/// 执行升级: 拉起 cmd 脚本 (独立进程), 调用方随后应立即退出主程序。
pub fn launch_upgrade(pending: &PendingUpgrade) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x00000008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
        let mut cmd = std::process::Command::new("cmd");
        cmd.arg("/C").arg(&pending.script)
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        cmd.spawn().context("启动升级脚本失败")?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = pending;
        bail!("自动升级仅支持 Windows")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_name_matching() {
        assert!(is_target_exe("DfoVibration-Sorahk_R2.21.exe", Edition::Sorahk));
        assert!(!is_target_exe("DfoVibration-Sorahk_R2.21.exe", Edition::Lite));
        assert!(is_target_exe("DfoVibration-Lite_R2.21.exe", Edition::Lite));
        assert!(!is_target_exe("ui/config.exe", Edition::Sorahk));
        assert!(!is_target_exe("audio-device-probe.exe", Edition::Sorahk));
    }

    #[test]
    fn script_replaces_and_relaunches() {
        let s = build_upgrade_script(
            Path::new("E:/app/updates/pending/new.exe"),
            Path::new("E:/app/old.exe"),
        );
        assert!(s.contains("copy /Y"), "必须覆盖旧 exe");
        assert!(s.contains("start \"\""), "必须拉起新程序");
        assert!(s.contains("tasklist"), "必须等待旧进程退出");
    }
}
