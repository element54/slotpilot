//! Circuit Connectors for Cockpit-XP track controllers that run their original
//! firmware:
//! - [`due`]: the Arduino Due controller (32 inputs / 15 outputs, or 47
//!   inputs without outputs), connected over USB serial.
//! - [`usbbox`]: the USB box (8 inputs / 8 outputs, 12 / 4, 16 inputs or 16
//!   outputs), connected over USB with two interrupt endpoints.
//!
//! Both report the state of all their inputs whenever it changes, stamped
//! with their own clock, and switch outputs as told. The wiring, the
//! tracker that turns input changes into passes, the clock and the tap on
//! the bytes come from `slotpilot-cc-wiring`.

pub mod due;
mod shared;
pub mod usbbox;

pub use shared::{CockpitXpDevice, CockpitXpHandle};

/// Why lane power could not be switched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerError {
    /// The track has no such lane.
    UnknownLane,
    /// The lane has no power relay configured.
    NoRelay,
}
