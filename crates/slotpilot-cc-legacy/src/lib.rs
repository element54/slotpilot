//! Circuit Connectors for legacy track controllers that run their original
//! firmware:
//! - [`due`]: the Arduino Due controller (32 inputs / 15 outputs, or 47
//!   inputs without outputs), connected over USB serial.
//! - [`usbbox`]: the USB box (8 inputs / 8 outputs, 12 / 4, 16 inputs or 16
//!   outputs), connected over USB with two interrupt endpoints.
//!
//! Both report the state of all their inputs whenever it changes, stamped
//! with their own clock, and switch outputs as told. What they share:
//! - [`config`] says which inputs and outputs belong to which lane.
//! - [`tracker`] turns input changes into passes and button presses on the
//!   controller clock ([`clock`]).
//! - [`tap`] watches the bytes on the wire (a byte stream or a USB box's
//!   requests and answers), e.g. while testing a connection.

pub mod clock;
pub mod config;
pub mod due;
mod shared;
pub mod tap;
pub mod tracker;
pub mod usbbox;

pub use config::{
    ChaosButton, ConfigError, Input, LaneConfig, LegacyConfig, Level, Output, RefuelInputs,
    SpeedTrapInputs, StartLightOutputs,
};
pub use shared::{Ended, track_event};
pub use tap::{Tap, Traffic};
pub use tracker::LegacyEvent;

/// Why lane power could not be switched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerError {
    /// The track has no such lane.
    UnknownLane,
    /// The lane has no power relay configured.
    NoRelay,
}
