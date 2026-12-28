//! macOS: virtual controllers through `OpenJoystickDriver`, and exclusive access to the originals.
//!
//! Nothing here outlasts the app. When it ends, however that happens, the system shares the
//! originals again and the virtual controllers go.

mod hid;
mod login;
mod ojd;

use std::fs::File;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub use hid::path_of;
pub use login::{autostart, set_autostart};

use super::Driver;
use crate::domain::settings::Language;
use crate::engine::hider::DeviceHider;
use crate::engine::identity::Identify;
use crate::engine::pads::PadFactory;
use crate::engine::replug::{NoReplug, Replug};

pub const WINDOWS: bool = false;

#[must_use]
pub fn pad_factory() -> Box<dyn PadFactory> {
    Box::new(ojd::OjdPads::default())
}

/// The list of hidden gamepads is the one of this process, so nothing is left to undo after a crash.
#[must_use]
pub fn hider(data_dir: &Path) -> Option<DeviceHider> {
    Some(DeviceHider::new(
        Box::new(|| Ok(Some(Box::new(hid::Exclusive)))),
        data_dir.join("hidden-devices.json"),
        Some(hid::THIS_APP.into()),
        Box::new(|_| {}),
    ))
}

/// Taking an original away also works on games that are already reading it.
#[must_use]
pub fn replugger() -> Box<dyn Replug> {
    Box::new(NoReplug)
}
pub fn set_helper(_install: bool) {}

#[must_use]
pub fn identifier() -> Box<dyn Identify> {
    Box::new(hid::MacDevices)
}

pub fn install(driver: Driver) {
    if driver == Driver::VirtualPad {
        let _ = Command::new("/usr/bin/open").arg(ojd::DOWNLOAD).spawn();
    }
}

#[must_use]
pub fn crash_guard_problem() -> Option<String> {
    None
}
#[must_use]
pub fn run_maintenance(_args: &[String], _data_dir: &Path) -> bool {
    false
}
#[must_use]
pub fn installed_language() -> Option<Language> {
    None
}
/// The app is moved to the Trash like any other.
#[must_use]
pub fn can_uninstall() -> bool {
    false
}
pub fn uninstall() {}

/// A lock between processes that the system releases when its owner dies.
pub struct OsLock(#[allow(dead_code)] File);

impl OsLock {
    #[must_use]
    pub fn take(name: &str, patience: Duration) -> Option<Self> {
        let file = File::create(std::env::temp_dir().join(format!("{name}.lock"))).ok()?;
        let deadline = Instant::now() + patience;
        while file.try_lock().is_err() {
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Some(Self(file))
    }
}
