//! The `Engine` effect: an opaque byte pass-through, like `Store` in the other Rs apps. The shell
//! hands the payload to `CoreFfi::handle_engine` off the UI thread and resolves with the reply, so
//! new operations need no shell change.

use crux_core::Command;
use crux_core::capability::Operation;
use facet::Facet;
use facet_generate_attrs as fg;
use serde::{Deserialize, Serialize};

use super::{Effect, Event};
use crate::engine::{EngineOp, Snapshot};

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EngineRequest {
    #[facet(fg::bytes)]
    pub payload: Vec<u8>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EngineReply {
    #[facet(fg::bytes)]
    pub payload: Vec<u8>,
}

impl Operation for EngineRequest {
    type Output = EngineReply;
}

impl EngineReply {
    #[must_use]
    pub fn encode(snapshot: &Snapshot) -> Self {
        Self {
            payload: bincode::serialize(snapshot).unwrap_or_default(),
        }
    }
}

/// `polled` tells routine reads apart from the player's own actions.
pub(super) fn request(op: &EngineOp, polled: bool) -> Command<Effect, Event> {
    let payload = bincode::serialize(op).unwrap_or_default();
    Command::request_from_shell(EngineRequest { payload }).then_send(move |reply| Event::Engine {
        snapshot: Box::new(bincode::deserialize(&reply.payload).ok()),
        polled,
    })
}
