//! Copying text, done by the shell.

use crux_core::capability::Operation;
use facet::Facet;
use serde::{Deserialize, Serialize};

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ClipboardRequest {
    pub text: String,
}

impl Operation for ClipboardRequest {
    type Output = ();
}
