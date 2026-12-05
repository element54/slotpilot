//! Track and race profiles: their JSON file format and its validation.
//!
//! A profile file holds one profile. Its identifier is the file name
//! without `.json`. Every file names its format and format version, so
//! later versions can still read it.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slotpilot_core::{
    FinishRule, FirstPass, LaneSettings, PauseRules, RaceClockOnPause, RaceMode, RaceRules,
    RunningLapOnPause, TrackSettings,
};

pub const TRACK_FORMAT: &str = "slotpilot.track";
pub const RACE_FORMAT: &str = "slotpilot.race";
pub const FORMAT_VERSION: u32 = 1;
pub const MAX_LANES: usize = 8;

/// A track profile, checked and ready to use.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackProfile {
    pub id: String,
    pub name: String,
    pub grid: Grid,
    pub lanes: Vec<LaneProfile>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LaneProfile {
    /// `None` shows the lane by its number, in the UI language.
    pub name: Option<String>,
    /// `#rrggbb`.
    pub color: String,
    pub min_lap: Duration,
}

/// Where the cars stand at the start, relative to start/finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grid {
    /// Just before the line: the first pass only starts timing.
    BeforeLine,
    /// Just past the line: the first pass completes lap 1.
    PastLine,
}

/// A race profile, checked and ready to use.
#[derive(Debug, Clone, PartialEq)]
pub struct RaceProfile {
    pub id: String,
    pub name: String,
    pub rules: RaceRules,
}

/// Why a profile file was not accepted. The messages are for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    /// Not valid JSON, or not the expected fields and types.
    Json(String),
    /// The file is not a profile of the expected kind.
    WrongFormat {
        expected: &'static str,
        found: String,
    },
    /// The file was written by a newer or unknown version.
    UnsupportedVersion(u32),
    /// The content breaks a rule, e.g. no lanes.
    Invalid(String),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProfileError::Json(message) => write!(f, "{message}"),
            ProfileError::WrongFormat { expected, found } => {
                write!(f, "format is \"{found}\", expected \"{expected}\"")
            }
            ProfileError::UnsupportedVersion(version) => {
                write!(f, "format version {version} is not supported")
            }
            ProfileError::Invalid(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for ProfileError {}

impl TrackProfile {
    /// Reads a track profile with the identifier `id` from JSON.
    pub fn from_json(id: &str, json: &str) -> Result<Self, ProfileError> {
        let file: TrackFile = read(json, TRACK_FORMAT)?;
        let name = required_name(&file.name)?;
        if file.lanes.is_empty() || file.lanes.len() > MAX_LANES {
            return Err(ProfileError::Invalid(format!(
                "a track has 1 to {MAX_LANES} lanes, not {}",
                file.lanes.len()
            )));
        }
        let lanes = file
            .lanes
            .iter()
            .enumerate()
            .map(|(index, lane)| {
                let number = index + 1;
                Ok(LaneProfile {
                    name: lane
                        .name
                        .as_deref()
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned),
                    color: color(&lane.color)
                        .ok_or_else(|| invalid(format!("lane {number}: color is not #rrggbb")))?,
                    min_lap: positive_seconds(lane.min_lap_s).ok_or_else(|| {
                        invalid(format!("lane {number}: min_lap_s must be above 0"))
                    })?,
                })
            })
            .collect::<Result<_, ProfileError>>()?;
        Ok(TrackProfile {
            id: id.to_owned(),
            name,
            grid: file.grid,
            lanes,
        })
    }

    /// The profile as a JSON file.
    pub fn to_json(&self) -> String {
        write(&TrackFile {
            format: TRACK_FORMAT.to_owned(),
            version: FORMAT_VERSION,
            name: self.name.clone(),
            grid: self.grid,
            lanes: self
                .lanes
                .iter()
                .map(|lane| LaneFile {
                    name: lane.name.clone(),
                    color: lane.color.clone(),
                    min_lap_s: lane.min_lap.as_secs_f64(),
                })
                .collect(),
        })
    }

    /// The settings the race logic needs.
    pub fn settings(&self) -> TrackSettings {
        TrackSettings {
            first_pass: match self.grid {
                Grid::BeforeLine => FirstPass::StartsTiming,
                Grid::PastLine => FirstPass::CompletesLap,
            },
            lanes: self
                .lanes
                .iter()
                .map(|lane| LaneSettings {
                    min_lap: lane.min_lap,
                })
                .collect(),
        }
    }
}

impl RaceProfile {
    /// Reads a race profile with the identifier `id` from JSON.
    pub fn from_json(id: &str, json: &str) -> Result<Self, ProfileError> {
        let file: RaceFile = read(json, RACE_FORMAT)?;
        let name = required_name(&file.name)?;
        let mode = match file.mode {
            ModeFile::Laps { laps: 0 } => return Err(invalid("laps must be at least 1")),
            ModeFile::Laps { laps } => RaceMode::Laps(laps),
            ModeFile::Time { duration_s } => RaceMode::Time(
                positive_seconds(duration_s)
                    .ok_or_else(|| invalid("duration_s must be above 0"))?,
            ),
        };
        Ok(RaceProfile {
            id: id.to_owned(),
            name,
            rules: RaceRules {
                mode,
                finish_rule: match file.finish {
                    FinishFile::EachDriver => FinishRule::EachDriver,
                    FinishFile::AfterLeader => FinishRule::AfterLeader,
                },
                pause: PauseRules {
                    running_lap: match file.pause.running_lap {
                        RunningLapFile::Continue => RunningLapOnPause::Continue,
                        RunningLapFile::Restart => RunningLapOnPause::Restart,
                    },
                    race_clock: match file.pause.race_clock {
                        RaceClockFile::Runs => RaceClockOnPause::Runs,
                        RaceClockFile::Stops => RaceClockOnPause::Stops,
                    },
                },
            },
        })
    }

    /// The profile as a JSON file.
    pub fn to_json(&self) -> String {
        let rules = &self.rules;
        write(&RaceFile {
            format: RACE_FORMAT.to_owned(),
            version: FORMAT_VERSION,
            name: self.name.clone(),
            mode: match rules.mode {
                RaceMode::Laps(laps) => ModeFile::Laps { laps },
                RaceMode::Time(duration) => ModeFile::Time {
                    duration_s: duration.as_secs_f64(),
                },
            },
            finish: match rules.finish_rule {
                FinishRule::EachDriver => FinishFile::EachDriver,
                FinishRule::AfterLeader => FinishFile::AfterLeader,
            },
            pause: PauseFile {
                running_lap: match rules.pause.running_lap {
                    RunningLapOnPause::Continue => RunningLapFile::Continue,
                    RunningLapOnPause::Restart => RunningLapFile::Restart,
                },
                race_clock: match rules.pause.race_clock {
                    RaceClockOnPause::Runs => RaceClockFile::Runs,
                    RaceClockOnPause::Stops => RaceClockFile::Stops,
                },
            },
        })
    }
}

// --- The file layout -------------------------------------------------------

/// The fields every profile file starts with.
#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackFile {
    format: String,
    version: u32,
    name: String,
    grid: Grid,
    lanes: Vec<LaneFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LaneFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    color: String,
    min_lap_s: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RaceFile {
    format: String,
    version: u32,
    name: String,
    mode: ModeFile,
    finish: FinishFile,
    pause: PauseFile,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ModeFile {
    Laps { laps: usize },
    Time { duration_s: f64 },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FinishFile {
    EachDriver,
    AfterLeader,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PauseFile {
    running_lap: RunningLapFile,
    race_clock: RaceClockFile,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RunningLapFile {
    Continue,
    Restart,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RaceClockFile {
    Runs,
    Stops,
}

/// Checks format and version, then reads the whole file.
fn read<T: serde::de::DeserializeOwned>(
    json: &str,
    expected: &'static str,
) -> Result<T, ProfileError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| ProfileError::Json(error.to_string()))?;
    let header =
        Header::deserialize(&value).map_err(|error| ProfileError::Json(error.to_string()))?;
    if header.format != expected {
        return Err(ProfileError::WrongFormat {
            expected,
            found: header.format,
        });
    }
    if header.version != FORMAT_VERSION {
        return Err(ProfileError::UnsupportedVersion(header.version));
    }
    T::deserialize(value).map_err(|error| ProfileError::Json(error.to_string()))
}

fn write(file: &impl Serialize) -> String {
    // Plain data with string keys: serializing cannot fail.
    let mut json = serde_json::to_string_pretty(file).expect("profile serializes");
    json.push('\n');
    json
}

fn invalid(message: impl Into<String>) -> ProfileError {
    ProfileError::Invalid(message.into())
}

fn required_name(name: &str) -> Result<String, ProfileError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid("name must not be empty"));
    }
    Ok(name.to_owned())
}

/// `#rrggbb` in lower case, or `None` if `text` is no such colour.
fn color(text: &str) -> Option<String> {
    let hex = text.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| text.to_lowercase())
}

/// Seconds as a duration, rounded to milliseconds; `None` unless above 0.
fn positive_seconds(seconds: f64) -> Option<Duration> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }
    let millis = (seconds * 1_000.0).round();
    (millis >= 1.0 && millis < u64::MAX as f64).then(|| Duration::from_millis(millis as u64))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn track_json() -> Value {
        json!({
            "format": "slotpilot.track",
            "version": 1,
            "name": "Home track",
            "grid": "past_line",
            "lanes": [
                {"name": "Left", "color": "#3b82f6", "min_lap_s": 1.5},
                {"color": "#EF4444", "min_lap_s": 2},
            ],
        })
    }

    fn race_json() -> Value {
        json!({
            "format": "slotpilot.race",
            "version": 1,
            "name": "Short lap race",
            "mode": {"kind": "laps", "laps": 10},
            "finish": "after_leader",
            "pause": {"running_lap": "restart", "race_clock": "stops"},
        })
    }

    fn track(value: Value) -> Result<TrackProfile, ProfileError> {
        TrackProfile::from_json("home", &value.to_string())
    }

    fn race(value: Value) -> Result<RaceProfile, ProfileError> {
        RaceProfile::from_json("short", &value.to_string())
    }

    fn invalid(result: Result<impl fmt::Debug, ProfileError>) -> bool {
        matches!(result, Err(ProfileError::Invalid(_)))
    }

    #[test]
    fn reads_a_track_profile() {
        let profile = track(track_json()).unwrap();
        assert_eq!(profile.id, "home");
        assert_eq!(profile.name, "Home track");
        assert_eq!(profile.grid, Grid::PastLine);
        assert_eq!(
            profile.lanes,
            [
                LaneProfile {
                    name: Some("Left".into()),
                    color: "#3b82f6".into(),
                    min_lap: Duration::from_millis(1_500),
                },
                LaneProfile {
                    name: None,
                    color: "#ef4444".into(),
                    min_lap: Duration::from_secs(2),
                },
            ]
        );
    }

    #[test]
    fn track_profile_gives_race_settings() {
        let settings = track(track_json()).unwrap().settings();
        assert_eq!(settings.first_pass, FirstPass::CompletesLap);
        assert_eq!(
            settings.lanes,
            [
                LaneSettings {
                    min_lap: Duration::from_millis(1_500)
                },
                LaneSettings {
                    min_lap: Duration::from_secs(2)
                },
            ]
        );
        let mut before = track_json();
        before["grid"] = json!("before_line");
        assert_eq!(
            track(before).unwrap().settings().first_pass,
            FirstPass::StartsTiming
        );
    }

    #[test]
    fn rejects_files_that_are_not_track_profiles() {
        assert!(matches!(
            TrackProfile::from_json("x", "not json"),
            Err(ProfileError::Json(_))
        ));
        assert!(matches!(
            track(race_json()),
            Err(ProfileError::WrongFormat { .. })
        ));
        let mut newer = track_json();
        newer["version"] = json!(2);
        assert_eq!(track(newer), Err(ProfileError::UnsupportedVersion(2)));
    }

    #[test]
    fn rejects_unknown_fields_to_catch_typos() {
        let mut value = track_json();
        value["lanes"][0]["min_lap"] = json!(1.5);
        assert!(matches!(track(value), Err(ProfileError::Json(_))));
    }

    #[test]
    fn rejects_invalid_track_profiles() {
        let mut no_name = track_json();
        no_name["name"] = json!("  ");
        assert!(invalid(track(no_name)));

        let mut no_lanes = track_json();
        no_lanes["lanes"] = json!([]);
        assert!(invalid(track(no_lanes)));

        let mut nine_lanes = track_json();
        nine_lanes["lanes"] = json!(vec![json!({"color": "#000000", "min_lap_s": 1}); 9]);
        assert!(invalid(track(nine_lanes)));

        for color in ["red", "#12345", "#1234567", "#12345g"] {
            let mut value = track_json();
            value["lanes"][0]["color"] = json!(color);
            assert!(invalid(track(value)), "{color}");
        }

        for min_lap in [0.0, -1.0] {
            let mut value = track_json();
            value["lanes"][0]["min_lap_s"] = json!(min_lap);
            assert!(invalid(track(value)), "{min_lap}");
        }
    }

    #[test]
    fn reads_a_race_profile() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.id, "short");
        assert_eq!(profile.name, "Short lap race");
        assert_eq!(
            profile.rules,
            RaceRules {
                mode: RaceMode::Laps(10),
                finish_rule: FinishRule::AfterLeader,
                pause: PauseRules {
                    running_lap: RunningLapOnPause::Restart,
                    race_clock: RaceClockOnPause::Stops,
                },
            }
        );
    }

    #[test]
    fn reads_a_time_race_profile() {
        let mut value = race_json();
        value["mode"] = json!({"kind": "time", "duration_s": 300});
        value["finish"] = json!("each_driver");
        value["pause"] = json!({"running_lap": "continue", "race_clock": "runs"});
        let rules = race(value).unwrap().rules;
        assert_eq!(rules.mode, RaceMode::Time(Duration::from_secs(300)));
        assert_eq!(rules.finish_rule, FinishRule::EachDriver);
        assert_eq!(rules.pause.running_lap, RunningLapOnPause::Continue);
        assert_eq!(rules.pause.race_clock, RaceClockOnPause::Runs);
    }

    #[test]
    fn rejects_invalid_race_profiles() {
        assert!(matches!(
            race(track_json()),
            Err(ProfileError::WrongFormat { .. })
        ));
        let mut no_laps = race_json();
        no_laps["mode"] = json!({"kind": "laps", "laps": 0});
        assert!(invalid(race(no_laps)));
        let mut no_time = race_json();
        no_time["mode"] = json!({"kind": "time", "duration_s": 0});
        assert!(invalid(race(no_time)));
    }

    #[test]
    fn profiles_survive_writing_and_reading() {
        let track_profile = track(track_json()).unwrap();
        let written = track_profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(track_profile));

        let race_profile = race(race_json()).unwrap();
        let written = race_profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(race_profile));
    }
}
