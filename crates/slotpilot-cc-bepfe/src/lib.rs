//! Circuit Connector for the Bepfe-Impulselektronik, a box with a light
//! sensor and a power relay per lane on a serial port.
//!
//! - [`codec`] builds the commands and cuts what the box sends into
//!   messages, without I/O.

pub mod codec;
