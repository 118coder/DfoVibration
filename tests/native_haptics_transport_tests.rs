//! 用内存 HID 跑生产 writer，不打开真实 USB / 蓝牙设备。所有使用全局模拟器的情景串行。
#![allow(dead_code, unused_imports)]
extern crate self as hidapi;
use sorahk::pad_identity;
#[path = "../src/native_haptics/mod.rs"]
mod native_haptics;
mod vibration {
    pub fn vib_log(_: &str) {}
}

use native_haptics::NativeHaptics;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub type HidError = &'static str;
pub enum BusType {
    Usb,
    Bluetooth,
}
#[derive(Clone, Copy)]
pub struct Device(u16, u16, i32);
pub struct HidDevice(Device);
pub struct HidApi(Vec<Device>);
#[derive(Default)]
struct Wire {
    devices: Vec<Device>,
    nack: bool,
    scans: usize,
    writes: Vec<(i32, Vec<u8>)>,
}
static WIRE: std::sync::LazyLock<Mutex<Wire>> = std::sync::LazyLock::new(Default::default);

impl HidApi {
    fn new() -> Result<Self, HidError> {
        Ok(Self(vec![]))
    }
    fn refresh_devices(&mut self) -> Result<(), HidError> {
        let mut wire = WIRE.lock().unwrap();
        wire.scans += 1;
        self.0 = wire.devices.clone();
        Ok(())
    }
    fn device_list(&self) -> impl Iterator<Item = &Device> {
        self.0.iter()
    }
}
impl Device {
    fn vendor_id(self) -> u16 {
        self.0
    }
    fn product_id(self) -> u16 {
        self.1
    }
    fn interface_number(self) -> i32 {
        self.2
    }
    fn usage_page(self) -> u16 {
        1
    }
    fn usage(self) -> u16 {
        5
    }
    fn bus_type(self) -> BusType {
        if self.2 < 0 {
            BusType::Bluetooth
        } else {
            BusType::Usb
        }
    }
    fn open_device(self, _: &HidApi) -> Result<HidDevice, HidError> {
        Ok(HidDevice(self))
    }
}
impl HidDevice {
    fn write(&self, data: &[u8]) -> Result<usize, HidError> {
        WIRE.lock()
            .unwrap()
            .writes
            .push((self.0.interface_number(), data.to_vec()));
        Ok(data.len())
    }
    fn read_timeout(&self, data: &mut [u8], _: i32) -> Result<usize, HidError> {
        let w = WIRE.lock().unwrap();
        match w.writes.last().map(|v| v.1.as_slice()) {
            Some([0x80, 2]) => {
                data[..2].copy_from_slice(&[0x81, 2]);
                Ok(2)
            }
            Some([1, ..]) => {
                data[0] = 0x21;
                data[13] = if w.nack { 0 } else { 0x80 };
                data[14] = 0x48;
                Ok(15)
            }
            _ => Err("unexpected read"),
        }
    }
    fn send_feature_report(&self, data: &[u8]) -> Result<(), HidError> {
        self.write(data).map(|_| ())
    }
    fn get_feature_report(&self, data: &mut [u8]) -> Result<usize, HidError> {
        match data[0] {
            0x20 => {
                data[44..46].copy_from_slice(&[0x24, 2]);
                Ok(64)
            }
            2 => {
                data[1..4].copy_from_slice(&[
                    0xb4,
                    1,
                    if self.0.interface_number() == 4 { 2 } else { 1 },
                ]);
                Ok(4)
            }
            _ => Err("unexpected feature"),
        }
    }
}

fn start(devices: Vec<Device>, nack: bool) -> NativeHaptics {
    *WIRE.lock().unwrap() = Wire {
        devices,
        nack,
        ..Default::default()
    };
    native_haptics::set_enabled(true);
    let h = NativeHaptics::start().unwrap();
    assert!(h.write(u16::MAX, 0));
    h
}
fn wait_for(prefix: &[u8]) {
    let start = Instant::now();
    while !WIRE
        .lock()
        .unwrap()
        .writes
        .iter()
        .any(|(_, b)| b.starts_with(prefix))
    {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "missing HID prefix {prefix:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn frames() -> Vec<(i32, Vec<u8>)> {
    WIRE.lock().unwrap().writes.clone()
}

#[test]
fn production_transports_handshake_select_and_release() {
    let switch = Device(0x057e, 0x2009, 0);
    let sony_bt = Device(0x054c, 0x0ce6, -1);

    // 全新进程，无需先调用蓝牙开关即可输出，退出时归零。
    assert!(native_haptics::bluetooth_enabled());
    let h = start(vec![sony_bt], false);
    wait_for(&[0x31, 0, 0x10, 2, 64, 0, 255]);
    drop(h);
    assert_eq!(&frames().last().unwrap().1[3..7], &[0, 64, 0, 0]);

    // 蓝牙先枚举到也只写同型号的 USB 接口，不能重复震动。
    let sony_usb = Device(0x054c, 0x0ce6, 0);
    let h = start(vec![sony_bt, sony_usb], false);
    wait_for(&[0x02, 2, 64, 0, 255]);
    drop(h);
    assert!(frames().iter().all(|(mi, b)| *mi == 0 && b[0] == 0x02));

    // USB 设备拒绝启震：在同一轮扫描内自动尝试蓝牙。
    let h = start(vec![sony_bt, switch], true);
    wait_for(&[0x31, 0, 0x10, 2, 64, 0, 255]);
    drop(h);
    assert_eq!(frames()[0].1, [0x80, 2]);
    assert_eq!(WIRE.lock().unwrap().scans, 1);

    let h = start(vec![sony_bt, switch], false);
    wait_for(&[16, 1, 0, 1, 64, 114, 0, 1, 64, 64]);
    h.shutdown();
    assert!(!h.write(1, 1));
    let writes = frames();
    assert_eq!(writes[0].1, [0x80, 2]);
    assert_eq!(writes[1].1, [0x80, 4]);
    assert_eq!(
        &writes[2].1[..12],
        &[1, 0, 0, 1, 64, 64, 0, 1, 64, 64, 0x48, 1]
    );
    assert_eq!(
        &writes[writes.len() - 2].1[2..10],
        &[0, 1, 64, 64, 0, 1, 64, 64]
    );
    assert_eq!(writes.last().unwrap().1, [0x80, 5]);
    drop(h);

    let h = start(vec![switch], true);
    wait_for(&[0x80, 5]);
    drop(h);
    assert!(frames().iter().all(|(_, b)| b[0] != 16));

    // 保留底层蓝牙开关的回归覆盖：同一 writer 能停震、重新启用，不依赖界面。
    for device in [sony_bt, Device(0x054c, 0x0df2, -1)] {
        *WIRE.lock().unwrap() = Wire { devices: vec![device], ..Default::default() };
        native_haptics::set_bluetooth(false);
        let h = NativeHaptics::start().unwrap();
        assert!(h.write(u16::MAX, 0));
        let started = Instant::now();
        while WIRE.lock().unwrap().scans == 0 {
            assert!(started.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(frames().is_empty());
        assert_eq!(native_haptics::active_pad(), native_haptics::NativePad::None);
        native_haptics::set_bluetooth(true);
        assert!(h.write(u16::MAX, 0));
        wait_for(&[0x31, 0, 0x10, 2, 64, 0, 255]);
        native_haptics::set_bluetooth(false);
        wait_for(&[0x31, 16, 0x10, 0, 64, 0, 0]);
        native_haptics::set_bluetooth(true);
        assert!(h.write(0, u16::MAX));
        wait_for(&[0x31, 0, 0x10, 2, 64, 255, 0]);
        drop(h);
        let writes = frames();
        for (_, report) in &writes {
            assert_eq!(report.len(), 78);
            assert_eq!(report[74..], native_haptics::report::bt_crc(&report[..74]).to_le_bytes());
        }
        assert_eq!(&writes.last().unwrap().1[3..7], &[0, 64, 0, 0]);
    }

    let h = start((2..=5).map(|i| Device(0x28de, 0x1304, i)).collect(), false);
    wait_for(&[0x80, 0, 0, 0, 255, 255]);
    drop(h);
    let writes = frames();
    assert!(
        writes
            .iter()
            .filter(|(_, b)| b[0] == 0x80)
            .all(|(mi, _)| *mi == 4)
    );
    assert_eq!(writes.last().unwrap().1, [128, 0, 0, 0, 0, 0, 2, 0, 0, 0]);
}
