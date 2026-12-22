//! Lengths race control sets in setup in place of the race profile's: the
//! race's laps or duration, practice's time limit and qualifying's laps or
//! duration, applied to a copy of the profile; its file stays as it is.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use slotpilot_core::{PracticeEnd, QualifyingLength, RaceMode};

use super::positive_seconds;
use super::race::RaceProfile;

/// How long a run lasts: laps or a duration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunLength {
    /// `laps` laps, at least 1.
    Laps { laps: usize },
    /// `duration_s` seconds, above 0 (to the millisecond).
    Time { duration_s: f64 },
}

impl RunLength {
    fn of_mode(mode: RaceMode) -> Self {
        match mode {
            RaceMode::Laps(laps) => Self::Laps { laps },
            RaceMode::Time(duration) => Self::time(duration),
        }
    }

    fn time(duration: Duration) -> Self {
        Self::Time {
            duration_s: duration.as_secs_f64(),
        }
    }

    /// The laps, if a lap length of at least 1.
    fn laps(self) -> Option<usize> {
        match self {
            Self::Laps { laps } if laps > 0 => Some(laps),
            _ => None,
        }
    }

    /// The duration, if a time length above 0.
    fn duration(self) -> Option<Duration> {
        match self {
            Self::Time { duration_s } => positive_seconds(duration_s),
            Self::Laps { .. } => None,
        }
    }
}

/// The lengths of a race profile race control may change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LengthOf {
    /// The race's laps or duration, per heat in a race in heats; a
    /// knock-out race of one run has none.
    Race,
    /// Practice's time limit; practice that ends freely has none.
    Practice,
    /// Qualifying's laps or duration.
    Qualifying,
}

/// The lengths race control set in place of the race profile's; `None`:
/// the profile's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Lengths {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub race: Option<RunLength>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub practice: Option<RunLength>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qualifying: Option<RunLength>,
}

impl Lengths {
    /// Whether every length is the profile's.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The length set for `of`, if any.
    pub fn get(&self, of: LengthOf) -> Option<RunLength> {
        match of {
            LengthOf::Race => self.race,
            LengthOf::Practice => self.practice,
            LengthOf::Qualifying => self.qualifying,
        }
    }

    /// Sets the length of `of`; `None`: the profile's.
    pub fn set(&mut self, of: LengthOf, length: Option<RunLength>) {
        match of {
            LengthOf::Race => self.race = length,
            LengthOf::Practice => self.practice = length,
            LengthOf::Qualifying => self.qualifying = length,
        }
    }
}

impl RaceProfile {
    /// The length of `of` race control may change in setup: the race's
    /// laps or duration (none in a knock-out race of one run, which lasts
    /// until one driver is left), practice's time limit (none when it ends
    /// freely) or qualifying's laps or duration.
    pub fn length(&self, of: LengthOf) -> Option<RunLength> {
        match of {
            LengthOf::Race => (self.rules.knockout.is_none() || self.meeting.is_some())
                .then(|| RunLength::of_mode(self.rules.mode)),
            LengthOf::Practice => match self.practice.end {
                PracticeEnd::Open => None,
                PracticeEnd::TimeLimit(limit) => Some(RunLength::time(limit)),
            },
            LengthOf::Qualifying => Some(match self.qualifying.length {
                QualifyingLength::Laps(laps) => RunLength::Laps { laps },
                QualifyingLength::Time(duration) => RunLength::time(duration),
            }),
        }
    }

    /// This profile with `length` as the length of `of`; `None` if it has
    /// no such length ([`RaceProfile::length`]), `length` is of the other
    /// kind (laps for a duration) or no length at all (0 laps, no time).
    pub fn with_length(&self, of: LengthOf, length: RunLength) -> Option<RaceProfile> {
        let mut profile = self.clone();
        match (self.length(of)?, of) {
            (RunLength::Laps { .. }, LengthOf::Race) => {
                profile.rules.mode = RaceMode::Laps(length.laps()?);
            }
            (RunLength::Time { .. }, LengthOf::Race) => {
                profile.rules.mode = RaceMode::Time(length.duration()?);
            }
            (_, LengthOf::Practice) => {
                profile.practice.end = PracticeEnd::TimeLimit(length.duration()?);
            }
            (RunLength::Laps { .. }, LengthOf::Qualifying) => {
                profile.qualifying.length = QualifyingLength::Laps(length.laps()?);
            }
            (RunLength::Time { .. }, LengthOf::Qualifying) => {
                profile.qualifying.length = QualifyingLength::Time(length.duration()?);
            }
        }
        Some(profile)
    }

    /// This profile with `lengths` in place of its own, and the lengths
    /// that differ from its own: one it has no such length for, or of the
    /// other kind (e.g. after the file was changed), is dropped, and one
    /// that is the profile's own is no change.
    pub fn with_lengths(&self, lengths: &Lengths) -> (RaceProfile, Lengths) {
        let mut profile = self.clone();
        let mut kept = Lengths::default();
        for of in [LengthOf::Race, LengthOf::Practice, LengthOf::Qualifying] {
            let Some(length) = lengths.get(of) else {
                continue;
            };
            let Some(changed) = profile.with_length(of, length) else {
                continue;
            };
            let new = changed.length(of);
            if new != self.length(of) {
                kept.set(of, new);
                profile = changed;
            }
        }
        (profile, kept)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::profile::test_support::{race, race_json};

    fn laps(laps: usize) -> RunLength {
        RunLength::Laps { laps }
    }

    fn seconds(duration_s: f64) -> RunLength {
        RunLength::Time { duration_s }
    }

    /// A lap race of 10 laps, practice of at most 5 minutes and qualifying
    /// of 3 laps.
    fn profile() -> RaceProfile {
        let mut value = race_json();
        value["practice"] = json!({"time_limit_s": 300});
        value["qualifying"] = json!({"length": {"kind": "laps", "laps": 3}});
        race(value).unwrap()
    }

    #[test]
    fn a_profile_has_the_lengths_of_its_kinds() {
        let profile = profile();
        assert_eq!(profile.length(LengthOf::Race), Some(laps(10)));
        assert_eq!(profile.length(LengthOf::Practice), Some(seconds(300.0)));
        assert_eq!(profile.length(LengthOf::Qualifying), Some(laps(3)));
        let mut value = race_json();
        value["mode"] = json!({"kind": "time", "duration_s": 600});
        let profile = race(value).unwrap();
        assert_eq!(profile.length(LengthOf::Race), Some(seconds(600.0)));
        // Open-ended practice has no length; qualifying's default is two
        // minutes.
        assert_eq!(profile.length(LengthOf::Practice), None);
        assert_eq!(profile.length(LengthOf::Qualifying), Some(seconds(120.0)));
    }

    #[test]
    fn a_knockout_race_of_one_run_has_no_length() {
        let mut value = race_json();
        value["knockout"] = json!({"every": {"kind": "laps", "laps": 5}});
        let profile = race(value.clone()).unwrap();
        assert_eq!(profile.length(LengthOf::Race), None);
        assert_eq!(profile.with_length(LengthOf::Race, laps(20)), None);
        // With heats and a knock-out final, the heats keep their length.
        value["meeting"] = json!({"format": "heats_and_final", "seeding": "spread"});
        let profile = race(value).unwrap();
        assert_eq!(profile.length(LengthOf::Race), Some(laps(10)));
    }

    #[test]
    fn a_changed_length_changes_a_copy_of_the_profile() {
        let profile = profile();
        let changed = profile.with_length(LengthOf::Race, laps(15)).unwrap();
        assert_eq!(changed.rules.mode, RaceMode::Laps(15));
        assert_eq!(changed.length(LengthOf::Race), Some(laps(15)));
        assert_eq!(
            RaceProfile {
                rules: profile.rules.clone(),
                ..changed.clone()
            },
            profile
        );
        let changed = profile
            .with_length(LengthOf::Practice, seconds(90.0))
            .unwrap();
        assert_eq!(
            changed.practice.end,
            PracticeEnd::TimeLimit(Duration::from_secs(90))
        );
        let changed = profile.with_length(LengthOf::Qualifying, laps(5)).unwrap();
        assert_eq!(changed.qualifying.length, QualifyingLength::Laps(5));
        // The changed profile is written as such, e.g. into the journal.
        let written = RaceProfile::from_json("short", &changed.to_json()).unwrap();
        assert_eq!(written, changed);
    }

    #[test]
    fn a_length_keeps_its_kind_and_is_a_length() {
        let profile = profile();
        for wrong in [seconds(60.0), laps(0)] {
            assert_eq!(profile.with_length(LengthOf::Race, wrong), None);
            assert_eq!(profile.with_length(LengthOf::Qualifying, wrong), None);
        }
        for wrong in [laps(5), seconds(0.0), seconds(-1.0), seconds(f64::NAN)] {
            assert_eq!(profile.with_length(LengthOf::Practice, wrong), None);
        }
        // Practice that ends freely gets no time limit.
        let open = race(race_json()).unwrap();
        assert_eq!(open.with_length(LengthOf::Practice, seconds(60.0)), None);
        // A duration counts to the millisecond.
        let mut value = race_json();
        value["mode"] = json!({"kind": "time", "duration_s": 600});
        let changed = race(value)
            .unwrap()
            .with_length(LengthOf::Race, seconds(90.0004))
            .unwrap();
        assert_eq!(changed.rules.mode, RaceMode::Time(Duration::from_secs(90)));
    }

    #[test]
    fn lengths_apply_together_and_drop_what_no_longer_fits() {
        let profile = profile();
        let lengths = Lengths {
            race: Some(laps(15)),
            practice: Some(seconds(120.0)),
            qualifying: Some(seconds(60.0)),
        };
        let (changed, kept) = profile.with_lengths(&lengths);
        assert_eq!(changed.rules.mode, RaceMode::Laps(15));
        assert_eq!(
            changed.practice.end,
            PracticeEnd::TimeLimit(Duration::from_secs(120))
        );
        // Qualifying counts laps in this profile: the duration is dropped.
        assert_eq!(changed.qualifying.length, QualifyingLength::Laps(3));
        assert_eq!(
            kept,
            Lengths {
                qualifying: None,
                ..lengths
            }
        );
        // The profile's own length is no change.
        let (same, kept) = profile.with_lengths(&Lengths {
            race: Some(laps(10)),
            ..Lengths::default()
        });
        assert_eq!(same, profile);
        assert!(kept.is_empty());
    }

    #[test]
    fn lengths_are_kept_as_json() {
        let lengths = Lengths {
            race: Some(laps(15)),
            practice: None,
            qualifying: Some(seconds(90.5)),
        };
        let json = serde_json::to_value(lengths).unwrap();
        assert_eq!(
            json,
            json!({
                "race": {"kind": "laps", "laps": 15},
                "qualifying": {"kind": "time", "duration_s": 90.5},
            })
        );
        assert_eq!(serde_json::from_value::<Lengths>(json).unwrap(), lengths);
        assert_eq!(
            serde_json::from_value::<Lengths>(json!({})).unwrap(),
            Lengths::default()
        );
    }
}
