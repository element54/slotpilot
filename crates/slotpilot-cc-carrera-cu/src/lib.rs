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
//! It is reached on its serial cable ([`serial`]).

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

pub use link::{SerialLink, Transport};
pub use poll::{Cu, CuController, CuState, LANES, OpenError, Options, Timing, start};
