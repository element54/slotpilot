//! Circuit Connector for track controllers that speak OSRP, the Open Slot
//! Racing Protocol, specified at <https://github.com/element54/osrp>.
//!
//! The layers, from the wire up:
//! - [`line`](mod@line) reads and writes single lines with their checksum.
//! - [`message`] says what lines mean: the host's commands and what the
//!   device sends.
//! - [`host`] is the host's side of a connection as a state machine without
//!   I/O: what to send, and what the device's lines mean for it.
//! - [`device`] runs it on a byte stream on a thread of its own, turning
//!   input changes into track events with the tracker from
//!   `slotpilot-cc-wiring`, which the Cockpit-XP connectors use too.
//!
//! A device is reached on a serial port ([`open`]), over TCP ([`net`]),
//! found on the local network by mDNS if wanted ([`discovery`]), or over
//! Bluetooth LE ([`ble`]), found by its uid among the devices nearby.

pub mod ble;
pub mod cfg;
pub mod device;
pub mod discovery;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod host;
pub mod line;
pub mod message;
pub mod net;
#[cfg(test)]
mod sessions;
pub mod settings;
mod unconnected;

pub use ble::{BleError, BleStream, Bluetooth, Search};
pub use cfg::PinProblem;
pub use device::{
    OpenError, Options, Osrp, OsrpController, Reopen, RequestError, Response, SerialPort,
    SettingsError, Timing, Transport, UpdateProgress, manage, open, open_port, start, valid_name,
};
pub use discovery::{Discovery, Found};
pub use host::Guard;
pub use message::{Cap, Hello, Pin};
pub use net::{connect, connect_host, connect_until, lookup_until};
pub use settings::Setting;
pub use unconnected::Unconnected;

// Only for its `vendored` feature, which builds libdbus for btleplug
// from source, so no system package is needed on Linux.
#[cfg(target_os = "linux")]
use dbus as _;
