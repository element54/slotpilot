//! Circuit Connectors for the Carrera Digital 124/132 Control Unit.
//!
//! The layers, from the wire up:
//! - [`codec`] builds the host's requests and reads the Control Unit's
//!   answers, without I/O.
//! - [`link`] carries whole frames: the [`Transport`] the connection talks
//!   through, and its framing on the serial port.
//! - [`clock`] makes the controller clock from the Control Unit's timer.
//! - [`lights`] follows its start lights and presses its start key.
//! - [`poll`] runs the connection on a thread of its own and hands out a
//!   [`Cu`]: the common [`Connection`](slotpilot_cc::Connection) plus what
//!   only a Control Unit can do.
//!
//! It is reached on its serial cable ([`serial`]) or over Bluetooth LE
//! through Carrera AppConnect ([`ble`]).

pub mod ble;
pub mod clock;
pub mod codec;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod lights;
pub mod link;
pub mod poll;
pub mod serial;
#[cfg(test)]
mod tests;

use slotpilot_cc::Describe;

pub use link::{SerialLink, Transport};
pub use poll::{Cu, CuController, CuState, LANES, OpenError, Options, Timing, start};

/// A Control Unit while nothing is connected to it. It tells its lanes
/// apart itself and has no pins to wire, so it is not described.
pub struct Unconnected;

impl Describe for Unconnected {}

// Only for its `vendored` feature, which builds libdbus for btleplug
// from source, so no system package is needed on Linux.
#[cfg(target_os = "linux")]
use dbus as _;
