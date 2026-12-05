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
    /// A car passed start/finish on `lane` (counting from 0).
    Pass { lane: usize, at: Timestamp },
}

/// Control over a track controller.
pub trait Controller: Send + Sync {
    /// The current time on the controller's clock.
    fn now(&self) -> Timestamp;
}

/// An open connection to a track controller.
pub struct Connection {
    pub controller: Arc<dyn Controller>,
    /// Ends when the controller is disconnected.
    pub events: Receiver<TrackEvent>,
}
