//! Gamepads as macOS knows them, through `macos/hid.c`.

use std::ffi::{CStr, CString, c_char};
use std::sync::{Mutex, PoisonError};

use super::ojd;
use crate::domain::problem::Problem;
use crate::engine::hider::HidHideSession;
use crate::engine::identity::{DeviceInfo, Identify, Identity};

#[link(name = "RsHid")]
unsafe extern "C" {
    fn rs_hid_set_exclusive(id: u64, on: bool) -> bool;
    fn rs_hid_next_plain(vendor: u16, product: u16) -> u64;
    fn rs_hid_property(id: u64, key: *const c_char, out: *mut c_char, size: usize) -> bool;
}

/// How SDL writes the system's number of a device.
const PREFIX: &str = "DevSrvsID:";
/// The app keeps seeing what it hides; this only has to be the same text everywhere.
pub const THIS_APP: &str = "this app";

/// SDL knows the device of some gamepads only.
#[must_use]
pub fn path_of(known: Option<String>, vendor: u16, product: u16) -> Option<String> {
    known.or_else(|| {
        // SAFETY: takes and returns numbers.
        let id = unsafe { rs_hid_next_plain(vendor, product) };
        (id != 0).then(|| format!("{PREFIX}{id}"))
    })
}

fn number(path: Option<&str>) -> Option<u64> {
    path?.strip_prefix(PREFIX)?.parse().ok()
}

pub(super) fn property(id: u64, key: &str) -> Option<String> {
    let key = CString::new(key).ok()?;
    let mut buffer = [0 as c_char; 256];
    // SAFETY: the key is null-terminated, and the result is written within the length given.
    unsafe {
        rs_hid_property(id, key.as_ptr(), buffer.as_mut_ptr(), buffer.len()).then(|| {
            CStr::from_ptr(buffer.as_ptr())
                .to_string_lossy()
                .into_owned()
        })
    }
}

pub struct MacDevices;

impl Identify for MacDevices {
    fn identify(&self, device: &DeviceInfo) -> Identity {
        let Some(id) = number(device.path.as_deref()) else {
            return Identity::Ordinary { hide: Vec::new() };
        };
        if ojd::is_ours(id, device.vendor_id, device.product_id) {
            Identity::Virtual
        } else {
            Identity::Ordinary {
                hide: vec![id.to_string()],
            }
        }
    }

    /// The system gives a gamepad another number each time it connects.
    fn place(&self, device: &DeviceInfo) -> Option<String> {
        let id = number(device.path.as_deref())?;
        ["SerialNumber", "PhysicalDeviceUniqueID", "LocationID"]
            .iter()
            .find_map(|key| property(id, key))
    }
}

static HIDDEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Plays the part of `HidHide`: what is on its list is open to this app alone.
pub struct Exclusive;

impl HidHideSession for Exclusive {
    fn applications_inverted(&self) -> Result<bool, Problem> {
        Ok(false)
    }
    fn active(&self) -> Result<bool, Problem> {
        Ok(true)
    }
    fn set_active(&mut self, _: bool) -> Result<(), Problem> {
        Ok(())
    }
    fn applications(&self) -> Result<Vec<String>, Problem> {
        Ok(vec![THIS_APP.into()])
    }
    fn set_applications(&mut self, _: &[String]) -> Result<(), Problem> {
        Ok(())
    }
    fn hidden(&self) -> Result<Vec<String>, Problem> {
        Ok(HIDDEN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }
    fn set_hidden(&mut self, list: &[String]) -> Result<(), Problem> {
        let mut now = HIDDEN.lock().unwrap_or_else(PoisonError::into_inner);
        let set = |id: &String, on| {
            // SAFETY: takes a number and a flag.
            id.parse()
                .is_ok_and(|id| unsafe { rs_hid_set_exclusive(id, on) })
        };
        for id in now.iter().filter(|id| !list.contains(id)) {
            set(id, false);
        }
        let refused = list
            .iter()
            .filter(|id| !now.contains(id))
            .find(|id| !set(id, true));
        if refused.is_some() {
            now.retain(|id| list.contains(id));
            return Err(Problem::InUse);
        }
        *now = list.to_vec();
        Ok(())
    }
}
