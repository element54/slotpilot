//! What the Circuit Connectors for wired track controllers share, whatever
//! they speak on the wire:
//! - [`config`] says which inputs and outputs belong to which lane.
//! - [`tracker`] turns input changes into passes, timing points, refuel
//!   points and button presses on the controller clock ([`clock`]), and
//!   [`track_event`] into the service's track events.
//! - [`tap`] watches the bytes on the wire, e.g. while testing a
//!   connection.
//! - [`Ended`] says why a connection ended.
//! - [`serial`] opens serial ports and lists them, USB ports told apart.

pub mod clock;
pub mod config;
mod ended;
pub mod serial;
pub mod tap;
pub mod tracker;

pub use config::{
    ChaosButton, ConfigError, DEFAULT_START_HOLD, Input, Inputs, LaneConfig, LedLamps, LedLight,
    Level, Output, PinMode, PinSetup, Pull, ReadyButton, RefuelInputs, SpeedTrapInputs,
    StartLightOutputs, WiringConfig,
};
pub use ended::Ended;
pub use tap::{Tap, Traffic};
pub use tracker::{InputEvent, READY_RELEASE, track_event};
