//! Everything that depends on the operating system.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
pub use windows::*;

/// The name of the locks shared by every copy of this program. It is still the one of version 0.1,
/// when the app was called Rs Controller, so an old copy and this one never run at the same time.
pub const INSTANCE_NAME: &str = "RsController";

/// Drivers the player installs once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Driver {
    VirtualPad,
    HidHide,
}
