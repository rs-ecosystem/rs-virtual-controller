//! Talks to the `HidHide` driver through its documented control device.

use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, GENERIC_READ,
    GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, PROCESS_NAME_NATIVE, QueryFullProcessImageNameW,
};

use super::wide;
use crate::engine::hider::HidHideSession;

const GET_APPS: u32 = 2048;
const SET_APPS: u32 = 2049;
const GET_DEVICES: u32 = 2050;
const SET_DEVICES: u32 = 2051;
const GET_ACTIVE: u32 = 2052;
const SET_ACTIVE: u32 = 2053;
const GET_INVERSE: u32 = 2054;

struct Session(HANDLE);

/// Returns `Ok(None)` when `HidHide` is not installed.
pub fn open() -> Result<Option<Box<dyn HidHideSession>>, String> {
    let path = wide(r"\\.\HidHide");
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    // Only one program may hold the control device, so wait briefly if another is using it.
    for attempt in 0.. {
        // SAFETY: the path is null-terminated and outlives the call.
        let (handle, error) = unsafe {
            let h = CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                share,
                null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            );
            (h, GetLastError())
        };
        if handle != INVALID_HANDLE_VALUE {
            return Ok(Some(Box::new(Session(handle))));
        }
        match error {
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(None),
            ERROR_ACCESS_DENIED if attempt < 4 => std::thread::sleep(Duration::from_millis(50)),
            ERROR_ACCESS_DENIED => {
                return Err(
                    "HidHide sedang dipakai program lain. Tutup HidHide Configuration Client."
                        .into(),
                );
            }
            e => return Err(format!("HidHide tidak bisa dibuka (error {e}).")),
        }
    }
    unreachable!()
}

/// This program's path in the `\Device\HarddiskVolumeN` form that `HidHide` compares against.
pub fn current_image_path() -> Option<String> {
    let mut buffer = vec![0u16; 32768];
    let mut size = u32::try_from(buffer.len()).ok()?;
    // SAFETY: `size` is the buffer's length; the call writes at most that many characters.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            GetCurrentProcess(),
            PROCESS_NAME_NATIVE,
            buffer.as_mut_ptr(),
            &raw mut size,
        )
    };
    (ok != 0).then(|| String::from_utf16_lossy(&buffer[..size as usize]))
}

impl Session {
    fn control(&self, function: u32, input: &[u8], output: &mut [u8]) -> Result<u32, String> {
        // CTL_CODE(32769, function, METHOD_BUFFERED, FILE_READ_DATA)
        let code = (32769 << 16) | (1 << 14) | (function << 2);
        let mut returned = 0;
        let len = |n: usize| u32::try_from(n).map_err(|e| e.to_string());
        let input_ptr = if input.is_empty() {
            null()
        } else {
            input.as_ptr()
        };
        let output_ptr = if output.is_empty() {
            null_mut()
        } else {
            output.as_mut_ptr()
        };
        // SAFETY: both buffers are valid for the lengths given, and the handle is open.
        unsafe {
            let ok = DeviceIoControl(
                self.0,
                code,
                input_ptr.cast(),
                len(input.len())?,
                output_ptr.cast(),
                len(output.len())?,
                &raw mut returned,
                null_mut(),
            );
            if ok == 0 {
                return Err(format!(
                    "Permintaan HidHide {function} gagal (error {}).",
                    GetLastError()
                ));
            }
        }
        Ok(returned)
    }

    fn flag(&self, function: u32) -> Result<bool, String> {
        let mut buffer = [0];
        self.control(function, &[], &mut buffer)?;
        Ok(buffer[0] != 0)
    }

    fn list(&self, function: u32) -> Result<Vec<String>, String> {
        // The first call asks for the size. HidHide's own client treats the answer as characters, not bytes.
        let characters = self.control(function, &[], &mut [])?;
        let mut buffer = vec![0; characters.max(2) as usize * 2];
        self.control(function, &[], &mut buffer)?;
        Ok(crate::engine::multi_string::decode(&buffer))
    }

    fn set_list(&self, function: u32, list: &[String]) -> Result<(), String> {
        self.control(
            function,
            &crate::engine::multi_string::encode(list),
            &mut [],
        )
        .map(drop)
    }
}

impl HidHideSession for Session {
    fn applications_inverted(&self) -> Result<bool, String> {
        self.flag(GET_INVERSE)
    }
    fn active(&self) -> Result<bool, String> {
        self.flag(GET_ACTIVE)
    }
    fn set_active(&mut self, on: bool) -> Result<(), String> {
        self.control(SET_ACTIVE, &[u8::from(on)], &mut []).map(drop)
    }
    fn applications(&self) -> Result<Vec<String>, String> {
        self.list(GET_APPS)
    }
    fn set_applications(&mut self, list: &[String]) -> Result<(), String> {
        self.set_list(SET_APPS, list)
    }
    fn hidden(&self) -> Result<Vec<String>, String> {
        self.list(GET_DEVICES)
    }
    fn set_hidden(&mut self, list: &[String]) -> Result<(), String> {
        self.set_list(SET_DEVICES, list)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the handle is open and closed only here.
        unsafe { CloseHandle(self.0) };
    }
}
