//! The race profile: its mode, finish, pause, practice, qualifying and
//! ranking, read from and written to its file; the other sections are in
//! the modules beside this one.

use std::time::Duration;

use super::driver_changes::{
    DriverChangeSettings, DriverChangesFile, driver_change_settings, driver_changes_file,
};
use super::driving_style::{DrivingStyleFile, driving_style, driving_style_file};
use super::fuel::{FuelFile, fuel_file, fuel_rules};
use super::penalties::{PenaltiesFile, PenaltySettings, penalties_file, penalty_settings};
use super::pit_stops::{PitStopSettings, PitStopsFile, pit_stop_settings, pit_stops_file};
use super::race_format::{
    KnockoutFile, MeetingFormatFile, PursuitFile, PursuitOrderFile, knockout_file, knockout_rules,
    pursuit_rules,
};
use super::race_start::{OccasionFile, StartLightSettings, StartLightsFile, start_lights};
use super::tires::{RainFile, TiresFile, tires_and_rain, tires_and_rain_files};
use super::uuid::file_uuid;
use super::{ProfileError, invalid, positive_seconds, present, read, required_name, write};
use crate::scale::{SCALES, valid_scale};
use crate::uuids::Uuid;
use serde::{Deserialize, Serialize};
use slotpilot_core::{
    FinishRule, MAX_LANES, MeetingFormat, MeetingRules, PauseRules, PracticeEnd, PracticeRanking,
    PracticeRules, PursuitOrder, PursuitRules, QualifyingLength, QualifyingRules, RaceClockOnPause,
    RaceMode, RaceRules, Ranking, RunningLapOnPause, TimeEnd,
};

pub const RACE_FORMAT: &str = "slotpilot.race";
/// The format version of race profiles, apart from the track profiles'.
pub const RACE_FORMAT_VERSION: u32 = 1;

/// A race profile, checked and ready to use. Besides the race, it says how
/// practice and qualifying run; they use the race's pause rules.
#[derive(Debug, Clone, PartialEq)]
pub struct RaceProfile {
    pub id: String,
    /// Which profile it is, also in another installation and under another
    /// name; [`ProfileDir`](crate::ProfileDir) gives every profile it loads
    /// or writes one. `None` only for one not from there.
    pub uuid: Option<Uuid>,
    pub name: String,
    pub rules: RaceRules,
    pub practice: PracticeSettings,
    pub qualifying: QualifyingSettings,
    /// How a race with more drivers than lanes is driven in heats; `None`
    /// for one driver per lane.
    pub meeting: Option<MeetingFormat>,
    /// When start lights count down to the start; `None`: never, every
    /// start is at once.
    pub start_lights: Option<StartLightSettings>,
    /// Penalties race control picks from, and those given automatically.
    /// How a stop-and-go is served is in `rules.stop_and_go`.
    pub penalties: PenaltySettings,
    /// The scale every car of a race under this profile has, as the
    /// denominator of 1:n, for speeds scaled up; `None`: each car's own.
    pub scale: Option<u32>,
    /// Which stops count as pit stops, and how many a race (each heat of a
    /// race in heats) allows and asks for.
    pub pit_stops: PitStopSettings,
    /// How the drivers of a team take turns in a race.
    pub driver_changes: DriverChangeSettings,
    /// How long after a driver finished their lane loses its power while
    /// others still drive; `None`: it keeps it.
    pub lane_off_at_finish: Option<Duration>,
    /// Whether race control hears of a lane's start/finish sensor that
    /// bounces, as the track profile's `sensor_bounce` says; on by default.
    pub sensor_bounce_notice: bool,
    /// A pursuit start, where every lane gets its green at a time of its
    /// own from the qualifying; `None`: everyone starts together. Only a
    /// lap race of one run, ranked by distance and without knock-outs.
    pub pursuit: Option<PursuitRules>,
    /// Whether the start buttons at the track start a race or a heat only
    /// once every lane with a driver and a ready button is ready; race
    /// control may still start, after asking. Off by default.
    pub start_when_ready: bool,
}

/// The longest a lane may keep its power after its driver finished, in
/// seconds, with [`RaceProfile::lane_off_at_finish`].
const MAX_LANE_OFF_DELAY_S: f64 = 60.0;

/// How practice runs. Default: ranked by best lap, open-ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PracticeSettings {
    pub ranking: PracticeRanking,
    pub end: PracticeEnd,
}

impl Default for PracticeSettings {
    fn default() -> Self {
        Self {
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::Open,
        }
    }
}

/// How qualifying runs. Default: 2 minutes, everyone at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualifyingSettings {
    pub length: QualifyingLength,
    pub style: QualifyingStyle,
}

impl Default for QualifyingSettings {
    fn default() -> Self {
        Self {
            length: QualifyingLength::Time(Duration::from_secs(120)),
            style: QualifyingStyle::Simultaneous,
        }
    }
}

/// Who drives when in qualifying; the participants come from the lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingStyle {
    /// Everyone once: at the same time, each on their own lane, or in
    /// groups if there are more than lanes.
    Simultaneous,
    /// In groups, everyone once on every lane; the best lap of all counts.
    EveryLane,
    /// One after another, all on `lane` (counting from 0).
    OneAtATime { lane: usize },
}

impl RaceProfile {
    /// Reads a race profile with the identifier `id` from JSON.
    pub fn from_json(id: &str, json: &str) -> Result<Self, ProfileError> {
        let file: RaceFile = read(json, RACE_FORMAT, RACE_FORMAT_VERSION)?;
        let name = required_name(&file.name)?;
        let mode = match file.mode {
            ModeFile::Laps { laps: 0 } => return Err(invalid("laps must be at least 1")),
            ModeFile::Laps { laps } => RaceMode::Laps(laps),
            ModeFile::Time { duration_s } => RaceMode::Time(
                positive_seconds(duration_s)
                    .ok_or_else(|| invalid("duration_s must be above 0"))?,
            ),
        };
        let practice = PracticeSettings {
            ranking: match file.practice.ranking {
                RankingFile::BestLap => PracticeRanking::BestLap,
                RankingFile::Laps => PracticeRanking::Laps,
            },
            end: match file.practice.time_limit_s {
                None => PracticeEnd::Open,
                Some(seconds) => PracticeEnd::TimeLimit(
                    positive_seconds(seconds)
                        .ok_or_else(|| invalid("practice: time_limit_s must be above 0"))?,
                ),
            },
        };
        let qualifying = QualifyingSettings {
            length: match file.qualifying.length {
                ModeFile::Laps { laps: 0 } => {
                    return Err(invalid("qualifying: laps must be at least 1"));
                }
                ModeFile::Laps { laps } => QualifyingLength::Laps(laps),
                ModeFile::Time { duration_s } => QualifyingLength::Time(
                    positive_seconds(duration_s)
                        .ok_or_else(|| invalid("qualifying: duration_s must be above 0"))?,
                ),
            },
            style: match (file.qualifying.format, file.qualifying.lane) {
                (StyleFile::Simultaneous, None) => QualifyingStyle::Simultaneous,
                (StyleFile::EveryLane, None) => QualifyingStyle::EveryLane,
                (StyleFile::OneAtATime, Some(lane)) if (1..=MAX_LANES).contains(&lane) => {
                    QualifyingStyle::OneAtATime { lane: lane - 1 }
                }
                (StyleFile::OneAtATime, _) => {
                    return Err(invalid(format!(
                        "qualifying: one_at_a_time needs a lane from 1 to {MAX_LANES}"
                    )));
                }
                (StyleFile::Simultaneous | StyleFile::EveryLane, Some(_)) => {
                    return Err(invalid("qualifying: lane is only for one_at_a_time"));
                }
            },
        };
        let meeting = file.meeting.map(MeetingFormat::try_from).transpose()?;
        let fuel = file.fuel.map(fuel_rules).transpose()?;
        let (tires, rain) = tires_and_rain(file.tires, file.rain)?;
        let (stop_and_go, penalties) = penalty_settings(file.penalties)?;
        let pit_stops = pit_stop_settings(file.pit_stops)?;
        let driving_style = file
            .driving_style
            .map(|style| driving_style(style, pit_stops.min_stand))
            .transpose()?
            .flatten();
        let driver_changes = driver_change_settings(file.driver_changes)?;
        if file.scale.is_some_and(|scale| !valid_scale(scale)) {
            return Err(invalid(format!(
                "scale must be from {} to {}",
                SCALES.start(),
                SCALES.end()
            )));
        }
        let lane_off_at_finish = file
            .lane_off_at_finish
            .map(|section| lane_off_delay(section.delay_s))
            .transpose()?;
        let ranking = match file.ranking {
            RaceRankingFile::Distance => Ranking::Distance,
            RaceRankingFile::Consistency => Ranking::Consistency,
        };
        if meeting == Some(MeetingFormat::Bracket) && ranking != Ranking::Distance {
            return Err(invalid(
                "meeting: a tournament bracket decides its duels by distance",
            ));
        }
        let knockout = file
            .knockout
            .map(|section| knockout_rules(section, meeting.as_ref(), ranking))
            .transpose()?;
        let pursuit = file
            .pursuit
            .map(|section| pursuit_rules(section, mode, meeting.as_ref(), ranking, knockout))
            .transpose()?;
        Ok(RaceProfile {
            start_when_ready: file.start_when_ready,
            pursuit,
            lane_off_at_finish,
            sensor_bounce_notice: file.sensor_bounce_notice,
            penalties,
            pit_stops,
            driver_changes,
            scale: file.scale,
            id: id.to_owned(),
            uuid: file_uuid(file.uuid.as_deref())?,
            name,
            practice,
            qualifying,
            meeting,
            start_lights: file.start_lights.map(start_lights).transpose()?,
            rules: RaceRules {
                stop_and_go,
                knockout,
                ranking,
                mode,
                finish_rule: match file.finish {
                    FinishFile::EachDriver => FinishRule::EachDriver,
                    FinishFile::AfterLeader => FinishRule::AfterLeader,
                },
                time_end: match file.time_end {
                    TimeEndFile::FinishLap => TimeEnd::FinishLap,
                    TimeEndFile::MetreLap => TimeEnd::MetreLap,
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
                fuel,
                tires,
                rain,
                driving_style,
            },
        })
    }

    /// The rules for practice under this profile.
    pub fn practice_rules(&self) -> PracticeRules {
        PracticeRules {
            driving_style: self.rules.driving_style.clone(),
            ranking: self.practice.ranking,
            end: self.practice.end,
            pause: self.rules.pause,
            fuel: self.rules.fuel.clone(),
            tires: self.rules.tires.clone(),
            rain: self.rules.rain.clone(),
        }
    }

    /// The rules for qualifying under this profile; who drives comes from
    /// [`QualifyingSettings::style`] and the lanes.
    pub fn qualifying_rules(&self) -> QualifyingRules {
        QualifyingRules {
            length: self.qualifying.length,
            pause: self.rules.pause,
        }
    }

    /// The rules of a race with more drivers than lanes, if the profile
    /// drives one in heats.
    pub fn meeting_rules(&self) -> Option<MeetingRules> {
        self.meeting.map(|format| MeetingRules {
            race: self.rules.clone(),
            format,
        })
    }

    /// The profile as a JSON file.
    pub fn to_json(&self) -> String {
        write(&self.file())
    }

    /// What the profile says, as its file without the UUID: the same for
    /// two that differ only in their id and UUID, such as the default
    /// profiles of two installations. To compare profiles both read by this
    /// version, whose form of the file it has.
    pub fn content(&self) -> String {
        let mut file = self.file();
        file.uuid = None;
        write(&file)
    }

    fn file(&self) -> RaceFile {
        let rules = &self.rules;
        let (tires, rain) = tires_and_rain_files(rules.tires.clone(), rules.rain.clone());
        RaceFile {
            format: RACE_FORMAT.to_owned(),
            version: RACE_FORMAT_VERSION,
            uuid: self.uuid.map(|uuid| uuid.to_string()),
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
            time_end: match rules.time_end {
                TimeEnd::FinishLap => TimeEndFile::FinishLap,
                TimeEnd::MetreLap => TimeEndFile::MetreLap,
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
            practice: PracticeFile {
                ranking: match self.practice.ranking {
                    PracticeRanking::BestLap => RankingFile::BestLap,
                    PracticeRanking::Laps => RankingFile::Laps,
                },
                time_limit_s: match self.practice.end {
                    PracticeEnd::Open => None,
                    PracticeEnd::TimeLimit(limit) => Some(limit.as_secs_f64()),
                },
            },
            qualifying: QualifyingFile {
                length: match self.qualifying.length {
                    QualifyingLength::Laps(laps) => ModeFile::Laps { laps },
                    QualifyingLength::Time(duration) => ModeFile::Time {
                        duration_s: duration.as_secs_f64(),
                    },
                },
                format: match self.qualifying.style {
                    QualifyingStyle::Simultaneous => StyleFile::Simultaneous,
                    QualifyingStyle::EveryLane => StyleFile::EveryLane,
                    QualifyingStyle::OneAtATime { .. } => StyleFile::OneAtATime,
                },
                lane: match self.qualifying.style {
                    QualifyingStyle::Simultaneous | QualifyingStyle::EveryLane => None,
                    QualifyingStyle::OneAtATime { lane } => Some(lane + 1),
                },
            },
            meeting: self.meeting.map(MeetingFormatFile::from),
            fuel: rules.fuel.clone().map(fuel_file),
            tires,
            rain,
            driving_style: rules.driving_style.clone().map(driving_style_file),
            start_lights: self.start_lights.map(|lights| StartLightsFile {
                race: OccasionFile::of(lights.race),
                qualifying: OccasionFile::of(lights.qualifying),
                resume: OccasionFile::of(lights.resume),
                power: lights.power,
                false_start: lights.false_start,
                roll_out_s: lights.roll_out.as_secs_f64(),
            }),
            penalties: penalties_file(rules.stop_and_go, &self.penalties),
            scale: self.scale,
            pit_stops: pit_stops_file(self.pit_stops),
            driver_changes: driver_changes_file(self.driver_changes),
            lane_off_at_finish: self.lane_off_at_finish.map(|delay| LaneOffFile {
                delay_s: delay.as_secs_f64(),
            }),
            sensor_bounce_notice: self.sensor_bounce_notice,
            start_when_ready: self.start_when_ready,
            ranking: match rules.ranking {
                Ranking::Distance => RaceRankingFile::Distance,
                Ranking::Consistency => RaceRankingFile::Consistency,
            },
            knockout: rules.knockout.map(knockout_file),
            pursuit: self.pursuit.map(|rules| PursuitFile {
                order: match rules.order {
                    PursuitOrder::Pursuit => PursuitOrderFile::Pursuit,
                    PursuitOrder::Handicap => PursuitOrderFile::Handicap,
                },
                max_gap_s: rules.max_gap.as_secs_f64(),
            }),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RaceFile {
    format: String,
    version: u32,
    /// Files from before profiles had one lack it; never `null`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    uuid: Option<String>,
    name: String,
    mode: ModeFile,
    finish: FinishFile,
    /// Written only for the metre lap, so that a file without it (from
    /// before it existed) finishes the lap as it always did.
    #[serde(default, skip_serializing_if = "TimeEndFile::is_finish_lap")]
    time_end: TimeEndFile,
    pause: PauseFile,
    #[serde(default)]
    practice: PracticeFile,
    #[serde(default)]
    qualifying: QualifyingFile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meeting: Option<MeetingFormatFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fuel: Option<FuelFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tires: Option<TiresFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rain: Option<RainFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    driving_style: Option<DrivingStyleFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start_lights: Option<StartLightsFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    penalties: Option<PenaltiesFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scale: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pit_stops: Option<PitStopsFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    driver_changes: Option<DriverChangesFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lane_off_at_finish: Option<LaneOffFile>,
    /// Written only when off.
    #[serde(default = "on", skip_serializing_if = "is_on")]
    sensor_bounce_notice: bool,
    /// Written only when on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    start_when_ready: bool,
    /// Written only for a consistency race.
    #[serde(default, skip_serializing_if = "RaceRankingFile::is_distance")]
    ranking: RaceRankingFile,
    /// Left out for a race to its goal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    knockout: Option<KnockoutFile>,
    /// Left out while everyone starts together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pursuit: Option<PursuitFile>,
}

/// What a time race does when its time runs out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TimeEndFile {
    #[default]
    FinishLap,
    MetreLap,
}

impl TimeEndFile {
    fn is_finish_lap(&self) -> bool {
        *self == TimeEndFile::FinishLap
    }
}

/// What places the drivers of a race.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RaceRankingFile {
    #[default]
    Distance,
    Consistency,
}

impl RaceRankingFile {
    fn is_distance(&self) -> bool {
        *self == RaceRankingFile::Distance
    }
}

pub(super) fn on() -> bool {
    true
}

fn is_on(value: &bool) -> bool {
    *value
}

/// Switching a lane off once its driver finished; left out while the lanes
/// keep their power.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LaneOffFile {
    #[serde(default = "default_lane_off_delay_s")]
    delay_s: f64,
}

fn default_lane_off_delay_s() -> f64 {
    2.0
}

/// The delay of [`RaceProfile::lane_off_at_finish`], rounded to
/// milliseconds; 0 is at once.
fn lane_off_delay(seconds: f64) -> Result<Duration, ProfileError> {
    if !(0.0..=MAX_LANE_OFF_DELAY_S).contains(&seconds) {
        return Err(invalid(format!(
            "lane_off_at_finish: delay_s must be from 0 to {MAX_LANE_OFF_DELAY_S}"
        )));
    }
    Ok(Duration::from_millis((seconds * 1_000.0).round() as u64))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PracticeFile {
    #[serde(default = "best_lap")]
    ranking: RankingFile,
    /// Seconds; without it, practice is open-ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    time_limit_s: Option<f64>,
}

impl Default for PracticeFile {
    fn default() -> Self {
        Self {
            ranking: RankingFile::BestLap,
            time_limit_s: None,
        }
    }
}

fn best_lap() -> RankingFile {
    RankingFile::BestLap
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RankingFile {
    BestLap,
    Laps,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QualifyingFile {
    #[serde(default = "two_minutes")]
    length: ModeFile,
    #[serde(default = "simultaneous")]
    format: StyleFile,
    /// The lane of one-at-a-time qualifying, counting from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lane: Option<usize>,
}

impl Default for QualifyingFile {
    fn default() -> Self {
        Self {
            length: two_minutes(),
            format: StyleFile::Simultaneous,
            lane: None,
        }
    }
}

fn two_minutes() -> ModeFile {
    ModeFile::Time { duration_s: 120.0 }
}

fn simultaneous() -> StyleFile {
    StyleFile::Simultaneous
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StyleFile {
    /// Everyone once, in groups if there are more than lanes: the name is
    /// from when only as many as lanes could drive.
    Simultaneous,
    EveryLane,
    OneAtATime,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum ModeFile {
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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::profile::test_support::{invalid, race, race_json, track, track_json};
    use crate::profile::{MiniRace, TrackProfile};

    #[test]
    fn reads_a_race_profile() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.id, "short");
        assert_eq!(profile.name, "Short lap race");
        assert_eq!(
            profile.rules,
            RaceRules {
                driving_style: None,
                tires: None,
                rain: None,
                stop_and_go: Default::default(),
                ranking: Default::default(),
                knockout: None,
                mode: RaceMode::Laps(10),
                finish_rule: FinishRule::AfterLeader,
                time_end: Default::default(),
                pause: PauseRules {
                    running_lap: RunningLapOnPause::Restart,
                    race_clock: RaceClockOnPause::Stops,
                },
                fuel: None,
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
    fn a_time_race_finishes_the_lap_unless_it_ends_with_the_metre_lap() {
        let mut value = race_json();
        value["mode"] = json!({"kind": "time", "duration_s": 300});
        let profile = race(value.clone()).unwrap();
        assert_eq!(profile.rules.time_end, TimeEnd::FinishLap);
        assert!(!profile.to_json().contains("time_end"));
        value["time_end"] = json!("finish_lap");
        assert_eq!(race(value.clone()).unwrap(), profile);
        value["time_end"] = json!("metre_lap");
        let profile = race(value.clone()).unwrap();
        assert_eq!(profile.rules.time_end, TimeEnd::MetreLap);
        assert!(profile.rules.ends_with_metre_lap());
        let written = profile.to_json();
        assert!(written.contains("\"time_end\": \"metre_lap\""), "{written}");
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        value["time_end"] = json!("stop");
        assert!(race(value).is_err());
        // A lap race takes it and has no use for it.
        let mut value = race_json();
        value["time_end"] = json!("metre_lap");
        assert!(!race(value).unwrap().rules.ends_with_metre_lap());
        // Mini races finish the lap.
        let mini = MiniRace {
            length: crate::profile::MiniLength::Time { duration_s: 60.0 },
            ..MiniRace::default()
        };
        assert_eq!(mini.profile().unwrap().rules.time_end, TimeEnd::FinishLap);
    }

    #[test]
    fn practice_and_qualifying_have_defaults() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.practice, PracticeSettings::default());
        assert_eq!(profile.practice.ranking, PracticeRanking::BestLap);
        assert_eq!(profile.practice.end, PracticeEnd::Open);
        assert_eq!(
            profile.qualifying.length,
            QualifyingLength::Time(Duration::from_secs(120))
        );
        assert_eq!(profile.qualifying.style, QualifyingStyle::Simultaneous);
    }

    #[test]
    fn reads_practice_and_qualifying_settings() {
        let mut value = race_json();
        value["practice"] = json!({"ranking": "laps", "time_limit_s": 600});
        value["qualifying"] = json!({
            "length": {"kind": "laps", "laps": 5},
            "format": "one_at_a_time",
            "lane": 2,
        });
        let profile = race(value).unwrap();
        assert_eq!(profile.practice.ranking, PracticeRanking::Laps);
        assert_eq!(
            profile.practice.end,
            PracticeEnd::TimeLimit(Duration::from_secs(600))
        );
        assert_eq!(profile.qualifying.length, QualifyingLength::Laps(5));
        // Lanes count from 1 in the file, from 0 in the program.
        assert_eq!(
            profile.qualifying.style,
            QualifyingStyle::OneAtATime { lane: 1 }
        );
        // The race's pause rules apply to practice and qualifying too.
        assert_eq!(profile.practice_rules().pause, profile.rules.pause);
        assert_eq!(profile.qualifying_rules().pause, profile.rules.pause);
        assert_eq!(profile.qualifying_rules().length, QualifyingLength::Laps(5));
    }

    #[test]
    fn the_scale_is_optional_and_written_back() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.scale, None);
        assert!(!profile.to_json().contains("scale"));
        let mut value = race_json();
        value["scale"] = json!(32);
        let profile = race(value).unwrap();
        assert_eq!(profile.scale, Some(32));
        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(written["scale"], json!(32));
        for scale in [json!(0), json!(1001), json!(24.5), json!("1:32")] {
            let mut value = race_json();
            value["scale"] = scale.clone();
            assert!(race(value).is_err(), "{scale}");
        }
    }

    #[test]
    fn lanes_keep_their_power_at_the_finish_by_default() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.lane_off_at_finish, None);
        assert!(!profile.to_json().contains("lane_off_at_finish"));
    }

    #[test]
    fn reads_when_a_lane_is_switched_off_at_the_finish() {
        for (section, delay) in [
            (json!({}), 2_000),
            (json!({"delay_s": 0}), 0),
            (json!({"delay_s": 3.5}), 3_500),
            (json!({"delay_s": 60}), 60_000),
        ] {
            let mut value = race_json();
            value["lane_off_at_finish"] = section;
            let profile = race(value).unwrap();
            assert_eq!(
                profile.lane_off_at_finish,
                Some(Duration::from_millis(delay))
            );
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
        for wrong in [-0.1, 60.1] {
            let mut value = race_json();
            value["lane_off_at_finish"] = json!({"delay_s": wrong});
            assert!(invalid(race(value)), "{wrong}");
        }
    }

    #[test]
    fn profiles_survive_writing_and_reading() {
        let track_profile = track(track_json()).unwrap();
        let written = track_profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(track_profile));

        let race_profile = race(race_json()).unwrap();
        let written = race_profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(race_profile));

        let mut value = race_json();
        value["practice"] = json!({"ranking": "laps", "time_limit_s": 90});
        value["qualifying"] = json!({
            "length": {"kind": "time", "duration_s": 60},
            "format": "one_at_a_time",
            "lane": 3,
        });
        let race_profile = race(value).unwrap();
        let written = race_profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(race_profile));
    }

    #[test]
    fn a_race_profile_notices_bouncing_sensors_by_default() {
        let profile = race(race_json()).unwrap();
        assert!(profile.sensor_bounce_notice);
        assert!(!profile.to_json().contains("sensor_bounce_notice"));
        let mut value = race_json();
        value["sensor_bounce_notice"] = json!(false);
        let profile = race(value).unwrap();
        assert!(!profile.sensor_bounce_notice);
        let written = profile.to_json();
        assert!(
            written.contains("\"sensor_bounce_notice\": false"),
            "{written}"
        );
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
    }

    #[test]
    fn a_race_profile_starts_without_waiting_for_ready_unless_it_says_so() {
        let profile = race(race_json()).unwrap();
        assert!(!profile.start_when_ready);
        assert!(!profile.to_json().contains("start_when_ready"));
        let mut value = race_json();
        value["start_when_ready"] = json!(true);
        let profile = race(value).unwrap();
        assert!(profile.start_when_ready);
        let written = profile.to_json();
        assert!(written.contains("\"start_when_ready\": true"), "{written}");
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["start_when_ready"] = json!(false);
        assert!(!race(value).unwrap().start_when_ready);
        let mut value = race_json();
        value["start_when_ready"] = json!("yes");
        assert!(race(value).is_err());
        let mini = MiniRace::default();
        assert!(!mini.profile().unwrap().start_when_ready);
    }

    #[test]
    fn a_race_profile_ranks_by_distance_unless_it_is_a_consistency_race() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.rules.ranking, Ranking::Distance);
        assert!(!profile.to_json().contains("\"ranking\": \"distance\""));
        let mut value = race_json();
        value["ranking"] = json!("consistency");
        let profile = race(value).unwrap();
        assert_eq!(profile.rules.ranking, Ranking::Consistency);
        assert_eq!(
            profile.meeting_rules().map(|rules| rules.race.ranking),
            profile.meeting.map(|_| Ranking::Consistency)
        );
        let written = profile.to_json();
        assert!(
            written.contains("\"ranking\": \"consistency\""),
            "{written}"
        );
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["ranking"] = json!("distance");
        assert_eq!(race(value).unwrap().rules.ranking, Ranking::Distance);
        let mut value = race_json();
        value["ranking"] = json!("fastest");
        assert!(race(value).is_err());
        let mini = MiniRace::default();
        assert_eq!(mini.profile().unwrap().rules.ranking, Ranking::Distance);
    }
}
