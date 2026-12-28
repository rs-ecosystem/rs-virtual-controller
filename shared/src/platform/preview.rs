//! macOS and Linux: input is read and shown, but nothing is converted, hidden or installed.

use std::fs::File;
use std::path::Path;
use std::time::{Duration, Instant};

use super::Driver;
use crate::domain::settings::Language;
use crate::engine::hider::DeviceHider;
use crate::engine::identity::{ByPath, Identify};
use crate::engine::pads::{PadFactory, PreviewPads};
use crate::engine::replug::{NoReplug, Replug};

pub const CONVERTS: bool = false;

#[must_use]
pub fn pad_factory() -> Box<dyn PadFactory> {
    Box::new(PreviewPads)
}
#[must_use]
pub fn hider(_data_dir: &Path) -> Option<DeviceHider> {
    None
}
#[must_use]
pub fn replugger() -> Box<dyn Replug> {
    Box::new(NoReplug)
}
pub fn set_helper(_install: bool) {}
#[must_use]
pub fn identifier() -> Box<dyn Identify> {
    Box::new(ByPath)
}
#[must_use]
pub fn autostart() -> bool {
    false
}
pub fn set_autostart(_on: bool) {}
pub fn install(_driver: Driver) {}
#[must_use]
pub fn crash_guard_problem() -> Option<String> {
    None
}
#[must_use]
pub fn run_maintenance(_args: &[String], _data_dir: &Path) -> bool {
    false
}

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

#[must_use]
pub fn installed_language() -> Option<Language> {
    None
}

#[must_use]
pub fn can_uninstall() -> bool {
    false
}
pub fn uninstall() {}
