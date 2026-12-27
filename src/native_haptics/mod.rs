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
//! - 禁用、重新启用和退出：writer 归零并释放旧设备，旧帧不得跨代写出。
//!
//! Steam: 内核 hid-steam.c 协议 (feature 0x8F、0xEB / output 0x80), 尽力而为;
//!   Windows 上 Steam 客户端会独占 HID, 打不开就静默降级。
//! 参考: LionSpacer/horizon (MIT) 的 horizon-dualsense, dekuNukem NS 逆向笔记, Linux hid-steam.c。

pub mod report;
mod steam;
mod switch;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

/// 目标设备类型 (用于日志与路由)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativePad {
    None,
    DualSense,
    SwitchPro,
    /// Steam Controller 2015 / Steam Deck (feature 0x8F / 0xEB)
    SteamLegacy,
    /// Steam Controller 2 / Ibex 系 (output report 0x80)
    SteamIbex,
}

/// 一次原子读取同时取得开关与代次：偶数启用，奇数禁用。快速关→开也能隔离旧队列。
struct OutputGate(AtomicU64);

impl OutputGate {
    fn epoch(&self) -> Option<u64> {
        let n = self.0.load(Ordering::Acquire);
        (n & 1 == 0).then_some(n)
    }

    fn set(&self, on: bool) {
        let _ = self
            .0
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                ((n & 1 == 0) != on).then(|| n.wrapping_add(1))
            });
    }

    /// 每次唤醒都执行（含无帧超时）。新一代第一帧不丢，旧帧也不用于触发枚举。
    fn allow_tick(
        &self,
        session: &mut Option<u64>,
        frame: Option<Frame>,
        reset: impl FnOnce(),
    ) -> bool {
        let current = self.epoch();
        if *session != current {
            reset();
            *session = current;
        }
        current.is_some() && frame.is_none_or(|f| Some(f.epoch) == current)
    }
}

static OUTPUT: OutputGate = OutputGate(AtomicU64::new(0));
static BLUETOOTH: AtomicBool = AtomicBool::new(false);
/// 当前 writer 打开的设备类型 (0=none, 1=DS, 2=NS, 3=SteamLegacy, 4=SteamIbex), 供 UI/诊断查询。
static ACTIVE_PAD: AtomicU8 = AtomicU8::new(0);

pub fn set_enabled(on: bool) {
    OUTPUT.set(on);
    if !on {
        ACTIVE_PAD.store(0, Ordering::Relaxed);
    }
}
pub fn is_enabled() -> bool {
    OUTPUT.epoch().is_some()
}
pub fn set_bluetooth(on: bool) {
    if BLUETOOTH.swap(on, Ordering::AcqRel) != on {
        OUTPUT.0.fetch_add(2, Ordering::AcqRel); // 旧连接归零，保持总开关奇偶位
    }
}
pub fn bluetooth_enabled() -> bool {
    BLUETOOTH.load(Ordering::Relaxed)
}
pub fn active_pad() -> NativePad {
    if !is_enabled() {
        return NativePad::None;
    }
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
    epoch: u64,
    at: Instant,
    left: u16,
    right: u16,
}

/// 单槽邮箱：音频线程只替换最新值，绝不持锁读写 HID。握手期间收到的停震覆盖旧音频。
#[derive(Default)]
struct Mailbox {
    latest: Mutex<Option<Frame>>,
    stop: AtomicBool,
}

impl Mailbox {
    fn current(&self) -> Option<Frame> {
        *self.latest.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct NativeHaptics {
    mailbox: Arc<Mailbox>,
    worker: std::thread::JoinHandle<()>,
}

impl NativeHaptics {
    pub fn start() -> Option<Self> {
        let mailbox = Arc::new(Mailbox::default());
        let reader = Arc::clone(&mailbox);
        let worker = std::thread::Builder::new()
            .name("native-haptics".into())
            .spawn(move || writer_loop(&reader))
            .ok()?;
        Some(Self { mailbox, worker })
    }

    /// true 只表示已投递，不能据此声称硬件实际震动。零帧同样需要记账。
    pub fn write(&self, left: u16, right: u16) -> bool {
        let mut latest = self
            .mailbox
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(epoch) = OUTPUT.epoch() else {
            return false;
        };
        if self.mailbox.stop.load(Ordering::Acquire) || self.worker.is_finished() {
            return false;
        }
        *latest = Some(Frame {
            epoch,
            left,
            right,
            at: Instant::now(),
        });
        drop(latest);
        self.worker.thread().unpark();
        true
    }

    /// 静态 OnceLock 不会自动析构。仅在永久退出、且仲裁锁已释放后调用。
    pub(crate) fn shutdown(&self) {
        self.mailbox.stop.store(true, Ordering::Release);
        self.worker.thread().unpark();
        let deadline = Instant::now() + Duration::from_millis(350);
        while !self.worker.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for NativeHaptics {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl Frame {
    /// 仲裁层正常每 250 ms 至少刷新一次。上游失联不能让保活无限续震。
    fn levels(self) -> (u16, u16) {
        if self.at.elapsed() >= Duration::from_millis(500) {
            (0, 0)
        } else {
            (self.left, self.right)
        }
    }
}

struct OpenPad {
    kind: NativePad,
    pid: u16,
    device: HidDevice,
    bluetooth: bool,
    seq: u8,
    switch: switch::Session,
    vibration: report::Vibration,
    last_sent: Option<(u16, u16)>,
    last_write: Instant,
}

impl OpenPad {
    fn pulse(&self) -> bool {
        self.kind == NativePad::SteamLegacy
            && report::steam_style(self.pid) == report::SteamStyle::Pulse
    }

    fn due(&self, target: (u16, u16)) -> bool {
        if target == (0, 0) {
            return self.last_sent.is_some_and(|prev| prev != target);
        }
        let elapsed = self.last_write.elapsed().as_millis();
        if self.last_sent == Some(target) {
            return elapsed
                >= match self.kind {
                    NativePad::SteamIbex => 40,
                    NativePad::SteamLegacy if self.pulse() => 32,
                    NativePad::SwitchPro | NativePad::SteamLegacy => 50,
                    _ => 250,
                };
        }
        // 只限非零更新频率；停震永远优先。下一次 tick 取最新请求，不积压。
        self.last_sent.is_none()
            || elapsed
                >= match self.kind {
                    NativePad::SwitchPro => 30,
                    NativePad::SteamLegacy if self.pulse() => 32,
                    _ => 0,
                }
    }

    fn send(&mut self, left: u16, right: u16) -> Result<(), hidapi::HidError> {
        if !self.due((left, right)) {
            return Ok(());
        }
        let (l, r) = (report::xbox_to_byte(left), report::xbox_to_byte(right));
        match self.kind {
            NativePad::DualSense => {
                if self.bluetooth {
                    self.device.write(&report::ds_bluetooth(
                        l,
                        r,
                        self.vibration,
                        true,
                        self.seq,
                    ))?;
                } else {
                    self.device
                        .write(&report::ds_usb(l, r, self.vibration, true))?;
                }
            }
            NativePad::SwitchPro => {
                self.device.write(&report::ns_rumble(l, r, self.seq))?;
            }
            NativePad::SteamLegacy if self.pulse() => {
                for (side, level) in [(true, left), (false, right)] {
                    if let Some(frame) = report::steam_pulse(side, level, self.bluetooth) {
                        self.device.send_feature_report(&frame)?;
                    }
                }
            }
            NativePad::SteamLegacy => {
                self.device
                    .send_feature_report(&report::steam_legacy_rumble(left, right))?;
            }
            NativePad::SteamIbex => {
                self.device.write(&report::steam_ibex_rumble(left, right))?;
            }
            NativePad::None => {}
        }
        self.seq = (self.seq + 1) & 15;
        self.last_sent = Some((left, right));
        self.last_write = Instant::now();
        Ok(())
    }
}

impl Drop for OpenPad {
    fn drop(&mut self) {
        let _ = self.send(0, 0);
        self.switch.release(&self.device);
        ACTIVE_PAD.store(0, Ordering::Relaxed);
    }
}

fn rumble_interface(vid: u16, pid: u16, interface: i32, usage_page: u16, usage: u16) -> bool {
    vid != report::VALVE || steam::interface(pid, interface, usage_page, usage)
}

/// USB 优先；禁用蓝牙时连 feature 查询也不发，以免 DualSense 因此切换输入模式。
fn open_pad(api: &HidApi, active: impl Fn() -> bool) -> Option<OpenPad> {
    use crate::pad_identity::{PadIdentity, detect};
    for bluetooth in [false, true] {
        if bluetooth && !bluetooth_enabled() {
            break;
        }
        for info in api.device_list() {
            let (vid, pid) = (info.vendor_id(), info.product_id());
            let kind = match detect(vid, pid) {
                PadIdentity::DualSense => NativePad::DualSense,
                PadIdentity::SwitchPro => NativePad::SwitchPro,
                PadIdentity::SteamLegacy => NativePad::SteamLegacy,
                PadIdentity::SteamIbex => NativePad::SteamIbex,
                PadIdentity::Unknown => continue,
            };
            let wireless = matches!(info.bus_type(), hidapi::BusType::Bluetooth)
                || (vid == report::VALVE && pid == report::STEAM_CONTROLLER_IBEX_BLE);
            if wireless != bluetooth
                || !rumble_interface(
                    vid,
                    pid,
                    info.interface_number(),
                    info.usage_page(),
                    info.usage(),
                )
            {
                continue;
            }
            if !active() {
                return None;
            }
            let Ok(device) = info.open_device(api) else {
                continue;
            };
            if !active() {
                return None;
            }
            if vid == report::VALVE && !steam::connected(pid, &device) {
                continue;
            }
            let mut feature = [0; 64];
            feature[0] = 0x20;
            let version = if kind == NativePad::DualSense && pid == report::DUALSENSE {
                device
                    .get_feature_report(&mut feature)
                    .ok()
                    .and_then(|n| report::ds_update_version(&feature[..n.min(64)]))
            } else {
                None
            };
            let mut pad = OpenPad {
                kind,
                pid,
                device,
                bluetooth,
                seq: 0,
                switch: switch::Session::default(),
                vibration: report::ds_vibration(pid, version),
                last_sent: None,
                last_write: Instant::now(),
            };
            if kind == NativePad::SwitchPro {
                if !active() || !pad.switch.enable(&pad.device, bluetooth, &active) {
                    continue;
                }
                pad.seq = 1; // 启震命令占用了序号 0
            }
            return Some(pad);
        }
    }
    None
}

fn writer_loop(mail: &Mailbox) {
    let Ok(mut api) = HidApi::new() else { return };
    let mut pad: Option<OpenPad> = None;
    let mut session = OUTPUT.epoch();
    let mut last_scan: Option<Instant> = None;
    let mut last_error_log = Instant::now() - Duration::from_secs(10);
    loop {
        let running = pad
            .as_ref()
            .is_some_and(|p| p.last_sent.is_some_and(|v| v != (0, 0)));
        std::thread::park_timeout(Duration::from_millis(if running { 8 } else { 50 }));
        if mail.stop.load(Ordering::Acquire) {
            break;
        }
        let frame = mail.current();
        if !OUTPUT.allow_tick(&mut session, frame, || {
            pad = None;
            last_scan = None;
        }) {
            continue;
        }
        let Some(request) = frame else { continue };
        let active = || OUTPUT.epoch() == Some(request.epoch) && !mail.stop.load(Ordering::Acquire);
        if pad.is_none() {
            if request.levels() == (0, 0)
                || last_scan.is_some_and(|t| t.elapsed() < Duration::from_secs(2))
            {
                continue;
            }
            last_scan = Some(Instant::now());
            if api.refresh_devices().is_err() {
                continue;
            }
            let Some(device) = open_pad(&api, active) else {
                continue;
            };
            if !active() {
                continue;
            }
            ACTIVE_PAD.store(device.kind as u8, Ordering::Relaxed);
            pad = Some(device);
        }
        // 枚举、读固件或握手期间，可能已经静音、禁用、切换蓝牙或退出。
        let Some(latest) = mail.current() else {
            continue;
        };
        if latest.epoch != request.epoch || !active() {
            continue;
        }
        let (left, right) = latest.levels();
        if let Some(p) = pad.as_mut() {
            if let Err(e) = p.send(left, right) {
                if last_error_log.elapsed() >= Duration::from_secs(10) {
                    last_error_log = Instant::now();
                    crate::vibration::vib_log(&format!("[NATIVE] HID 写失败: {e} (将重扫)"));
                }
                pad = None; // Drop 只释放本会话写过的非零输出
                last_scan = Some(Instant::now());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad_identity::{STEAM_CONTROLLER_IBEX, STEAM_DECK, VALVE};

    #[test]
    fn disable_without_another_frame_releases_once_and_skips_scanning() {
        let gate = OutputGate(AtomicU64::new(0));
        let mut session = gate.epoch();
        let mut pad = Some((16000, 4000));
        gate.set(false);
        // 等待超时且 None 的同一条路径：先停震并关闭，再跳过枚举。
        assert!(!gate.allow_tick(&mut session, None, || {
            assert_eq!(pad.take(), Some((16000, 4000)));
        }));
        assert!(pad.is_none());
        assert!(!gate.allow_tick(&mut session, None, || panic!("不能反复停震")));
        assert!(gate.epoch().is_none());
    }

    #[test]
    fn fast_reenable_rejects_queued_frames_but_keeps_the_first_new_one() {
        let gate = OutputGate(AtomicU64::new(0));
        let mut session = gate.epoch();
        let old = Frame {
            at: Instant::now(),
            left: 1,
            right: 2,
            epoch: session.unwrap(),
        };
        gate.set(true);
        assert!(gate.allow_tick(&mut session, Some(old), || panic!("同值设置不打断输出")));
        gate.set(false);
        gate.set(true); // writer 来不及观察到中间的禁用状态
        let mut resets = 0;
        assert!(!gate.allow_tick(&mut session, Some(old), || resets += 1));
        assert_eq!(resets, 1);
        assert!(!gate.allow_tick(&mut session, Some(old), || panic!("旧帧不应重复重置")));
        let new = Frame {
            epoch: gate.epoch().unwrap(),
            ..old
        };
        assert!(gate.allow_tick(&mut session, Some(new), || panic!("同一代正常写入")));
        gate.set(false);
        assert!(!gate.allow_tick(&mut session, Some(new), || resets += 1));
        gate.set(true);
        let first = Frame {
            epoch: gate.epoch().unwrap(),
            ..old
        };
        assert!(gate.allow_tick(&mut session, Some(first), || resets += 1));
        assert_eq!(resets, 3);
    }

    #[test]
    fn deck_composite_device_skips_keyboard_and_mouse() {
        let deck = |interface, page| rumble_interface(VALVE, STEAM_DECK, interface, page, 0);
        assert!(!deck(0, 1));
        assert!(!deck(1, 1));
        assert!(deck(2, 0xffff));
        assert!(deck(2, 0));
        assert!(!deck(3, 0xffff));
        // Windows 上 MI_ 缺失时 hidapi 可能给出 -1 或 0，只信任厂商用途页。
        for missing in [-1, 0] {
            assert!(deck(missing, 0xff00));
            assert!(!deck(missing, 0));
            assert!(!deck(missing, 1));
        }
    }

    #[test]
    fn deck_filter_does_not_narrow_other_pads() {
        for (vid, pid) in [
            (VALVE, report::STEAM_CONTROLLER_IBEX_BLE),
            (VALVE, STEAM_CONTROLLER_IBEX),
            (0x054c, 0x0ce6),
            (0x057e, 0x2009),
            (0x045e, STEAM_DECK),
        ] {
            assert!(rumble_interface(vid, pid, 0, 1, 5));
        }
    }

    #[test]
    fn deck_feature_prefix_matches_issue_52_probe() {
        assert_eq!(
            report::steam_legacy_rumble(30000, 15000),
            [0, 0xeb, 9, 0, 0, 0, 0x30, 0x75, 0x98, 0x3a, 2, 0]
        );
    }
}
