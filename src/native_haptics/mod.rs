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
//! Steam: 内核 hid-steam.c 协议 (feature 0xEB / output 0x80), 尽力而为;
//!   Windows 上 Steam 客户端会独占 HID, 打不开就静默降级。
//! 参考: LionSpacer/horizon (MIT) 的 horizon-dualsense, dekuNukem NS 逆向笔记, Linux hid-steam.c。

pub mod report;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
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

/// 一次原子读取同时取得开关与代次：偶数启用，奇数禁用。快速关→开也能隔离旧队列。
struct OutputGate(AtomicU64);

impl OutputGate {
    fn epoch(&self) -> Option<u64> {
        let n = self.0.load(Ordering::Acquire);
        (n & 1 == 0).then_some(n)
    }

    fn set(&self, on: bool) {
        let _ = self.0.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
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
    BLUETOOTH.store(on, Ordering::Relaxed);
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

    /// 提交一帧 Xbox 左右强度；不等待 HID 写入，禁用或通道关闭时静默丢弃。
    pub fn write(&self, left: u16, right: u16) {
        let Some(epoch) = OUTPUT.epoch() else { return };
        if let Some(tx) = &self.tx {
            let _ = tx.send(Frame { epoch, left, right });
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
        // 不干扰本会话从未写过的设备；已归零时 send 内部也会去重。
        if self.last_sent.is_some() {
            let _ = self.send(0, 0);
        }
    }
}

/// #52 (kamjin3086): Deck 28DE:1205 的 USB 接口 2 才承载 0xEB；同 VID/PID
/// 的键鼠接口也能打开。hidapi windows-native 读不到 MI_ 时可能返回 -1/0。
fn rumble_interface(vid: u16, pid: u16, interface: i32, usage_page: u16) -> bool {
    (vid, pid) != (report::VALVE, report::STEAM_DECK)
        || interface == 2
        || (matches!(interface, -1 | 0) && usage_page >= 0xff00)
}

/// 枚举并打开一台原生手柄。蓝牙需开关打开。
fn open_pad(api: &HidApi) -> Option<OpenPad> {
    let bt_allowed = bluetooth_enabled();
    let mut bt_candidate: Option<(hidapi::DeviceInfo, NativePad)> = None;

    for info in api.device_list() {
        let vid = info.vendor_id();
        let pid = info.product_id();
        if !rumble_interface(vid, pid, info.interface_number(), info.usage_page()) {
            continue;
        }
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
    let mut session = OUTPUT.epoch();
    let mut last_scan: Option<Instant> = None;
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

        if !OUTPUT.allow_tick(&mut session, frame, || {
            ACTIVE_PAD.store(0, Ordering::Relaxed);
            if let Some(mut old) = pad.take() {
                old.release();
            }
            last_scan = None; // 重开不用等上一次的 5s 冷却
        }) {
            continue;
        }

        // 空闲时按 5s 间隔重试；枚举失败不使用旧设备列表。
        if pad.is_none() && last_scan.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
            last_scan = Some(Instant::now());
            if api.refresh_devices().is_err() {
                continue;
            }
            let candidate = open_pad(&api);
            if OUTPUT.epoch() != session || stop.load(Ordering::Relaxed) {
                continue;
            }
            pad = candidate;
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
        // 枚举/打开可能阻塞；发出前再次检查，不能把旧帧发给刚打开的设备。
        if OUTPUT.epoch() != Some(frame.epoch) || stop.load(Ordering::Relaxed) {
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
                // 上次输出还在震动时尽力停一次；拔出则丢弃句柄，不重放失败帧。
                p.release();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad_identity::{STEAM_CONTROLLER, STEAM_CONTROLLER_IBEX, STEAM_DECK, VALVE};

    #[test]
    fn disable_without_another_frame_releases_once_and_skips_scanning() {
        let gate = OutputGate(AtomicU64::new(0));
        let mut session = gate.epoch();
        let mut pad = Some((16000, 4000));
        gate.set(false);
        // recv_timeout 返回 None 的同一条路径：先停震并关闭，再跳过枚举。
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
        let old = Frame { left: 1, right: 2, epoch: session.unwrap() };
        gate.set(true);
        assert!(gate.allow_tick(&mut session, Some(old), || panic!("同值设置不打断输出")));
        gate.set(false);
        gate.set(true); // writer 来不及观察到中间的禁用状态
        let mut resets = 0;
        assert!(!gate.allow_tick(&mut session, Some(old), || resets += 1));
        assert_eq!(resets, 1);
        assert!(!gate.allow_tick(&mut session, Some(old), || panic!("旧帧不应重复重置")));
        let new = Frame { epoch: gate.epoch().unwrap(), ..old };
        assert!(gate.allow_tick(&mut session, Some(new), || panic!("同一代正常写入")));
        gate.set(false);
        assert!(!gate.allow_tick(&mut session, Some(new), || resets += 1));
        gate.set(true);
        let first = Frame { epoch: gate.epoch().unwrap(), ..old };
        assert!(gate.allow_tick(&mut session, Some(first), || resets += 1));
        assert_eq!(resets, 3);
    }

    #[test]
    fn deck_composite_device_skips_keyboard_and_mouse() {
        let deck = |interface, page| rumble_interface(VALVE, STEAM_DECK, interface, page);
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
            (VALVE, STEAM_CONTROLLER),
            (VALVE, STEAM_CONTROLLER_IBEX),
            (0x054c, 0x0ce6),
            (0x057e, 0x2009),
            (0x045e, STEAM_DECK),
        ] {
            assert!(rumble_interface(vid, pid, 0, 1));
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
