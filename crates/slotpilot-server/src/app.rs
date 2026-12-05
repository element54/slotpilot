//! Shared service state: the session, the simulator and the channel that
//! carries snapshots to every connected browser.

use std::sync::{Arc, Mutex, MutexGuard};

use slotpilot_cc::TrackEvent;
use slotpilot_cc_sim::{SimError, Simulator};
use tokio::sync::broadcast;

use crate::protocol::{ClientMessage, ErrorCode, RaceStatus, ServerMessage};
use crate::session::{Command, Session};

#[derive(Clone)]
pub struct App {
    session: Arc<Mutex<Session>>,
    sim: Simulator,
    updates: broadcast::Sender<String>,
}

impl App {
    pub fn new(session: Session, sim: Simulator) -> Self {
        let (updates, _) = broadcast::channel(64);
        Self {
            session: Arc::new(Mutex::new(session)),
            sim,
            updates,
        }
    }

    fn session(&self) -> MutexGuard<'_, Session> {
        // A panic while holding the lock leaves the session usable; keep going.
        self.session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Snapshots for every browser, as JSON.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.updates.subscribe()
    }

    /// The current snapshot as JSON.
    pub fn snapshot_json(&self) -> String {
        to_json(&ServerMessage::Snapshot(self.session().snapshot()))
    }

    /// Sends the current snapshot to every browser.
    pub fn publish(&self) {
        let _ = self.updates.send(self.snapshot_json());
    }

    /// Whether a race is running or paused, so its clock should be shown live.
    pub fn is_live(&self) -> bool {
        matches!(
            self.session().snapshot().state,
            RaceStatus::Running | RaceStatus::Paused
        )
    }

    pub fn track_event(&self, event: TrackEvent) {
        self.session().track_event(event);
        self.publish();
    }

    /// Handles a message from a browser.
    pub fn handle(&self, text: &str) -> Result<(), ErrorCode> {
        let message: ClientMessage =
            serde_json::from_str(text).map_err(|_| ErrorCode::BadMessage)?;
        let command = match message {
            ClientMessage::SimPass { lane } => {
                // The pass comes back as a track event, which publishes it.
                return self.sim.pass(lane).map_err(|error| match error {
                    SimError::UnknownLane => ErrorCode::UnknownLane,
                    SimError::Disconnected => ErrorCode::NotAllowed,
                });
            }
            ClientMessage::Start => Command::Start,
            ClientMessage::Pause => Command::Pause,
            ClientMessage::Resume => Command::Resume,
            ClientMessage::End => Command::End,
            ClientMessage::Discard => Command::Discard,
            ClientMessage::Restart => Command::Restart,
        };
        self.session()
            .command(command)
            .map_err(|_| ErrorCode::NotAllowed)?;
        self.publish();
        Ok(())
    }
}

/// An error message for a browser, as JSON.
pub fn error_json(code: ErrorCode) -> String {
    to_json(&ServerMessage::Error { code })
}

fn to_json(message: &ServerMessage) -> String {
    // Serializing these plain data types cannot fail.
    serde_json::to_string(message).expect("server message serializes")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::{Value, json};
    use slotpilot_core::{
        FinishRule, FirstPass, LaneSettings, PauseRules, RaceClockOnPause, RaceMode, RaceRules,
        RunningLapOnPause, TrackSettings,
    };

    use super::*;

    fn app() -> (App, std::sync::mpsc::Receiver<TrackEvent>) {
        let (sim, connection) = Simulator::new(2);
        let track = TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![
                LaneSettings {
                    min_lap: Duration::from_millis(1_500)
                };
                2
            ],
        };
        let rules = RaceRules {
            mode: RaceMode::Laps(10),
            finish_rule: FinishRule::EachDriver,
            pause: PauseRules {
                running_lap: RunningLapOnPause::Continue,
                race_clock: RaceClockOnPause::Runs,
            },
        };
        let session = Session::new(connection.controller, track, rules);
        (App::new(session, sim), connection.events)
    }

    fn state(app: &App) -> Value {
        let snapshot: Value = serde_json::from_str(&app.snapshot_json()).unwrap();
        assert_eq!(snapshot["type"], "snapshot");
        snapshot["state"].clone()
    }

    #[test]
    fn commands_change_the_race_and_are_published() {
        let (app, _events) = app();
        let mut updates = app.subscribe();
        assert_eq!(state(&app), "setup");
        assert!(!app.is_live());
        assert_eq!(app.handle(r#"{"type":"start"}"#), Ok(()));
        assert_eq!(state(&app), "running");
        assert!(app.is_live());
        let published: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(published["state"], "running");
    }

    #[test]
    fn refused_commands_report_not_allowed() {
        let (app, _events) = app();
        assert_eq!(
            app.handle(r#"{"type":"pause"}"#),
            Err(ErrorCode::NotAllowed)
        );
    }

    #[test]
    fn unreadable_messages_report_bad_message() {
        let (app, _events) = app();
        assert_eq!(app.handle("not json"), Err(ErrorCode::BadMessage));
        assert_eq!(app.handle(r#"{"type":"fly"}"#), Err(ErrorCode::BadMessage));
    }

    #[test]
    fn simulated_passes_go_to_the_simulator() {
        let (app, events) = app();
        assert_eq!(app.handle(r#"{"type":"sim_pass","lane":1}"#), Ok(()));
        assert!(matches!(
            events.try_recv(),
            Ok(TrackEvent::Pass { lane: 1, .. })
        ));
        assert_eq!(
            app.handle(r#"{"type":"sim_pass","lane":5}"#),
            Err(ErrorCode::UnknownLane)
        );
    }

    #[test]
    fn errors_are_written_as_json() {
        let error: Value = serde_json::from_str(&error_json(ErrorCode::UnknownLane)).unwrap();
        assert_eq!(error, json!({"type": "error", "code": "unknown_lane"}));
    }
}
