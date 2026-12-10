//! Circuit Connector for track controllers that speak OSRP, the Open Slot
//! Racing Protocol, specified at <https://github.com/element54/osrp>.
//!
//! The layers, from the wire up:
//! - [`line`](mod@line) reads and writes single lines with their checksum.
//! - [`message`] says what lines mean: the host's commands and what the
//!   device sends.
//! - [`device`] sets a device up for the track's wiring and reads it on a
//!   thread of its own, turning input changes into track events with the
//!   tracker from `slotpilot-cc-wiring`, which the legacy connectors use too.
//!
//! A device is reached on a serial port ([`open`]) or over TCP
//! ([`net`]), found on the local network by mDNS if wanted
//! ([`discovery`]).

pub mod device;
pub mod discovery;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod line;
pub mod message;
pub mod net;
#[cfg(test)]
mod sessions;

pub use device::{
    OpenError, Osrp, OsrpController, PinProblem, Reopen, SerialPort, Timing, open, open_port,
    start, start_expecting, start_resuming,
};
pub use discovery::{Discovery, Found};
pub use net::{TCP_PORT, connect, connect_host, open_tcp};
