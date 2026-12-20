//! Which stops count as pit stops, and how many a race allows and asks for.

use std::time::Duration;

use super::penalties::{PenaltyFile, penalty, penalty_file};
use super::{ProfileError, invalid, positive_seconds};
use serde::{Deserialize, Serialize};
use slotpilot_core::Penalty;

/// Pit stops: every stop at a lane's refuel point (start/finish for lanes
/// that refuel there or nowhere) that lasts at least `min_stand` counts,
/// in every run. Races (each heat) may limit them and ask for some.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitStopSettings {
    pub min_stand: Duration,
    /// The most stops a driver may make, and what happens after.
    pub max: Option<PitLimit>,
    /// The stops a driver must make; each one missing at the finish or
    /// the end gives the penalty.
    pub min: Option<PitMinimum>,
}

impl Default for PitStopSettings {
    fn default() -> Self {
        Self {
            min_stand: Duration::from_secs(1),
            max: None,
            min: None,
        }
    }
}

/// At most `stops` pit stops; `then` for any stop after them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitLimit {
    pub stops: u32,
    pub then: PitExcess,
}

/// What a pit stop beyond the limit brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PitExcess {
    /// No more fuel once the limit is reached.
    NoRefuel,
    /// The penalty for each stop beyond it.
    Penalty(Penalty),
}

/// At least `stops` pit stops; `penalty` for each one missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitMinimum {
    pub stops: u32,
    pub penalty: Penalty,
}

/// Pit stops: what counts, and the limits of a race; left out while all
/// is the default.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PitStopsFile {
    #[serde(default = "default_min_stand")]
    min_stand_s: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max: Option<PitLimitFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min: Option<PitMinimumFile>,
}

fn default_min_stand() -> f64 {
    PitStopSettings::default().min_stand.as_secs_f64()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PitLimitFile {
    stops: u32,
    then: PitExcessFile,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum PitExcessFile {
    NoRefuel {},
    Penalty { penalty: PenaltyFile },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PitMinimumFile {
    stops: u32,
    penalty: PenaltyFile,
}

pub(super) fn pit_stop_settings(
    file: Option<PitStopsFile>,
) -> Result<PitStopSettings, ProfileError> {
    let Some(file) = file else {
        return Ok(PitStopSettings::default());
    };
    let min_stand = positive_seconds(file.min_stand_s)
        .ok_or_else(|| invalid("pit_stops: min_stand_s must be above 0"))?;
    let max = file
        .max
        .map(|max| {
            if max.stops == 0 {
                return Err(invalid("pit_stops: max: stops must be at least 1"));
            }
            let then = match max.then {
                PitExcessFile::NoRefuel {} => PitExcess::NoRefuel,
                PitExcessFile::Penalty { penalty: file } => {
                    PitExcess::Penalty(penalty(file, "pit_stops max")?)
                }
            };
            Ok(PitLimit {
                stops: max.stops,
                then,
            })
        })
        .transpose()?;
    let min = file
        .min
        .map(|min| {
            if min.stops == 0 {
                return Err(invalid("pit_stops: min: stops must be at least 1"));
            }
            Ok(PitMinimum {
                stops: min.stops,
                penalty: penalty(min.penalty, "pit_stops min")?,
            })
        })
        .transpose()?;
    if let (Some(max), Some(min)) = (max, min)
        && min.stops > max.stops
    {
        return Err(invalid("pit_stops: min: stops must not be more than max"));
    }
    Ok(PitStopSettings {
        min_stand,
        max,
        min,
    })
}

/// `None` when everything is the default, so the section is left out.
pub(super) fn pit_stops_file(settings: PitStopSettings) -> Option<PitStopsFile> {
    (settings != PitStopSettings::default()).then(|| PitStopsFile {
        min_stand_s: settings.min_stand.as_secs_f64(),
        max: settings.max.map(|max| PitLimitFile {
            stops: max.stops,
            then: match max.then {
                PitExcess::NoRefuel => PitExcessFile::NoRefuel {},
                PitExcess::Penalty(penalty) => PitExcessFile::Penalty {
                    penalty: penalty_file(penalty),
                },
            },
        }),
        min: settings.min.map(|min| PitMinimumFile {
            stops: min.stops,
            penalty: penalty_file(min.penalty),
        }),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::profile::RaceProfile;
    use crate::profile::test_support::{invalid, race, race_json};

    #[test]
    fn pit_stops_count_from_a_second_by_default_without_limits() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.pit_stops, PitStopSettings::default());
        assert_eq!(profile.pit_stops.min_stand, Duration::from_secs(1));
        assert_eq!(profile.pit_stops.max, None);
        assert_eq!(profile.pit_stops.min, None);
        assert!(!profile.to_json().contains("pit_stops"));
    }

    #[test]
    fn reads_every_pit_stop_setting() {
        let mut value = race_json();
        value["pit_stops"] = json!({
            "min_stand_s": 2.5,
            "max": {"stops": 3, "then": {"kind": "no_refuel"}},
            "min": {"stops": 1, "penalty": {"kind": "time", "time_s": 10}},
        });
        let profile = race(value).unwrap();
        assert_eq!(
            profile.pit_stops,
            PitStopSettings {
                min_stand: Duration::from_millis(2_500),
                max: Some(PitLimit {
                    stops: 3,
                    then: PitExcess::NoRefuel,
                }),
                min: Some(PitMinimum {
                    stops: 1,
                    penalty: Penalty::Time(Duration::from_secs(10)),
                }),
            }
        );
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["pit_stops"] = json!({
            "max": {"stops": 2, "then": {"kind": "penalty", "penalty": {"kind": "stop_and_go"}}},
        });
        let profile = race(value).unwrap();
        assert_eq!(
            profile.pit_stops.max,
            Some(PitLimit {
                stops: 2,
                then: PitExcess::Penalty(Penalty::StopAndGo),
            })
        );
        assert_eq!(profile.pit_stops.min_stand, Duration::from_secs(1));
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
    }

    #[test]
    fn the_least_pit_stops_are_not_more_than_the_most() {
        let mut value = race_json();
        value["pit_stops"] = json!({
            "max": {"stops": 1, "then": {"kind": "no_refuel"}},
            "min": {"stops": 2, "penalty": {"kind": "disqualified"}},
        });
        assert!(invalid(race(value)));
    }
}
