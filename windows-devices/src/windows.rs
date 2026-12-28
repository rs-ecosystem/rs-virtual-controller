//! Matches controllers to Windows devices, and replugs them.
//!
//! `XInput` only gives a player slot. The driver behind it tells the slot of each device through its
//! LED state, the same way `XInput` itself assigns players (see `IOCTL_XUSB_GET_LED_STATE` in
//! nefarius/XInputHooker and `XInputSlotResolver` in nefarius/DsHidMini).

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_DISABLE_ABSOLUTE, CM_DISABLE_UI_NOT_OK, CM_Disable_DevNode, CM_Enable_DevNode,
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_DevNode_PropertyW, CM_Get_Device_IDW,
    CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW,
    CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW,
    CR_SUCCESS,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_HardwareIds, DEVPKEY_Device_InstanceId, DEVPKEY_Device_Service,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, DEVPROPKEY, ERROR_ACCESS_DENIED, GENERIC_READ, GENERIC_WRITE, GetLastError,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::core::GUID;

use super::Hold;

const XUSB_INTERFACE: GUID = GUID::from_u128(0xEC87F1E3_C13B_4100_B5F7_8B84D54260CB);
const HID_INTERFACE: GUID = GUID::from_u128(0x4D1E55B2_F16F_11CF_88CB_001111000030);
const IOCTL_XUSB_GET_LED_STATE: u32 = 0x8000_E008;
/// The driver that creates virtual controllers, ours and those of other programs.
const VIRTUAL_BUS: &str = "ViGEmBus";
/// From a controller up to its bus there are two or three steps; the limit only stops a runaway walk.
const MAX_ANCESTORS: usize = 8;
/// Joysticks and gamepads, as Windows names their HID usage.
const GAME_USAGES: [&str; 2] = ["HID_DEVICE_UP:0001_U:0004", "HID_DEVICE_UP:0001_U:0005"];

const NOTICED: Duration = Duration::from_millis(700);
const SLOT_PATIENCE: Duration = Duration::from_secs(5);

/// The real or virtual controllers in this player slot.
#[must_use]
pub fn devices_in_slot(slot: u8) -> Vec<String> {
    interfaces(&XUSB_INTERFACE)
        .into_iter()
        .filter(|path| player_slot(path) == Some(slot))
        .filter_map(|path| instance_of(&path))
        .collect()
}

/// D-Input reads an Xbox-style controller through its HID half, which is a device of its own.
#[must_use]
pub fn hid_halves(xusb_id: &str) -> Vec<String> {
    interfaces(&HID_INTERFACE)
        .into_iter()
        .filter_map(|path| instance_of(&path))
        .filter(|hid| hid.to_ascii_uppercase().contains("IG_"))
        .filter(|hid| !hid.eq_ignore_ascii_case(xusb_id))
        .filter(|hid| ancestors(hid).any(|(parent, _)| parent.eq_ignore_ascii_case(xusb_id)))
        .collect()
}

/// True if the device is connected but this program is refused even a look at it, as `HidHide` does
/// to programs it does not let through. Another program using the device gives a different error.
#[must_use]
pub fn is_denied(instance_id: &str) -> bool {
    [&HID_INTERFACE, &XUSB_INTERFACE]
        .into_iter()
        .flat_map(interfaces)
        .filter(|path| instance_of(path).is_some_and(|id| id.eq_ignore_ascii_case(instance_id)))
        .any(|path| {
            let path = wide(&path);
            // SAFETY: the path is null-terminated, and a handle is closed once.
            unsafe {
                let device = CreateFileW(
                    path.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    null_mut(),
                );
                if device == INVALID_HANDLE_VALUE {
                    return GetLastError() == ERROR_ACCESS_DENIED;
                }
                CloseHandle(device);
            }
            false
        })
}

/// A connected game controller that is hardware, as opposed to any other device.
#[must_use]
pub fn is_real_controller(instance_id: &str) -> bool {
    let is_xusb = || {
        interfaces(&XUSB_INTERFACE)
            .iter()
            .filter_map(|path| instance_of(path))
            .any(|id| id.eq_ignore_ascii_case(instance_id))
    };
    let is_game_hid = || {
        locate(instance_id).is_some_and(|node| {
            let ids = property(node, DEVPKEY_Device_HardwareIds);
            ids.iter()
                .any(|id| GAME_USAGES.iter().any(|u| id.eq_ignore_ascii_case(u)))
        })
    };
    (is_xusb() || is_game_hid()) && !is_virtual(instance_id)
}

/// Disconnects controllers in software and connects them again. Needs administrator rights.
///
/// The change does not outlast a restart of the PC, so a controller cannot get lost for good.
pub fn replug(instance_ids: &[String], hold: Hold) {
    let real: Vec<&String> = instance_ids
        .iter()
        .filter(|id| is_real_controller(id))
        .collect();
    // A part goes away together with the device above it.
    let listed = |parent: &str| real.iter().any(|id| id.eq_ignore_ascii_case(parent));
    let tops: Vec<&String> = real
        .iter()
        .copied()
        .filter(|id| !ancestors(id).any(|(parent, _)| listed(&parent)))
        .collect();
    let slots: Vec<u8> = (0..4)
        .filter(|slot| {
            devices_in_slot(*slot)
                .iter()
                .any(|id| tops.iter().any(|t| t.eq_ignore_ascii_case(id)))
        })
        .collect();

    let gone: Vec<u32> = tops
        .iter()
        .filter_map(|id| locate(id))
        // SAFETY: the node was just found; the call takes no pointers.
        .filter(|node| unsafe { CM_Disable_DevNode(*node, CM_DISABLE_ABSOLUTE | CM_DISABLE_UI_NOT_OK) } == CR_SUCCESS)
        .collect();
    if gone.is_empty() {
        return;
    }
    std::thread::sleep(NOTICED);
    if hold == Hold::UntilSlotTaken {
        let deadline = Instant::now() + SLOT_PATIENCE;
        let taken = |slot: &u8| devices_in_slot(*slot).iter().any(|id| is_virtual(id));
        while !slots.iter().all(taken) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    for node in gone {
        for _ in 0..20 {
            // SAFETY: as above.
            if unsafe { CM_Enable_DevNode(node, 0) } == CR_SUCCESS {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

fn locate(instance_id: &str) -> Option<u32> {
    let id = wide(instance_id);
    let mut node = 0;
    // SAFETY: the ID is null-terminated and outlives the call.
    let found = unsafe { CM_Locate_DevNodeW(&raw mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
    (found == CR_SUCCESS).then_some(node)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[must_use]
pub fn is_virtual(instance_id: &str) -> bool {
    ancestors(instance_id).any(|(_, node)| {
        let services = property(node, DEVPKEY_Device_Service);
        services.iter().any(|s| s.eq_ignore_ascii_case(VIRTUAL_BUS))
    })
}

/// The devices above this one, nearest first.
fn ancestors(instance_id: &str) -> impl Iterator<Item = (String, u32)> {
    let mut current = locate(instance_id);
    std::iter::from_fn(move || {
        let mut parent = 0;
        // SAFETY: `current` came from the calls here; the output is a local.
        let ok = unsafe { CM_Get_Parent(&raw mut parent, current?, 0) } == CR_SUCCESS;
        current = ok.then_some(parent);
        let mut buffer = [0u16; 201]; // MAX_DEVICE_ID_LEN + 1
        // SAFETY: the buffer's length is passed along.
        let named =
            unsafe { CM_Get_Device_IDW(current?, buffer.as_mut_ptr(), 200, 0) } == CR_SUCCESS;
        Some((if named { text(&buffer) } else { String::new() }, parent))
    })
    .take(MAX_ANCESTORS)
}

/// A text or list-of-texts property.
fn property(node: u32, key: DEVPROPKEY) -> Vec<String> {
    let mut buffer = [0u16; 2048];
    let mut size = u32::try_from(size_of_val(&buffer)).unwrap_or(0);
    let mut kind = 0;
    // SAFETY: `size` is the buffer's length in bytes.
    let result = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            &raw const key,
            &raw mut kind,
            buffer.as_mut_ptr().cast(),
            &raw mut size,
            0,
        )
    };
    if result != CR_SUCCESS {
        return Vec::new();
    }
    let used = &buffer[..(size as usize / 2).min(buffer.len())];
    used.split(|c| *c == 0)
        .filter(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// Paths of the present devices with this interface.
fn interfaces(class: &GUID) -> Vec<String> {
    let mut length = 0;
    // SAFETY: the buffer has the length Windows asked for.
    unsafe {
        let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        if CM_Get_Device_Interface_List_SizeW(&raw mut length, class, null(), flags) != CR_SUCCESS {
            return Vec::new();
        }
        let mut buffer = vec![0u16; length as usize];
        if CM_Get_Device_Interface_ListW(class, null(), buffer.as_mut_ptr(), length, flags)
            != CR_SUCCESS
        {
            return Vec::new(); // changed in between; the next check sees it
        }
        buffer
            .split(|c| *c == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

fn instance_of(interface: &str) -> Option<String> {
    let key = DEVPKEY_Device_InstanceId;
    let path = wide(interface);
    let mut buffer = [0u16; 256];
    let mut size = u32::try_from(size_of_val(&buffer)).ok()?;
    let mut kind = 0;
    // SAFETY: the path is null-terminated and `size` is the buffer's length in bytes.
    let result = unsafe {
        CM_Get_Device_Interface_PropertyW(
            path.as_ptr(),
            &raw const key,
            &raw mut kind,
            buffer.as_mut_ptr().cast(),
            &raw mut size,
            0,
        )
    };
    (result == CR_SUCCESS)
        .then(|| text(&buffer))
        .filter(|id| !id.is_empty())
}

/// The `XInput` player slot, 0 to 3.
fn player_slot(interface: &str) -> Option<u8> {
    let path = wide(interface);
    let request = [0x01u8, 0x01, 0x00]; // version 1.1, first controller
    let mut answer = [0u8; 3];
    let mut returned = 0;
    // SAFETY: the buffers match the lengths given, and the handle is closed once.
    let ok = unsafe {
        let device = CreateFileW(
            path.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        );
        if device == INVALID_HANDLE_VALUE {
            return None;
        }
        let ok = DeviceIoControl(
            device,
            IOCTL_XUSB_GET_LED_STATE,
            request.as_ptr().cast::<c_void>(),
            3,
            answer.as_mut_ptr().cast::<c_void>(),
            3,
            &raw mut returned,
            null_mut(),
        );
        CloseHandle(device);
        ok
    };
    if ok == 0 || returned < 3 {
        return None;
    }
    super::slot_from_led(answer[2])
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}
