//! Messages exchanged with the browsers over the WebSocket, as JSON.

use serde::{Deserialize, Serialize};

/// A message from a browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Start,
    Pause,
    Resume,
    /// End the race with a result.
    End,
    /// Throw the race away without a result and go back to setup.
    Discard,
    /// Begin the same race from scratch.
    Restart,
    /// Simulate a pass on `lane` (counting from 0). Only with the simulator.
    SimPass {
        lane: usize,
    },
}

/// A message to the browsers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Snapshot(Snapshot),
    /// A browser's message was refused.
    Error {
        code: ErrorCode,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The message could not be read.
    BadMessage,
    /// The command does not fit the current race state.
    NotAllowed,
    /// The lane does not exist.
    UnknownLane,
}

/// Everything a race view needs to show the race.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub state: RaceStatus,
    pub mode: Mode,
    pub lanes: usize,
    /// Race time in milliseconds.
    pub elapsed_ms: u64,
    /// Leader first. Before the start, every lane in lane order.
    pub standings: Vec<StandingDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceStatus {
    /// No race yet: waiting for the start.
    Setup,
    Running,
    Paused,
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mode {
    Laps { laps: usize },
    Time { duration_ms: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StandingDto {
    pub lane: usize,
    pub laps: usize,
    pub last_lap_ms: Option<u64>,
    pub best_lap_ms: Option<u64>,
    pub finished: bool,
    pub gap: Option<GapDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GapDto {
    Laps { laps: usize },
    Time { ms: u64 },
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_commands() {
        let message: ClientMessage = serde_json::from_value(json!({"type": "pause"})).unwrap();
        assert_eq!(message, ClientMessage::Pause);
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "sim_pass", "lane": 1})).unwrap();
        assert_eq!(message, ClientMessage::SimPass { lane: 1 });
    }

    #[test]
    fn rejects_unknown_commands() {
        let message = serde_json::from_value::<ClientMessage>(json!({"type": "fly"}));
        assert!(message.is_err());
    }

    #[test]
    fn writes_snapshots() {
        let snapshot = Snapshot {
            state: RaceStatus::Running,
            mode: Mode::Laps { laps: 10 },
            lanes: 2,
            elapsed_ms: 8_100,
            standings: vec![
                StandingDto {
                    lane: 0,
                    laps: 2,
                    last_lap_ms: Some(4_100),
                    best_lap_ms: Some(4_000),
                    finished: false,
                    gap: None,
                },
                StandingDto {
                    lane: 1,
                    laps: 1,
                    last_lap_ms: Some(4_500),
                    best_lap_ms: Some(4_500),
                    finished: false,
                    gap: Some(GapDto::Laps { laps: 1 }),
                },
            ],
        };
        let value = serde_json::to_value(ServerMessage::Snapshot(snapshot)).unwrap();
        assert_eq!(
            value,
            json!({
                "type": "snapshot",
                "state": "running",
                "mode": {"kind": "laps", "laps": 10},
                "lanes": 2,
                "elapsed_ms": 8100,
                "standings": [
                    {"lane": 0, "laps": 2, "last_lap_ms": 4100, "best_lap_ms": 4000,
                     "finished": false, "gap": null},
                    {"lane": 1, "laps": 1, "last_lap_ms": 4500, "best_lap_ms": 4500,
                     "finished": false, "gap": {"kind": "laps", "laps": 1}},
                ],
            })
        );
    }

    #[test]
    fn writes_errors() {
        let value = serde_json::to_value(ServerMessage::Error {
            code: ErrorCode::NotAllowed,
        })
        .unwrap();
        assert_eq!(value, json!({"type": "error", "code": "not_allowed"}));
    }
}
