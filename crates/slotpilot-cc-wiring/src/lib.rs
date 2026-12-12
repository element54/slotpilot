//! What the Circuit Connectors for wired track controllers share, whatever
//! they speak on the wire:
//! - [`config`] says which inputs and outputs belong to which lane.
//! - [`tracker`] turns input changes into passes, timing points, refuel
//!   points and button presses on the controller clock ([`clock`]), and
//!   [`track_event`] into the service's track events.
//! - [`tap`] watches the bytes on the wire, e.g. while testing a
//!   connection.
//! - [`Ended`] says why a connection ended.

pub mod clock;
pub mod config;
mod ended;
pub mod tap;
pub mod tracker;

pub use config::{
    ChaosButton, ConfigError, Input, Inputs, LaneConfig, Level, Output, PinMode, PinSetup, Pull,
    RefuelInputs, SpeedTrapInputs, StartLightOutputs, WiringConfig,
};
pub use ended::Ended;
pub use tap::{Tap, Traffic};
pub use tracker::{InputEvent, track_event};
