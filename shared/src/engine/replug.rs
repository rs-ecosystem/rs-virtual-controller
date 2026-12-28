//! Disconnecting and reconnecting controllers in software.
//!
//! Programs that were already reading an original keep reading it after it is hidden, and Windows
//! numbers Xbox-style controllers in order of arrival. A moment away solves both: programs let go
//! of the original, and the virtual controller can take its player number.

pub use windows_devices::Hold;

pub trait Replug: Send {
    /// False until the player has allowed it once.
    fn is_ready(&self) -> bool;
    /// Returns at once; the controllers go away and come back shortly after.
    fn replug(&self, ids: &[String], hold: Hold);
}

/// For systems where controllers cannot be replugged.
pub struct NoReplug;

impl Replug for NoReplug {
    fn is_ready(&self) -> bool {
        false
    }
    fn replug(&self, _: &[String], _: Hold) {}
}
