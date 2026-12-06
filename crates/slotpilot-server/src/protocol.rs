//! Messages exchanged with the browsers over the WebSocket, as JSON.

use serde::{Deserialize, Serialize};

/// A message from a browser.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Start the chosen kind; in qualifying between runs, the next run.
    Start,
    Pause,
    Resume,
    /// End the race, practice or qualifying with a result.
    End,
    /// End the current qualifying run early; its laps count.
    EndRun,
    /// Choose practice, qualifying or race for the next start.
    SelectKind {
        kind: SessionKind,
    },
    /// Throw the race away without a result and go back to setup.
    Discard,
    /// Begin the same race from scratch.
    Restart,
    /// Simulate a pass on `lane` (counting from 0). Only with the simulator.
    SimPass {
        lane: usize,
    },
    /// Choose the track profile for the next race.
    SelectTrack {
        id: String,
    },
    /// Choose the race profile for the next race.
    SelectRace {
        id: String,
    },
    /// Read the profile files again.
    ReloadProfiles,
    /// Put a driver and a car on `lane` (counting from 0) for the next
    /// races; `None` leaves the lane without one.
    AssignLane {
        lane: usize,
        driver: Option<i64>,
        car: Option<i64>,
    },
}

/// A message to the browsers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Snapshot(Box<Snapshot>),
    /// What just happened in the race, for announcements; in order.
    Announcements {
        events: Vec<AnnouncementDto>,
    },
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
    /// No profile with that identifier.
    UnknownProfile,
    /// The profile folder has no usable track or race profile.
    NoProfiles,
    /// The message changes something and needs a login with a role that
    /// may do it; the WebSocket was opened without one, or it has expired.
    Unauthorized,
    /// No driver with that id.
    UnknownDriver,
    /// No car with that id.
    UnknownCar,
}

/// Everything a race view needs to show the race.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    /// What runs, or is chosen for the next start.
    pub kind: SessionKind,
    pub state: RaceStatus,
    /// The track profile of the race, or chosen for the next one.
    pub track: TrackDto,
    /// The race profile of the race, or chosen for the next one.
    pub race_profile: ProfileRef,
    pub mode: Mode,
    /// Race time in milliseconds.
    pub elapsed_ms: u64,
    /// Leader first. Before the start, every lane in lane order.
    pub standings: Vec<StandingDto>,
    /// The profiles to choose from before the start.
    pub profiles: ProfileLists,
    pub practice: PracticeDto,
    pub qualifying: QualifyingDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrackDto {
    pub id: String,
    pub name: String,
    pub lanes: Vec<LaneDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LaneDto {
    /// `None`: the UI shows the lane number in its language.
    pub name: Option<String>,
    /// `#rrggbb`.
    pub color: String,
    /// Who drives on this lane, if race control has assigned someone.
    pub driver: Option<DriverRef>,
    pub car: Option<CarRef>,
}

/// A driver as race views show them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriverRef {
    pub id: i64,
    pub name: String,
    /// Three characters, for narrow views.
    pub short_name: String,
    /// How announcements say the name; `None`: as written.
    pub spoken_name: Option<String>,
    /// Where the photo is served, with a version so browsers reload a new
    /// one; `None` without a photo.
    pub photo: Option<String>,
}

/// A car as race views show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CarRef {
    pub id: i64,
    pub name: String,
}

/// The driver and car assigned to a lane.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaneEntry {
    pub driver: Option<DriverRef>,
    pub car: Option<CarRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileLists {
    pub tracks: Vec<ProfileRef>,
    pub races: Vec<ProfileRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceStatus {
    /// No race yet: waiting for the start.
    Setup,
    Running,
    Paused,
    /// Qualifying one at a time: waiting for race control to start the
    /// next run.
    BetweenRuns,
    Over,
}

/// What runs: practice, qualifying or a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    Practice,
    Qualifying,
    Race,
}

/// How practice runs, from the race profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PracticeDto {
    pub ranking: RankingDto,
    /// `None`: open-ended, race control ends it.
    pub time_limit_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RankingDto {
    BestLap,
    Laps,
}

/// How qualifying runs, from the race profile, and who drives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QualifyingDto {
    /// How long each participant drives.
    pub length: Mode,
    /// One at a time: the lane everybody drives on; `None` when everyone
    /// drives at once.
    pub lane: Option<usize>,
    /// The participants of the current run, or of the next one between
    /// runs, by the lane whose driver they are. Empty outside qualifying.
    pub run: Vec<usize>,
}

/// An event in a race worth announcing. `lane` counts from 0; times are
/// milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AnnouncementDto {
    RaceStarted,
    RaceRestarted,
    RacePaused,
    RaceResumed,
    RaceDiscarded,
    TimeUp,
    RaceOver {
        winner: Option<usize>,
    },
    LapCompleted {
        lane: usize,
        lap: usize,
        time_ms: u64,
    },
    PersonalBest {
        lane: usize,
        time_ms: u64,
    },
    FastestLap {
        lane: usize,
        time_ms: u64,
    },
    LeadChange {
        lane: usize,
    },
    FinalLap {
        lane: usize,
    },
    Finished {
        lane: usize,
        position: usize,
    },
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
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "select_race", "id": "laps-10"})).unwrap();
        assert_eq!(
            message,
            ClientMessage::SelectRace {
                id: "laps-10".into()
            }
        );
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "reload_profiles"})).unwrap();
        assert_eq!(message, ClientMessage::ReloadProfiles);
        let message: ClientMessage = serde_json::from_value(
            json!({"type": "assign_lane", "lane": 1, "driver": 7, "car": null}),
        )
        .unwrap();
        assert_eq!(
            message,
            ClientMessage::AssignLane {
                lane: 1,
                driver: Some(7),
                car: None
            }
        );
    }

    #[test]
    fn rejects_unknown_commands() {
        let message = serde_json::from_value::<ClientMessage>(json!({"type": "fly"}));
        assert!(message.is_err());
    }

    #[test]
    fn writes_snapshots() {
        let snapshot = Snapshot {
            kind: SessionKind::Race,
            state: RaceStatus::Running,
            track: TrackDto {
                id: "home".into(),
                name: "Home".into(),
                lanes: vec![
                    LaneDto {
                        name: Some("Left".into()),
                        color: "#3b82f6".into(),
                        driver: Some(DriverRef {
                            id: 7,
                            name: "Anna".into(),
                            short_name: "ANN".into(),
                            spoken_name: Some("Anna".into()),
                            photo: None,
                        }),
                        car: Some(CarRef {
                            id: 3,
                            name: "GT3".into(),
                        }),
                    },
                    LaneDto {
                        name: None,
                        color: "#ef4444".into(),
                        driver: None,
                        car: None,
                    },
                ],
            },
            race_profile: ProfileRef {
                id: "laps-10".into(),
                name: "10 laps".into(),
            },
            mode: Mode::Laps { laps: 10 },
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
            profiles: ProfileLists {
                tracks: vec![ProfileRef {
                    id: "home".into(),
                    name: "Home".into(),
                }],
                races: vec![ProfileRef {
                    id: "laps-10".into(),
                    name: "10 laps".into(),
                }],
            },
            practice: PracticeDto {
                ranking: RankingDto::BestLap,
                time_limit_ms: None,
            },
            qualifying: QualifyingDto {
                length: Mode::Time {
                    duration_ms: 120_000,
                },
                lane: Some(0),
                run: vec![1],
            },
        };
        let value = serde_json::to_value(ServerMessage::Snapshot(Box::new(snapshot))).unwrap();
        assert_eq!(
            value,
            json!({
                "type": "snapshot",
                "kind": "race",
                "state": "running",
                "track": {"id": "home", "name": "Home", "lanes": [
                    {"name": "Left", "color": "#3b82f6",
                     "driver": {"id": 7, "name": "Anna", "short_name": "ANN",
                                "spoken_name": "Anna", "photo": null},
                     "car": {"id": 3, "name": "GT3"}},
                    {"name": null, "color": "#ef4444", "driver": null, "car": null},
                ]},
                "race_profile": {"id": "laps-10", "name": "10 laps"},
                "mode": {"kind": "laps", "laps": 10},
                "elapsed_ms": 8100,
                "standings": [
                    {"lane": 0, "laps": 2, "last_lap_ms": 4100, "best_lap_ms": 4000,
                     "finished": false, "gap": null},
                    {"lane": 1, "laps": 1, "last_lap_ms": 4500, "best_lap_ms": 4500,
                     "finished": false, "gap": {"kind": "laps", "laps": 1}},
                ],
                "profiles": {
                    "tracks": [{"id": "home", "name": "Home"}],
                    "races": [{"id": "laps-10", "name": "10 laps"}],
                },
                "practice": {"ranking": "best_lap", "time_limit_ms": null},
                "qualifying": {
                    "length": {"kind": "time", "duration_ms": 120000},
                    "lane": 0,
                    "run": [1],
                },
            })
        );
    }

    #[test]
    fn writes_announcements() {
        let value = serde_json::to_value(ServerMessage::Announcements {
            events: vec![
                AnnouncementDto::FastestLap {
                    lane: 1,
                    time_ms: 1_705,
                },
                AnnouncementDto::RaceOver { winner: None },
            ],
        })
        .unwrap();
        assert_eq!(
            value,
            json!({"type": "announcements", "events": [
                {"kind": "fastest_lap", "lane": 1, "time_ms": 1705},
                {"kind": "race_over", "winner": null},
            ]})
        );
    }

    #[test]
    fn reads_the_session_kind() {
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "select_kind", "kind": "qualifying"})).unwrap();
        assert_eq!(
            message,
            ClientMessage::SelectKind {
                kind: SessionKind::Qualifying
            }
        );
        let message: ClientMessage = serde_json::from_value(json!({"type": "end_run"})).unwrap();
        assert_eq!(message, ClientMessage::EndRun);
    }

    #[test]
    fn writes_errors() {
        let value = serde_json::to_value(ServerMessage::Error {
            code: ErrorCode::NotAllowed,
        })
        .unwrap();
        assert_eq!(value, json!({"type": "error", "code": "not_allowed"}));
        let value = serde_json::to_value(ServerMessage::Error {
            code: ErrorCode::Unauthorized,
        })
        .unwrap();
        assert_eq!(value, json!({"type": "error", "code": "unauthorized"}));
    }
}
