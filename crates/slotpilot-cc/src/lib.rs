//! Circuit Connector: the common interface to track controllers.
//!
//! A connector delivers what happens on the track as a stream of
//! [`TrackEvent`]s and gives control over the controller through a
//! [`Controller`]. All times are on the controller's clock.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use slotpilot_core::Timestamp;

/// Something that happened on the track, as reported by the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackEvent {
    /// A car reached start/finish on `lane` (counting from 0).
    Pass { lane: usize, at: Timestamp },
    /// The start/finish sensor of `lane` is free again. Between a pass and
    /// this, a car stands on the sensor, which is also where it refuels.
    /// A connector must report it after every pass, at once if it cannot
    /// tell how long the car stood there.
    Leave { lane: usize, at: Timestamp },
    /// A chaos button was pressed: the driver of `lane` calls a stop, or
    /// someone without a lane (`None`), e.g. a marshal or race control.
    Chaos { lane: Option<usize>, at: Timestamp },
}

impl TrackEvent {
    /// When it happened, on the controller's clock.
    pub fn at(self) -> Timestamp {
        match self {
            TrackEvent::Pass { at, .. }
            | TrackEvent::Leave { at, .. }
            | TrackEvent::Chaos { at, .. } => at,
        }
    }
}

/// Control over a track controller.
pub trait Controller: Send + Sync {
    /// The current time on the controller's clock.
    fn now(&self) -> Timestamp;

    /// Switches the track power of every lane: `power[lane]` on or off.
    /// Lanes without a relay, and controllers without relays, ignore it.
    fn set_power(&self, power: &[bool]) {
        let _ = power;
    }

    /// The levels of the controller's inputs and outputs right now, for
    /// checking the wiring; `None` for a controller without any, such as
    /// the simulator.
    fn io(&self) -> Option<Io> {
        None
    }
}

/// The levels of a controller's inputs and outputs: `true` is high.
/// Input or output `n` is entry `n - 1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Io {
    pub inputs: Vec<bool>,
    pub outputs: Vec<bool>,
}

/// An open connection to a track controller.
pub struct Connection {
    pub controller: Arc<dyn Controller>,
    /// Ends when the controller is disconnected.
    pub events: Receiver<TrackEvent>,
}
