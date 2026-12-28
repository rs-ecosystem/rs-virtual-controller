//! Everything that depends on the operating system. Off Windows the app runs as a preview.

#[cfg(not(windows))]
mod preview;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
pub use preview::*;
#[cfg(windows)]
pub use windows::*;

/// The name shared by every copy of this program, unchanged since version 0.1.
pub const INSTANCE_NAME: &str = "RsController";

/// Drivers the player installs once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Driver {
    VirtualPad,
    HidHide,
}
