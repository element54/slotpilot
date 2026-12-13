//! The pins behind a trait, so that everything above them is tested with
//! fake ones.

use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use slotpilot_cc_wiring::{Inputs, Pull};

use crate::OpenError;

/// Who uses the pins taken, as other programs (`gpioinfo`) see it.
pub const CONSUMER: &str = "slotpilot";

/// The clock that stamps the edges.
pub trait Clock: Send + Sync {
    /// The time now, since any fixed moment; never going backwards.
    fn now(&self) -> Duration;
}

/// The level of an input changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub pin: u8,
    /// The level after the edge.
    pub high: bool,
    /// When, on the header's [`Clock`].
    pub at: Duration,
    /// Counts the edges of all inputs from 1; a number left out is an edge
    /// not handed over: lost, or so close before another one of the same
    /// input that the two became one.
    pub seq: u32,
    /// Counts the edges of this input handed over or lost, from 1.
    pub pin_seq: u32,
}

/// An input to ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputLine {
    pub pin: u8,
    pub pull: Pull,
}

/// An output to ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputLine {
    pub pin: u8,
    /// The level it has from the first moment on.
    pub high: bool,
    /// Keeps the level should the pin no longer be driven.
    pub pull: Pull,
}

/// The inputs asked for, until dropped.
pub trait InputLines: Send {
    /// Waits for an edge, at most `timeout`.
    fn wait(&mut self, timeout: Duration) -> io::Result<()>;

    /// The edges that came since, at most about `limit`, without waiting.
    fn edges(&mut self, limit: usize) -> io::Result<Vec<Edge>>;

    /// The levels now: pin `n` is bit `n - 1`.
    fn levels(&mut self) -> io::Result<Inputs>;
}

/// The outputs asked for, until dropped.
pub trait OutputLines: Send {
    /// Sets the pins given, high or low.
    fn set(&mut self, levels: &BTreeMap<u8, bool>) -> io::Result<()>;
}

/// The inputs and outputs taken.
pub type Taken = (Box<dyn InputLines>, Box<dyn OutputLines>);

/// The pin header of a Raspberry Pi.
pub trait Header {
    /// The pins something else uses, each with its name if it has one.
    fn in_use(&self) -> Result<BTreeMap<u8, String>, OpenError>;

    /// Takes the pins.
    fn request(&self, inputs: &[InputLine], outputs: &[OutputLine]) -> Result<Taken, OpenError>;

    fn clock(&self) -> Arc<dyn Clock>;
}
