//! How a controller reaches the computer.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Connection {
    #[default]
    Unknown,
    Usb,
    Bluetooth,
    /// Through a receiver of its own, plugged into the computer.
    Receiver,
}

/// Bluetooth's human interface services, which Windows puts in the path: classic and low energy.
const BLUETOOTH: [&str; 3] = ["{00001124-", "{00001812-", "BTHENUM"];
/// Microsoft's receivers for Xbox 360 and Xbox One controllers.
const RECEIVERS: [&str; 5] = [
    "VID_045E&PID_0291",
    "VID_045E&PID_02A9",
    "VID_045E&PID_0719",
    "VID_045E&PID_02E6",
    "VID_045E&PID_02FE",
];

/// `places` are the device's path and the Windows devices behind it. `guid` starts with the bus that
/// SDL saw, and `wireless` is what the controller says about itself.
#[must_use]
pub fn connection(places: &[&str], guid: &str, wireless: Option<bool>) -> Connection {
    let named = |marks: &[&str]| {
        places
            .iter()
            .any(|p| marks.iter().any(|m| p.to_ascii_uppercase().contains(m)))
    };
    if named(&BLUETOOTH) || guid.starts_with("0500") {
        Connection::Bluetooth
    } else if named(&RECEIVERS) || wireless == Some(true) {
        Connection::Receiver
    } else if guid.starts_with("0300") || wireless == Some(false) || named(&["USB"]) {
        Connection::Usb
    } else {
        Connection::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bluetooth_is_recognised_even_if_the_bus_says_usb() {
        // D-Input reports every controller as USB; only the path tells.
        let path = r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&09cc#8&1#{x}";
        assert_eq!(connection(&[path], "03000000", None), Connection::Bluetooth);
        let low_energy = r"HID\{00001812-0000-1000-8000-00805F9B34FB}&DEV_VID&02045E\9&1&0&0000";
        assert_eq!(
            connection(&[low_energy], "03000000", Some(true)),
            Connection::Bluetooth
        );
        assert_eq!(
            connection(&["DevSrvsID:1"], "05008fe54c05", None),
            Connection::Bluetooth
        );
    }

    #[test]
    fn cables_and_receivers_are_told_apart() {
        let cable = r"USB\VID_045E&PID_028E\1&2";
        assert_eq!(
            connection(&["XInput#0", cable], "03000000", Some(false)),
            Connection::Usb
        );
        let receiver = r"USB\VID_045E&PID_0291\1&2";
        assert_eq!(
            connection(&["XInput#0", receiver], "03000000", None),
            Connection::Receiver
        );
        // A dongle looks like USB, but the controller knows better.
        assert_eq!(
            connection(&[], "03000000", Some(true)),
            Connection::Receiver
        );
        assert_eq!(connection(&[], "ff00", None), Connection::Unknown);
    }
}
