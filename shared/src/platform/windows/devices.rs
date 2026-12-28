//! Matches controllers to Windows devices: which are virtual, and what has to be hidden.

use windows_devices::{devices_in_slot, hid_halves, is_denied, is_virtual};

use crate::domain::device_path;
use crate::engine::identity::{DeviceInfo, Identify, Identity};

pub struct WindowsDevices;

impl Identify for WindowsDevices {
    fn identify(&self, device: &DeviceInfo) -> Identity {
        let path = device.path.as_deref();
        if let Some(slot) = device_path::xinput_slot(path) {
            return identify_slot(slot);
        }
        let Some(id) = device_path::instance_id(path) else {
            // Not a HID path, so there is nothing to hide, and nothing says that it is virtual.
            return if device_path::is_xinput(path) {
                Identity::Unknown
            } else {
                Identity::Ordinary { hide: Vec::new() }
            };
        };
        if is_virtual(&id) {
            Identity::Virtual
        } else if device_path::is_xinput(path) {
            Identity::Unknown
        } else {
            Identity::Ordinary { hide: vec![id] }
        }
    }

    fn is_denied(&self, id: &str) -> bool {
        is_denied(id)
    }
}

fn identify_slot(slot: u8) -> Identity {
    // Two devices claiming one slot means the answer cannot be trusted yet.
    let [id] = &devices_in_slot(slot)[..] else {
        return Identity::Unknown;
    };
    if is_virtual(id) {
        return Identity::Virtual;
    }
    // Both halves are hidden.
    Identity::XInput {
        hide: std::iter::once(id.clone()).chain(hid_halves(id)).collect(),
    }
}
