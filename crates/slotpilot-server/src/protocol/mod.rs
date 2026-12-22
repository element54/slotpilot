//! Messages exchanged with the browsers over the WebSocket, as JSON.
//!
//! The messages and what they carry live in the submodules by topic;
//! this file re-exports them all.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slotpilot_core::{LightType, RaceSpread, StartMode};
use slotpilot_store::{
    ControllerKind, DeviceId, DriverName, MeetingFormatFile, MiniRace, OnFailure, PenaltySource,
    ResultPenaltyStatus, RunLength, SeriesKind, SpeechOutput, StartRefusal,
};
use utoipa::ToSchema;

mod commands;
mod devices;
mod events;
mod fuel;
mod meeting;
mod messages;
mod penalties;
mod podium;
mod refs;
mod snapshot;
mod standings;
mod start_lights;
mod status;
mod track;

pub use self::commands::*;
pub use self::devices::*;
pub use self::events::*;
pub use self::fuel::*;
pub use self::meeting::*;
pub use self::messages::*;
pub use self::penalties::*;
pub use self::podium::*;
pub use self::refs::*;
pub use self::snapshot::*;
pub use self::standings::*;
pub use self::start_lights::*;
pub use self::status::*;
pub use self::track::*;

use self::standings::is_false;

#[cfg(test)]
mod tests;
