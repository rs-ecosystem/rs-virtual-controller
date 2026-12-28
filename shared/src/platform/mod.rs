//! Everything that depends on the operating system. Off Windows the app runs as a preview.

#[cfg(not(windows))]
mod preview;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
pub use preview::*;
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
