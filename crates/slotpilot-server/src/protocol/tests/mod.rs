//! Helpers the tests of the protocol share; the tests themselves are in
//! the submodules by topic.

use serde_json::json;
use slotpilot_store::{GroupSeedingFile, LaneRotationFile};

use super::*;

mod commands;
mod events;
mod messages;
mod snapshot;
mod status;

/// Fails unless `value` is a message of the service as the
/// specification describes it.
fn assert_message(value: &serde_json::Value) {
    crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/ServerMessage"}), value);
}
