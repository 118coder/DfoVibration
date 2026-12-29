//! 登录启动仅由设置页的显式操作管理。复用 Windows 当前用户 Run，
//! 不写配置包、不碰系统的禁用记录，也不删除用户自己建的快捷方式。
use super::BackendService;
use anyhow::{Result, ensure};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, w};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("DfoVibration (Tray)");
const FLAG: &str = "--start-in-tray";

/// 两版共用一个条目，避免同时启动两个引擎。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoginEntry {
    Off,
    Current,
    Other,
}

fn command(exe: &Path) -> Result<String> {
    let path = exe
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("请将程序移到常规路径"))?;
    ensure!(
        exe.is_absolute() && !path.contains(['"', '\0']),
        "程序路径无效"
    );
    let value = format!("\"{path}\" {FLAG}");
    ensure!(
        value.encode_utf16().count() < 260,
        "程序路径太长，请移到较短的路径再开启"
    );
    Ok(value)
}

fn classify(stored: Option<&str>, current: &str) -> Result<LoginEntry> {
    match stored {
        None => Ok(LoginEntry::Off),
        Some(s) if s.eq_ignore_ascii_case(current) => Ok(LoginEntry::Current),
        Some(s)
            if s.starts_with('"')
                && s.ends_with("\" --start-in-tray")
                && s.matches('"').count() == 2 =>
        {
            Ok(LoginEntry::Other)
        }
        _ => anyhow::bail!("同名启动项不是本程序创建的，未改动"),
    }
}

fn read_entry(current: &str) -> Result<LoginEntry> {
    let mut data = [0u16; 261];
    let mut bytes = std::mem::size_of_val(&data) as u32;
    // SAFETY: 两个常量均为 NUL 结尾，输出缓冲区按字节传入实际容量。
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(LoginEntry::Off);
    }
    result.ok()?;
    let value = String::from_utf16(&data[..bytes as usize / 2])?;
    classify(Some(value.trim_end_matches('\0')), current)
}

impl BackendService {
    pub(crate) fn login_entry(&self) -> Result<LoginEntry> {
        if self.cfg.path().is_none() {
            return Ok(LoginEntry::Off);
        } // 无头预览
        read_entry(&command(&std::env::current_exe()?)?)
    }

    pub(crate) fn change_login_entry(&self, expected: LoginEntry) -> Result<()> {
        ensure!(self.cfg.path().is_some(), "预览模式不能修改启动项");
        let value = command(&std::env::current_exe()?)?;
        ensure!(read_entry(&value)? == expected, "启动项已变动，请重新确认");
        if expected == LoginEntry::Current {
            // 只有读回的命令与当前程序一致，才允许取消。
            unsafe {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME).ok()?;
            }
        } else {
            let wide: Vec<_> = value.encode_utf16().chain([0]).collect();
            // SAFETY: REG_SZ 的长度包括结尾的 NUL；调用返回前 wide 一直有效。
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    RUN,
                    NAME,
                    REG_SZ.0,
                    Some(wide.as_ptr().cast()),
                    (wide.len() * 2) as u32,
                )
                .ok()?;
            }
        }
        Ok(())
    }

    /// 仅在 Shell 确认已添加图标之后持有，托盘线程退出或崩溃后恢复窗口。
    pub(crate) fn tray_online(&self) -> TraySession<'_> {
        self.tray_ready.store(true, Ordering::Release);
        TraySession(self)
    }

    pub(crate) fn tray_available(&self) -> bool {
        self.tray_ready.load(Ordering::Acquire)
    }

    /// eframe 会主动显示首帧；后台启动时延迟创建整个窗口，而不是先显示再隐藏。
    /// 返回 false 表示用户从托盘直接退出。引擎、托盘和配置调度均已在运行。
    pub(crate) fn wait_for_window(&self) -> bool {
        let start = Instant::now();
        loop {
            if self.should_exit() {
                self.quit();
                return false;
            }
            if self.take_show_window_request()
                || (!self.tray_available() && start.elapsed() >= Duration::from_secs(3))
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

pub(crate) struct TraySession<'a>(&'a BackendService);

impl Drop for TraySession<'_> {
    fn drop(&mut self) {
        self.0.tray_ready.store(false, Ordering::Release);
        if !self.0.should_exit() {
            self.0.app.request_show_window();
        }
    }
}

/// Run 没有“起始目录”，不得跑到 System32 新建一个空配置。
pub(crate) fn prepare_launch() -> Result<bool> {
    if !std::env::args_os().skip(1).any(|arg| arg == FLAG) {
        return Ok(false);
    }
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| anyhow::anyhow!("未找到程序目录"))?;
    std::env::set_current_dir(dir)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_command_is_quoted_and_only_matches_its_owner() {
        let exe = Path::new(r"E:\手柄 震动\Lite.exe");
        let cmd = command(exe).unwrap();
        assert_eq!(cmd, r#""E:\手柄 震动\Lite.exe" --start-in-tray"#);
        assert_eq!(classify(None, &cmd).unwrap(), LoginEntry::Off);
        assert_eq!(classify(Some(&cmd), &cmd).unwrap(), LoginEntry::Current);
        let other = command(Path::new(r"E:\软件\Sorahk.exe")).unwrap();
        assert_eq!(classify(Some(&other), &cmd).unwrap(), LoginEntry::Other);
        assert!(classify(Some("manually-added.exe"), &cmd).is_err());
        assert!(command(Path::new(&format!(r"E:\{}\test.exe", "目录".repeat(130)))).is_err());
    }

    #[test]
    fn preview_does_not_register_and_tray_loss_restores_window() {
        let backend = BackendService::for_preview(Default::default()).unwrap();
        assert!(backend.change_login_entry(LoginEntry::Off).is_err());
        assert!(!backend.tray_available());
        let tray = backend.tray_online();
        assert!(backend.tray_available());
        backend.app.request_show_about();
        backend.app.request_show_window();
        assert!(backend.wait_for_window());
        assert!(backend.take_show_about_request());
        drop(tray);
        assert!(!backend.tray_available());
        assert!(backend.take_show_window_request());
        backend.app.exit();
        assert!(!backend.wait_for_window());
    }
}
