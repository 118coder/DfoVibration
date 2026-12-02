//! ★R2.19b 简版（Lite）**专用**系统托盘 —— 与完整版托盘彻底分开。
//!
//! ## 为什么要单独一份（而不是继续复用 `src/tray.rs`）
//! 完整版托盘的 `TrayIcon::new()` 第一行读取全局态：它依赖键盘钩子线程
//! 在 `KeyboardHook::new()` 里注册的全局 `AppState`。简版按设计**不装键盘钩子**，
//! 所以那份全局态永远是空的 —— R2.19 实机日志里就是
//! `[thread:tray] [TRAY_INIT] Failed to get app state`，托盘线程直接失败，
//! 窗口一隐藏就没有任何入口可以恢复，表现为"点最小化到托盘后程序关了"。
//!
//! 本模块把这个耦合点整个拿掉：`LiteTray` **直接持有调用方传进来的 `Arc<AppState>`**，
//! 不读全局态、不注册 AUMID、不带连发暂停菜单项、恢复窗口用 Lite 自己的标题。
//! 完整版 `src/tray.rs` 一行不动；以后改完整版托盘不会再连带打断简版。
//!
//! 保留的行为：启动气泡、右键菜单（显示窗口 / 关于 / 退出）、双击显示窗口、
//! 隐藏后 200ms 空转轮询（由 `gui::lite::lite_frame` 负责），退出时清理图标。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow};
use smallvec::SmallVec;
use windows::{
    Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM},
    Win32::System::LibraryLoader::GetModuleHandleW,
    Win32::Graphics::Gdi::{COLOR_WINDOW, GetSysColorBrush, SYS_COLOR_INDEX},
    Win32::System::Threading::Sleep,
    Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIIF_INFO,
        NOTIFYICONDATAW, NOTIFYICONDATAW_0, Shell_NotifyIconW,
    },
    Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CS_HREDRAW, CS_VREDRAW, CreatePopupMenu, CreateWindowExW, CW_USEDEFAULT,
        DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
        GetWindowLongPtrW, GWLP_USERDATA, IDC_ARROW, IDI_APPLICATION, LoadCursorW, LoadIconW,
        MF_SEPARATOR, MF_STRING, MSG, PeekMessageW, PM_REMOVE, PostQuitMessage, RegisterClassW,
        SetForegroundWindow, SetWindowLongPtrW, ShowWindowAsync, SW_RESTORE, TPM_BOTTOMALIGN,
        TPM_LEFTALIGN, TPM_LEFTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_COMMAND,
        WM_DESTROY, WM_LBUTTONDBLCLK, WM_QUIT, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    },
    core::*,
};

use crate::i18n::CachedTranslations;
use crate::state::AppState;

const TRAY_MESSAGE_ID: u32 = WM_APP + 1;
/// 必须与 `src/lite.rs` 的 `ViewportBuilder::with_title(...)` 逐字一致。
pub const LITE_WINDOW_TITLE: &str = "DfoVibration Lite —— 音频震动 (简版)";
const LITE_APP_TITLE: &str = "DfoVibration Lite";

// 命令 ID 与完整版保持同一组值（不同进程，互不干扰）。
const CMD_EXIT: u16 = 1000;
const CMD_SHOW: u16 = 1020;
const CMD_ABOUT: u16 = 1030;

#[inline]
fn wide(text: &str) -> SmallVec<[u16; 256]> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[inline]
fn copy_wide(dst: &mut [u16], text: &str) {
    let src = wide(text);
    let n = src.len().min(dst.len());
    dst[..n].copy_from_slice(&src[..n]);
}

pub struct LiteTray {
    nid: NOTIFYICONDATAW,
    hwnd: HWND,
    /// 保持 `Arc` 存活：窗口过程通过 GWLP_USERDATA 借用它的裸指针。
    state: Arc<AppState>,
    should_exit: Arc<AtomicBool>,
}

impl LiteTray {
    /// 创建简版托盘。`state` 由装配层直接传入，不需要任何全局注册。
    pub fn new(state: Arc<AppState>, should_exit: Arc<AtomicBool>) -> Result<Self> {
        let instance = unsafe { GetModuleHandleW(None)? };
        let window_class = w!("DfoLiteTrayWindowClass");

        let window_icon = unsafe {
            #[allow(clippy::manual_dangling_ptr)]
            let embedded = LoadIconW(Some(instance.into()), PCWSTR::from_raw(1 as *const u16));
            if embedded.is_ok() {
                embedded?
            } else {
                LoadIconW::<PCWSTR>(None, IDI_APPLICATION)?
            }
        };

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(Self::window_procedure),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance.into(),
            hIcon: window_icon,
            hCursor: unsafe { LoadCursorW::<PCWSTR>(None, IDC_ARROW)? },
            hbrBackground: unsafe { GetSysColorBrush(SYS_COLOR_INDEX(COLOR_WINDOW.0 + 1)) },
            lpszMenuName: PCWSTR::null(),
            lpszClassName: window_class,
        };

        let atom = unsafe { RegisterClassW(&wc) };
        if atom == 0 {
            // 1410 = ERROR_CLASS_ALREADY_EXISTS：supervisor 重启线程时容忍复用。
            if unsafe { GetLastError() }.0 != 1410 {
                return Err(anyhow!("Failed to register Lite tray window class"));
            }
        }

        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                window_class,
                w!("DfoLiteTray"),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };

        // 窗口过程不用全局态：把 Arc 的裸指针挂在窗口上，结构体活着时指针恒有效。
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                Arc::as_ptr(&state) as *const AppState as isize,
            );
        }

        let mut nid = NOTIFYICONDATAW {
            // V2 大小（到 guidItem 前）兼容性最好，完整版托盘用的也是这个口径。
            cbSize: std::mem::offset_of!(NOTIFYICONDATAW, guidItem) as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY_MESSAGE_ID,
            hIcon: window_icon,
            ..Default::default()
        };
        copy_wide(&mut nid.szTip, LITE_APP_TITLE);

        if !unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool() {
            unsafe { DestroyWindow(hwnd) };
            return Err(anyhow!("Failed to add Lite tray icon (Shell_NotifyIconW NIM_ADD)"));
        }

        let mut tray = Self {
            nid,
            hwnd,
            state,
            should_exit,
        };
        let translations = CachedTranslations::new(tray.state.language());
        let msg = translations.tray_notification_launched().to_string();
        if let Err(e) = tray.show_balloon(&msg) {
            crate::util::crash_log("LITE_TRAY_BALLOON", &e.to_string());
        }
        Ok(tray)
    }

    /// 启动气泡（直接走 NIF_INFO，不依赖 AUMID/Toast 注册）。
    fn show_balloon(&mut self, message: &str) -> Result<()> {
        let original_flags = self.nid.uFlags;
        self.nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_INFO;
        self.nid.dwInfoFlags = NIIF_INFO;
        copy_wide(&mut self.nid.szInfoTitle, LITE_APP_TITLE);
        copy_wide(&mut self.nid.szInfo, message);
        self.nid.Anonymous = NOTIFYICONDATAW_0 { uTimeout: 5000 };

        let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.nid) }.as_bool();
        self.nid.uFlags = original_flags;
        if !ok {
            return Err(anyhow!("Failed to show Lite tray balloon"));
        }
        Ok(())
    }

    /// 托盘消息循环。只处理 Win32 消息，不碰 UI 帧。
    pub fn run_message_loop(&self) -> Result<()> {
        let mut msg = MSG::default();
        let mut idle = 0u32;
        while !self.should_exit.load(Ordering::Relaxed) {
            unsafe {
                if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    idle = 0;
                    if msg.message == WM_QUIT {
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                } else {
                    idle += 1;
                    Sleep(if idle < 10 { 1 } else if idle < 50 { 5 } else { 10 });
                }
            }
        }
        Ok(())
    }

    /// 从窗口的 GWLP_USERDATA 取回装配层传进来的状态。
    unsafe fn state_from_hwnd(hwnd: HWND) -> Option<&'static AppState> {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const AppState;
        if ptr.is_null() {
            None
        } else {
            Some(unsafe { &*ptr })
        }
    }

    /// 恢复主窗口。先 Win32 直连（绕过 Win11 对隐藏窗口事件循环的节流），
    /// 再置请求位让 eframe 的 `hidden_to_tray` 分支同步状态（双保险）。
    fn restore_main_window(state: &AppState) {
        unsafe {
            if let Ok(hwnd) = FindWindowW(PCWSTR::null(), w!("DfoVibration Lite —— 音频震动 (简版)"))
            {
                if !hwnd.is_invalid() {
                    let _ = ShowWindowAsync(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                } else {
                    crate::util::crash_log("LITE_TRAY_RESTORE", "FindWindowW 返回无效句柄");
                }
            } else {
                crate::util::crash_log("LITE_TRAY_RESTORE", "FindWindowW 未找到 Lite 主窗口");
            }
        }
        state.request_show_window();
    }

    #[allow(non_snake_case)]
    extern "system" fn window_procedure(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            TRAY_MESSAGE_ID => Self::handle_tray_message(hwnd, lparam),
            WM_COMMAND => Self::handle_command(hwnd, wparam),
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn handle_tray_message(hwnd: HWND, lparam: LPARAM) -> LRESULT {
        match lparam.0 as u32 {
            WM_RBUTTONUP => {
                if let Err(e) = Self::show_context_menu(hwnd) {
                    crate::util::crash_log("LITE_TRAY_MENU", &e.to_string());
                }
            }
            WM_LBUTTONDBLCLK => {
                if let Some(state) = unsafe { Self::state_from_hwnd(hwnd) } {
                    Self::restore_main_window(state);
                }
            }
            _ => {}
        }
        LRESULT(0)
    }

    fn handle_command(hwnd: HWND, wparam: WPARAM) -> LRESULT {
        if let Some(state) = unsafe { Self::state_from_hwnd(hwnd) } {
            let cmd = (wparam.0 as u32 & 0xFFFF) as u16;
            match cmd {
                CMD_SHOW => Self::restore_main_window(state),
                CMD_ABOUT => {
                    Self::restore_main_window(state);
                    state.request_show_about();
                }
                CMD_EXIT => state.exit(),
                _ => {}
            }
        }
        LRESULT(0)
    }

    /// Lite 右键菜单：**没有连发暂停项**（简版不装输入钩子，暂停无意义）。
    fn show_context_menu(hwnd: HWND) -> Result<()> {
        let state =
            unsafe { Self::state_from_hwnd(hwnd) }.ok_or_else(|| anyhow!("Lite tray lost state"))?;
        let translations = CachedTranslations::new(state.language());

        unsafe {
            let menu = CreatePopupMenu()?;
            let show = wide(translations.tray_show_window());
            let about = wide(translations.tray_about());
            let exit = wide(translations.tray_exit());

            AppendMenuW(menu, MF_STRING, CMD_SHOW as usize, PCWSTR::from_raw(show.as_ptr()))?;
            AppendMenuW(menu, MF_STRING, CMD_ABOUT as usize, PCWSTR::from_raw(about.as_ptr()))?;
            AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
            AppendMenuW(menu, MF_STRING, CMD_EXIT as usize, PCWSTR::from_raw(exit.as_ptr()))?;

            let mut pos = POINT::default();
            GetCursorPos(&mut pos)?;
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_LEFTBUTTON | TPM_BOTTOMALIGN,
                pos.x,
                pos.y,
                Some(0),
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
        }
        Ok(())
    }
}

impl Drop for LiteTray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.nid);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
