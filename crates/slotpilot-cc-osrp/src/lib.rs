//! Circuit Connector for track controllers that speak OSRP, the Open Slot
//! Racing Protocol, specified in the repository's `osrp/` folder.
//!
//! The layers, from the wire up:
//! - [`line`](mod@line) reads and writes single lines with their checksum.
//! - [`message`] says what lines mean: the host's commands and what the
//!   device sends.
//! - [`device`] sets a device up for the track's wiring and reads it on a
//!   thread of its own, turning input changes into track events with the
//!   tracker from `slotpilot-cc-wiring`, which the legacy connectors use too.

pub mod device;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod line;
pub mod message;

pub use device::{OpenError, Osrp, OsrpController, PinProblem, Timing, open, open_port, start};
