//! ★R2.22 原生手柄震动输出 (PS5 DualSense / NS Pro / Steam 系)。
//!
//! 定位: 算法层输出的 Xbox 左右马达强度 (u16) 经 [`report`] 转译成手柄原生 HID 报告。
//! **不改任何震动算法**, 只在出口多写一路设备。
//!
//! 纪律 (沿用项目红线):
//! - 尽力而为: 设备打不开/写失败只记日志, 不影响 XInput 主路径;
//! - 蓝牙默认关: 发蓝牙报告会让手柄切到完整输入报告, 可能干扰现有 RawInput 识别
//!   (horizon 项目踩过的坑), 需显式开启;
//! - 独立 writer 线程: HID 写可能阻塞, 绝不在震动回调线程里直接写;
//! - 退出归零: 线程退出前给两台设备各发一次"停震"报告。
//!
//! Steam: 内核 hid-steam.c 协议 (feature 0xEB / output 0x80), 尽力而为;
//!   Windows 上 Steam 客户端会独占 HID, 打不开就静默降级。
//! 参考: LionSpacer/horizon (MIT) 的 horizon-dualsense, dekuNukem NS 逆向笔记, Linux hid-steam.c。

pub mod report;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

/// 目标设备类型 (用于日志与路由)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativePad {
    None,
    DualSense,
    SwitchPro,
    /// Steam Controller 2015 / Steam Deck (feature report 0xEB)
    SteamLegacy,
    /// Steam Controller 2 / Ibex 系 (output report 0x80)
    SteamIbex,
}

/// 开关: 全局原生震动 + 蓝牙输出。默认全局开、蓝牙关。
static ENABLED: AtomicBool = AtomicBool::new(true);
static BLUETOOTH: AtomicBool = AtomicBool::new(false);
/// 当前 writer 打开的设备类型 (0=none, 1=DS, 2=NS, 3=SteamLegacy, 4=SteamIbex), 供 UI/诊断查询。
static ACTIVE_PAD: AtomicU8 = AtomicU8::new(0);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    if !on {
        ACTIVE_PAD.store(0, Ordering::Relaxed);
    }
}
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}
pub fn set_bluetooth(on: bool) {
    BLUETOOTH.store(on, Ordering::Relaxed);
}
pub fn bluetooth_enabled() -> bool {
    BLUETOOTH.load(Ordering::Relaxed)
}
pub fn active_pad() -> NativePad {
    match ACTIVE_PAD.load(Ordering::Relaxed) {
        1 => NativePad::DualSense,
        2 => NativePad::SwitchPro,
        3 => NativePad::SteamLegacy,
        4 => NativePad::SteamIbex,
        _ => NativePad::None,
    }
}

/// 发给 writer 的一帧: Xbox 左右马达强度 (0..65535)。
#[derive(Debug, Clone, Copy)]
struct Frame {
    left: u16,
    right: u16,
}

/// 原生震动句柄。持有一个 channel 发送端; drop 时通知 writer 退出。
pub struct NativeHaptics {
    tx: Option<Sender<Frame>>,
    stop: Arc<AtomicBool>,
}

impl NativeHaptics {
    /// 启动后台 writer 线程。失败时返回 None (降级为"没有原生震动"), 主流程不受影响。
    pub fn start() -> Option<Self> {
        let (tx, rx) = mpsc::channel::<Frame>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let spawned = std::thread::Builder::new()
            .name("native-haptics".into())
            .spawn(move || writer_loop(rx, stop_clone));
        match spawned {
            Ok(_) => Some(Self { tx: Some(tx), stop }),
            Err(_) => None,
        }
    }

    /// 提交一帧 Xbox 左右强度 (非阻塞; 通道满/关闭都静默丢弃)。
    pub fn write(&self, left: u16, right: u16) {
        if !is_enabled() {
            return;
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(Frame { left, right });
        }
    }
}

impl Drop for NativeHaptics {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.tx = None; // 关闭通道 → writer 收到 Disconnected 后归零退出
    }
}

/* ═══════════════ 后台 writer ═══════════════ */

struct OpenPad {
    kind: NativePad,
    device: HidDevice,
    bluetooth: bool,
    seq: u8,
    timing: u8,
    vibration: report::Vibration,
    last_sent: Option<(u16, u16)>,
}

impl OpenPad {
    /// 写一帧 (左右为 Xbox u16 0..65535)。相同强度去重; 失败返回 Err 交上层处理。
    /// Steam 手柄用 u16 原值 (内核 strong/weak magnitude 语义), PS5/NS 用 u8。
    fn send(&mut self, left: u16, right: u16) -> Result<(), hidapi::HidError> {
        if self.last_sent == Some((left, right)) {
            return Ok(());
        }
        match self.kind {
            NativePad::DualSense => {
                let l = report::xbox_to_byte(left);
                let r = report::xbox_to_byte(right);
                if self.bluetooth {
                    let frame = report::ds_bluetooth(l, r, self.vibration, true, self.seq);
                    self.device.write(&frame)?;
                    self.seq = self.seq.wrapping_add(1) & 0x0f;
                } else {
                    let frame = report::ds_usb(l, r, self.vibration, true);
                    self.device.write(&frame)?;
                }
            }
            NativePad::SwitchPro => {
                let l = report::xbox_to_byte(left);
                let r = report::xbox_to_byte(right);
                let frame = report::ns_rumble(l, r, self.seq, self.timing);
                self.device.write(&frame)?;
                self.seq = self.seq.wrapping_add(1) & 0x0f;
                self.timing = self.timing.wrapping_add(1);
            }
            NativePad::SteamLegacy => {
                // feature report: hidapi 首字节为 report id (0), 后面 11 字节 payload
                let frame = report::steam_legacy_rumble(left, right);
                self.device.send_feature_report(&frame)?;
            }
            NativePad::SteamIbex => {
                // output report 0x80: hidapi 首字节为 report id
                let frame = report::steam_ibex_rumble(left, right);
                self.device.write(&frame)?;
            }
            NativePad::None => {}
        }
        self.last_sent = Some((left, right));
        Ok(())
    }

    fn release(&mut self) {
        let _ = self.send(0, 0);
    }
}

/// 枚举并打开一台 PS5/NS 手柄。优先 USB; 蓝牙需开关打开。
fn open_pad(api: &HidApi) -> Option<OpenPad> {
    let bt_allowed = bluetooth_enabled();
    let mut bt_candidate: Option<(hidapi::DeviceInfo, NativePad)> = None;

    for info in api.device_list() {
        let vid = info.vendor_id();
        let pid = info.product_id();
        // ★R2.24: 身份判定统一走纯数据层 pad_identity, 与 GUI 图形切换同源,
        // 避免"显示成 A 手柄却按 B 协议震动"的漂移。
        let kind = match crate::pad_identity::detect(vid, pid) {
            crate::pad_identity::PadIdentity::DualSense => NativePad::DualSense,
            crate::pad_identity::PadIdentity::SwitchPro => NativePad::SwitchPro,
            // Steam 手柄: Steam 客户端运行时会独占 HID, 打不开就静默跳过 (尽力而为)
            crate::pad_identity::PadIdentity::SteamLegacy => NativePad::SteamLegacy,
            crate::pad_identity::PadIdentity::SteamIbex => NativePad::SteamIbex,
            crate::pad_identity::PadIdentity::Unknown => continue,
        };
        let bluetooth = matches!(info.bus_type(), hidapi::BusType::Bluetooth);
        if bluetooth && !bt_allowed {
            if bt_candidate.is_none() {
                bt_candidate = Some((info.clone(), kind));
            }
            continue;
        }
        let device = match info.open_device(api) {
            Ok(d) => d,
            Err(_) => continue,
        };
        let vibration = if kind == NativePad::DualSense {
            report::ds_vibration(pid, None)
        } else {
            report::Vibration::V2 // NS / Steam 不用此字段
        };
        return Some(OpenPad {
            kind,
            device,
            bluetooth,
            seq: 0,
            timing: 0,
            vibration,
            last_sent: None,
        });
    }

    // 蓝牙开关打开时, 才回退到蓝牙候选
    if bt_allowed {
        if let Some((info, kind)) = bt_candidate {
            if let Ok(device) = info.open_device(api) {
                let vibration = if kind == NativePad::DualSense {
                    report::ds_vibration(info.product_id(), None)
                } else {
                    report::Vibration::V2
                };
                return Some(OpenPad {
                    kind,
                    device,
                    bluetooth: true,
                    seq: 0,
                    timing: 0,
                    vibration,
                    last_sent: None,
                });
            }
        }
    }
    None
}

fn writer_loop(rx: mpsc::Receiver<Frame>, stop: Arc<AtomicBool>) {
    let mut api = match HidApi::new() {
        Ok(a) => a,
        Err(_) => return, // 无 HID 支持 → 静默降级
    };
    let mut pad: Option<OpenPad> = None;
    let mut last_scan = Instant::now() - Duration::from_secs(10);
    let mut last_error_log = Instant::now() - Duration::from_secs(10);

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let frame = match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(f) => Some(f),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };

        // 每 5s 重新枚举一次 (热插拔自愈); 已有设备时不频繁扫, 只在写失败时立即重扫
        if pad.is_none() && last_scan.elapsed() >= Duration::from_secs(5) {
            last_scan = Instant::now();
            let _ = api.refresh_devices();
            pad = open_pad(&api);
            ACTIVE_PAD.store(
                match pad.as_ref().map(|p| p.kind) {
                    Some(NativePad::DualSense) => 1,
                    Some(NativePad::SwitchPro) => 2,
                    Some(NativePad::SteamLegacy) => 3,
                    Some(NativePad::SteamIbex) => 4,
                    _ => 0,
                },
                Ordering::Relaxed,
            );
        }

        let Some(frame) = frame else { continue };
        if !is_enabled() {
            if let Some(p) = pad.as_mut() {
                p.release();
            }
            continue;
        }
        // 直接传 u16 原值: send() 内部按设备类型决定用 u8 (PS5/NS) 还是 u16 (Steam)
        if let Some(p) = pad.as_mut() {
            if let Err(e) = p.send(frame.left, frame.right) {
                // 写失败: 丢弃会话, 下轮重新枚举
                if last_error_log.elapsed() >= Duration::from_secs(10) {
                    last_error_log = Instant::now();
                    /* ★R2.24 DEBUG: 这里保留对 vibration::vib_log 的单向函数调用。
                     * 表面上与 vibration/core → native_haptics 构成模块级环,
                     * 但 vib_log 只用独立 OnceLock (VIB_LOG_PATH/MIN) 写日志,
                     * 不回调震动层、无状态反写, 运行期不存在初始化死锁。
                     * 强行剥离需重写日志注入链路, 风险大于收益 —— 有意为之。 */
                    crate::vibration::vib_log(&format!("[NATIVE] HID 写失败: {e} (将重扫)"));
                }
                pad = None;
                ACTIVE_PAD.store(0, Ordering::Relaxed);
            }
        }
    }

    // 退出归零
    if let Some(p) = pad.as_mut() {
        p.release();
    }
    ACTIVE_PAD.store(0, Ordering::Relaxed);
}
