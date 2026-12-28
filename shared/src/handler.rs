//! Runs an `Engine` effect: decode the operation, carry it out, reply with the state after it.

use crate::app::EngineReply;
use crate::engine::{Engine, EngineOp};

#[must_use]
pub fn respond(engine: &Engine, payload: &[u8]) -> EngineReply {
    let op = bincode::deserialize(payload).unwrap_or(EngineOp::Poll);
    EngineReply::encode(&engine.execute(op))
}
