//! Input manager coordinating XInput and Raw Input.
//!
//! Manages device ownership with priority: XInput for Xbox controllers,
//! Raw Input for other HID devices.

use crate::config::HidDeviceBaseline;
use crate::input_ownership::DeviceOwnership;
use crate::rawinput::RawInputHandler;
use crate::state::AppState;
use crate::xinput::XInputHandler;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

/// Global device ownership manager.
static DEVICE_OWNERSHIP: OnceLock<DeviceOwnership> = OnceLock::new();

/// XInput 重置请求 (设备管理页【重置】按钮触发, 蓝牙手柄重连用)
static XINPUT_RESET_REQUEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 请求重置手柄连接: XInputEnable 开关 + 清空设备缓存, 强制重新握手
pub fn request_xinput_reset() {
    XINPUT_RESET_REQUEST.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// 取出重置请求 (XInput 轮询线程调用, 取走即清除)
pub fn take_xinput_reset() -> bool {
    XINPUT_RESET_REQUEST.swap(false, std::sync::atomic::Ordering::Relaxed)
}

// 已连接保持 5ms 蓝牙安全节拍，未连接仍为 100ms。把本轮查询和映射算进周期，
// 发生长耗时时不追赶连查，至少让出 1ms，避免干扰配对或占满核心。
fn poll_rest(connected: bool, elapsed: Duration) -> Duration {
    Duration::from_millis(if connected { 5 } else { 100 })
        .saturating_sub(elapsed).max(Duration::from_millis(1))
}

#[test]
fn poll_budget_includes_work_without_catch_up() {
    assert_eq!(poll_rest(true, Duration::from_micros(700)), Duration::from_micros(4300));
    assert_eq!(poll_rest(true, Duration::from_millis(12)), Duration::from_millis(1));
    assert_eq!(poll_rest(false, Duration::ZERO), Duration::from_millis(100));
}

/// Input manager for all input sources.
pub struct InputManager {
    ownership: DeviceOwnership,
}

impl InputManager {
    /// Creates a new input manager and initializes all input handlers.
    pub fn new(
        state: Arc<AppState>,
        hid_baselines: Vec<HidDeviceBaseline>,
        api_preferences: std::collections::HashMap<String, crate::config::DeviceApiPreference>,
    ) -> anyhow::Result<Self> {
        let ownership = DeviceOwnership::new();

        // Load API preferences
        for (key, pref) in api_preferences {
            if let Some((vid, pid)) = key.split_once(':')
                && let (Ok(vid_u16), Ok(pid_u16)) =
                    (u16::from_str_radix(vid, 16), u16::from_str_radix(pid, 16))
            {
                ownership.set_preference((vid_u16, pid_u16), pref);
            }
        }

        // Initialize global ownership reference
        let _ = DEVICE_OWNERSHIP.set(ownership.clone());

        // Start XInput handler
        let xinput_ownership = ownership.clone();
        let xinput_state = state.clone();
        let _ = thread::Builder::new()
            .name("xinput_thread".to_string())
            .spawn(move || {
                let mut handler = XInputHandler::new(xinput_state.clone(), xinput_ownership);
                let mut started = Instant::now();
                handler.initialize();
                while !xinput_state.should_exit() {
                    thread::sleep(poll_rest(handler.any_connected(), started.elapsed()));
                    if xinput_state.should_exit() { break; }
                    started = Instant::now();
                    handler.poll();
                }
            })
            .map_err(|e| anyhow::anyhow!("Failed to start XInput thread: {}", e))?;

        // Start Raw Input handler
        let _rawinput_thread =
            RawInputHandler::start_thread(state, hid_baselines, ownership.clone());

        Ok(Self { ownership })
    }

    /// Gets reference to device ownership manager.
    #[allow(dead_code)]
    pub fn ownership(&self) -> &DeviceOwnership {
        &self.ownership
    }
}

/// Sets API preference for a device.
#[inline]
pub fn set_device_api_preference(
    vid_pid: (u16, u16),
    preference: crate::config::DeviceApiPreference,
) {
    if let Some(ownership) = DEVICE_OWNERSHIP.get() {
        ownership.set_preference(vid_pid, preference);
    }
}

/// Releases ownership of a device, allowing it to be claimed by a different API.
#[inline]
pub fn release_device_ownership(vid_pid: (u16, u16)) {
    if let Some(ownership) = DEVICE_OWNERSHIP.get() {
        ownership.release_device(vid_pid);
    }
}
