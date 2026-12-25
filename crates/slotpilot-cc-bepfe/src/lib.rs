//! Circuit Connector for the Bepfe-Impulselektronik, a box with a light
//! sensor and a power relay per lane on a serial port.
//!
//! The layers, from the wire up:
//! - [`codec`] builds the commands and cuts what the box sends into
//!   messages, without I/O.
//! - [`clock`] makes the controller clock from the box's stamps.
//! - [`outputs`] works out what to send for the relays and the start light.
//! - [`host`] is SlotPilot's side of the conversation as a state machine
//!   that is given the bytes and the time.
//! - [`connection`] runs it on a serial port, on a thread of its own, and
//!   hands out a [`Bepfe`]: the common
//!   [`Connection`](slotpilot_cc::Connection) plus what else the box
//!   reports.
//!
//! The wiring numbers the light sensors as inputs 1 to 8 and the track
//! power relays as outputs 1 to 8; the levels it gives them have no meaning
//! here. The box reports each pass once and never when a sensor is free
//! again, so a car never stands on one: refuelling needs a zone between two
//! sensors, and buttons cannot be wired to its inputs.
//!
//! Nothing of this was tried on a real box.

pub mod clock;
pub mod codec;
pub mod connection;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod host;
pub mod outputs;

pub use codec::MAX_PINS;
pub use connection::{
    Bepfe, BepfeController, OpenError, Options, device_id, open, open_port, start, start_at,
};
pub use host::{BoxInfo, Notice, Timing, Unsupported};
pub use outputs::{RelayVariant, StartLight};
