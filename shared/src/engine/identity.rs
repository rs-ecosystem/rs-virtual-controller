//! Tells real controllers from virtual ones. Converting a virtual controller, ours above all,
//! would feed its output back into itself.

use crate::domain::device_path;

/// What a detected controller is. `hide` names the devices to hide from games once it is converted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Identity {
    /// Read through D-Input or HID.
    Ordinary { hide: Vec<String> },
    /// A real Xbox-style controller. Games already read it, so it is only converted on request.
    XInput { hide: Vec<String> },
    /// An `XInput` device that could not be matched to hardware. It may be virtual, so it is left alone.
    Unknown,
    /// Made by software.
    Virtual,
}

impl Identity {
    #[must_use]
    pub fn hide(&self) -> &[String] {
        match self {
            Self::Ordinary { hide } | Self::XInput { hide } => hide,
            Self::Unknown | Self::Virtual => &[],
        }
    }
    #[must_use]
    pub fn is_convertible(&self) -> bool {
        matches!(self, Self::Ordinary { .. } | Self::XInput { .. })
    }
}

/// What is known about a controller before opening it.
#[derive(Clone, Debug, Default)]
pub struct DeviceInfo {
    pub name: String,
    pub guid: String,
    pub path: Option<String>,
    pub vendor_id: u16,
    pub product_id: u16,
}

pub trait Identify: Send {
    fn identify(&self, device: &DeviceInfo) -> Identity;

    /// The `XInput` player slot, 0 to 3, of an Xbox-style controller.
    fn slot(&self, device: &DeviceInfo) -> Option<u8> {
        device_path::xinput_slot(device.path.as_deref())
    }

    /// What tells this controller from others of its model, and stays the same when it reconnects.
    fn place(&self, device: &DeviceInfo) -> Option<String> {
        device.path.clone()
    }

    /// True if this device is connected, but the system does not let this app open it.
    fn is_denied(&self, _id: &str) -> bool {
        false
    }
}

/// Goes by the device path alone, for systems without a virtual pad driver.
pub struct ByPath;

impl Identify for ByPath {
    fn identify(&self, device: &DeviceInfo) -> Identity {
        let path = device.path.as_deref();
        if device_path::is_xinput(path) {
            Identity::Unknown
        } else {
            Identity::Ordinary {
                hide: device_path::instance_id(path).into_iter().collect(),
            }
        }
    }
}
