//! What can go wrong with the drivers. The words are in [`crate::i18n`].

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Problem {
    /// `ViGEmBus` is not installed.
    NoVirtualPadDriver,
    OldVirtualPadDriver,
    /// Installed, but it does not answer.
    SilentVirtualPadDriver,
    VirtualPadFailed(String),
    /// Another program has `HidHide`'s settings open.
    HidHideBusy,
    HidHideFailed(String),
    /// Windows did not say where this program is, which `HidHide` needs to know.
    UnknownProgramPath,
    /// From the system, in its own words.
    Other(String),
}

impl From<String> for Problem {
    fn from(text: String) -> Self {
        Self::Other(text)
    }
}
impl From<&str> for Problem {
    fn from(text: &str) -> Self {
        Self::Other(text.into())
    }
}
