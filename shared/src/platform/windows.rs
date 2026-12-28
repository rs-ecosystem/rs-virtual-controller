//! Windows: the virtual pad driver, `HidHide`, sign-in entries and crash protection.

mod crash_guard;
mod devices;
mod helper;
mod hidhide;
mod setup;
mod vigem;

use std::marker::PhantomData;
use std::path::Path;
use std::ptr::null;
use std::time::Duration;

pub use crash_guard::{problem as crash_guard_problem, run_maintenance};
pub use helper::request as set_helper;
pub use setup::{autostart, can_uninstall, install, installed_language, set_autostart, uninstall};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

use crate::engine::hider::{DeviceHider, HidingChanged};
use crate::engine::identity::Identify;
use crate::engine::pads::PadFactory;
use crate::engine::replug::Replug;

pub const CONVERTS: bool = true;

#[must_use]
pub fn pad_factory() -> Box<dyn PadFactory> {
    Box::new(vigem::VigemPads::default())
}

#[must_use]
pub fn hider(data_dir: &Path) -> Option<DeviceHider> {
    Some(create_hider(data_dir, Box::new(crash_guard::protect)))
}

fn create_hider(data_dir: &Path, changed: HidingChanged) -> DeviceHider {
    DeviceHider::new(
        Box::new(hidhide::open),
        data_dir.join("hidden-devices.json"),
        hidhide::current_image_path(),
        changed,
    )
}

#[must_use]
pub fn replugger() -> Box<dyn Replug> {
    Box::new(helper::Helper)
}

#[must_use]
pub fn identifier() -> Box<dyn Identify> {
    Box::new(devices::WindowsDevices)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A named mutex. It belongs to the thread that took it, and Windows releases it if the process dies.
pub struct OsLock(HANDLE, PhantomData<*const ()>);

impl OsLock {
    #[must_use]
    pub fn take(name: &str, patience: Duration) -> Option<Self> {
        let name = wide(name);
        // SAFETY: the name is null-terminated and outlives the call; the handle is closed exactly once.
        unsafe {
            let mutex = CreateMutexW(null(), 0, name.as_ptr());
            if mutex.is_null() {
                return None;
            }
            let wait = WaitForSingleObject(
                mutex,
                u32::try_from(patience.as_millis()).unwrap_or(u32::MAX - 1),
            );
            // Abandoned means the previous owner died, which hands the mutex to us.
            if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
                return Some(Self(mutex, PhantomData));
            }
            CloseHandle(mutex);
            None
        }
    }
}

impl Drop for OsLock {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and owned by this thread.
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}
