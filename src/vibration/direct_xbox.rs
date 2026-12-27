use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_IDW, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows::Win32::Devices::HumanInterfaceDevice::GUID_DEVINTERFACE_HID;
use windows::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROP_TYPE_STRING};
use windows::Win32::UI::Input::XboxController::{XINPUT_STATE, XUSER_MAX_COUNT};
use windows::core::{GUID, PCWSTR};

use crate::ui_api::TriggerConnection;

// The XInput interface accepts four-motor reports through WriteFile (see X1nput).
const XUSB_INTERFACE: GUID = GUID::from_u128(0xec87f1e3_c13b_4100_b5f7_8b84d54260cb);
const BLE_HID_SERVICE: &str = "{00001812-0000-1000-8000-00805f9b34fb}";
const MOTOR_BITS: [u8; 4] = [0x02, 0x01, 0x08, 0x04];
const MOTOR_REFRESH: Duration = Duration::from_millis(100);

pub(super) struct DirectXbox {
    writer: File,
    xinput_slot: u32,
    pub(super) connection: TriggerConnection,
    levels: [u16; 4],
    last_write: Instant,
}

impl DirectXbox {
    pub(super) fn open() -> Option<Self> {
        // Correlate the report interface with XInput only when there is one active slot.
        let mut slots = (0..XUSER_MAX_COUNT).filter(|slot| read_triggers(*slot).is_some());
        let xinput_slot = slots.next()?;
        if slots.next().is_some() {
            return None;
        }

        let usb = interfaces(&XUSB_INTERFACE).into_iter().filter(|path| is_physical_usb_xbox(path));
        let (connection, path) = match unique(usb) {
            Ok(Some(path)) => (TriggerConnection::Usb, path),
            Ok(None) => (
                TriggerConnection::Bluetooth,
                unique(interfaces(&GUID_DEVINTERFACE_HID).into_iter()
                    .filter(|path| is_xbox_ble_path(path))).ok()??,
            ),
            Err(()) => return None,
        };

        let usb = connection == TriggerConnection::Usb;
        let mut writer = OpenOptions::new().read(usb).write(true).share_mode(3).open(path).ok()?;
        if usb {
            // Reject driver interfaces that don't accept direct motor reports.
            writer.write_all(&[0x03, 0x0f, 0, 0, 0, 0, 25, 0, 0]).ok()?;
        }
        Some(Self { writer, xinput_slot, connection, levels: [0; 4], last_write: Instant::now() })
    }
    pub(super) fn trigger_positions(&self) -> Option<[f64; 2]> {
        read_triggers(self.xinput_slot)
    }

    pub(super) fn write(&mut self, levels: [u16; 4]) -> io::Result<()> {
        let refresh = self.last_write.elapsed() >= MOTOR_REFRESH;
        if let Some(report) = rumble_report(self.levels, levels, refresh) {
            self.writer.write_all(&report)?;
            self.levels = levels;
            self.last_write = Instant::now();
        }
        Ok(())
    }
}

impl Drop for DirectXbox {
    fn drop(&mut self) {
        let _ = self.write([0; 4]);
    }
}

fn unique<T>(mut items: impl Iterator<Item = T>) -> Result<Option<T>, ()> {
    let first = items.next();
    if items.next().is_some() { Err(()) } else { Ok(first) }
}

fn interfaces(class: &GUID) -> Vec<String> {
    let mut len = 0;
    let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    if unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, class, PCWSTR::null(), flags) } != CR_SUCCESS {
        return Vec::new();
    }
    let mut list = vec![0; len as usize];
    if unsafe { CM_Get_Device_Interface_ListW(class, PCWSTR::null(), &mut list, flags) } != CR_SUCCESS {
        return Vec::new();
    }
    list.split(|&ch| ch == 0).filter(|path| !path.is_empty()).map(String::from_utf16_lossy).collect()
}

fn is_physical_usb_xbox(path: &str) -> bool {
    let path: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut id = [0u16; 256];
    let mut bytes = std::mem::size_of_val(&id) as u32;
    let mut kind = Default::default();
    let status = unsafe {
        CM_Get_Device_Interface_PropertyW(
            PCWSTR(path.as_ptr()), &DEVPKEY_Device_InstanceId, &mut kind,
            Some(id.as_mut_ptr().cast()), &mut bytes, 0,
        )
    };
    if status != CR_SUCCESS || kind != DEVPROP_TYPE_STRING {
        return false;
    }

    let mut node = 0;
    if unsafe { CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
        return false;
    }
    loop {
        if unsafe { CM_Get_Device_IDW(node, &mut id, 0) } != CR_SUCCESS {
            return false;
        }
        let end = id.iter().position(|&ch| ch == 0).unwrap_or(id.len());
        if is_usb_xbox_id(&String::from_utf16_lossy(&id[..end])) {
            return true;
        }
        let mut parent = 0;
        if unsafe { CM_Get_Parent(&mut parent, node, 0) } != CR_SUCCESS {
            return false;
        }
        node = parent;
    }
}

fn is_usb_xbox_id(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    let Some(hardware) = id.strip_prefix(r"usb\vid_045e&pid_") else { return false };
    let product = hardware.split(['\\', '&']).next().unwrap_or_default();
    // Original Xbox One, One S, Elite and Elite 2, and Series X|S.
    matches!(product, "02d1" | "02dd" | "02e3" | "02ea" | "0b00" | "0b12")
}

fn is_xbox_ble_path(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.contains(BLE_HID_SERVICE)
        && ["0b13", "0b05", "0b22", "0b20", "02fd"]
            .iter()
            .any(|pid| path.contains(&format!("vid_045e&pid_{pid}&")))
}

fn read_triggers(slot: u32) -> Option<[f64; 2]> {
    let mut state = XINPUT_STATE::default();
    if unsafe { crate::xinput::xinput_get_state(slot, &mut state) } != 0 {
        return None;
    }
    Some([state.Gamepad.bLeftTrigger, state.Gamepad.bRightTrigger].map(|value| f64::from(value) / 255.0))
}


fn rumble_report(previous: [u16; 4], levels: [u16; 4], refresh: bool) -> Option<[u8; 9]> {
    let encode = |level: u16| {
        ((u32::from(level) * 100 + u32::from(u16::MAX) / 2) / u32::from(u16::MAX)) as u8
    };
    let previous = previous.map(encode);
    let levels = levels.map(encode);
    let mut mask = 0;
    for (index, bit) in MOTOR_BITS.into_iter().enumerate() {
        if (levels[index] != previous[index]) || (refresh && levels[index] != 0) {
            mask |= bit;
        }
    }
    if mask == 0 {
        return None;
    }
    let [left, right, lt, rt] = levels;
    // A short hardware timeout also stops the motors after RF loss or process termination.
    Some([0x03, mask, lt, rt, left, right, 25, 0, 0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_selection_requires_a_real_supported_usb_ancestor() {
        assert!(is_usb_xbox_id(r"USB\VID_045E&PID_0B12\series-pad"));
        assert!(is_usb_xbox_id(r"USB\VID_045E&PID_0B00\elite-pad"));
        assert!(!is_usb_xbox_id(r"HID\VID_045E&PID_02FF&IG_00\generic-xinput-child"));
        assert!(!is_usb_xbox_id(r"USB\VID_045E&PID_028E\xbox-360"));
        assert!(!is_usb_xbox_id(r"BTHLEDEVICE\VID_045E&PID_0B12\wireless"));
        assert!(unique([1, 2].into_iter()).is_err());
        assert!(is_xbox_ble_path(&format!("{BLE_HID_SERVICE}#vid_045e&pid_0b13&")));
        assert!(!is_xbox_ble_path(&format!("{BLE_HID_SERVICE}#vid_045e&pid_0b21&")));
    }

    #[test]
    #[ignore = "requires one physical Xbox controller connected over USB"]
    fn usb_xbox_driver_accepts_direct_output() {
        let pad = DirectXbox::open().expect("no usable Xbox output route");
        assert_eq!(pad.connection, TriggerConnection::Usb);
        assert!(pad.trigger_positions().is_some());
    }

    #[test]
    fn bluetooth_reports_update_only_the_active_or_released_motors() {
        let lt = 13_107;
        let rt = 32_768;
        assert_eq!(rumble_report([0; 4], [0, 0, lt, rt], false), Some([3, 12, 20, 50, 0, 0, 25, 0, 0]));
        assert_eq!(rumble_report([0, 0, lt, rt], [0, 0, 0, rt], false).unwrap()[1], 8);
        assert_eq!(rumble_report([0, 0, 0, rt], [0, 0, 0, rt], true).unwrap()[1], 4);
        assert_eq!(rumble_report([0; 4], [0; 4], true), None);
        assert_eq!(rumble_report([0; 4], [lt, rt, 0, 0], false).unwrap()[1], 3);
        assert_eq!(rumble_report([0, 0, lt, rt], [0, 0, lt + 1, rt], false), None);
    }

    #[test]
    #[ignore = "requires a paired Xbox Bluetooth controller"]
    fn opens_real_xbox_bluetooth_interface() {
        let pad = DirectXbox::open().expect("expected an Xbox Bluetooth controller");
        let positions = pad.trigger_positions().expect("read request must be accepted");
        assert!(positions.into_iter().all(|v| (0.0..=1.0).contains(&v)));
    }
}
