//! Circuit Connectors for the Carrera Digital 124/132 Control Unit.
//!
//! The layers, from the wire up:
//! - [`codec`] builds the host's requests and reads the Control Unit's
//!   answers, without I/O.

pub mod codec;
