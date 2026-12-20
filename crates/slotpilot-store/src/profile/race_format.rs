//! How a race with more drivers than lanes is driven in heats, knock-out
//! races and pursuit starts.

use super::race::ModeFile;
use super::{ProfileError, invalid, positive_seconds, seconds_or_zero};
use serde::{Deserialize, Serialize};
use slotpilot_core::{
    GroupSeeding, KnockoutInterval, KnockoutRules, LaneRotation, MAX_LANES, MeetingFormat,
    PursuitOrder, PursuitRules, RaceMode, Ranking,
};

/// The longest [`PursuitRules::max_gap`] a race profile takes, in seconds.
const MAX_PURSUIT_GAP_S: f64 = 300.0;

/// A pursuit start: who starts first and the largest gap.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PursuitFile {
    pub(super) order: PursuitOrderFile,
    #[serde(default = "default_pursuit_max_gap_s")]
    pub(super) max_gap_s: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PursuitOrderFile {
    Pursuit,
    Handicap,
}

fn default_pursuit_max_gap_s() -> f64 {
    30.0
}

/// The rules of a pursuit start from its section, checked against the rest
/// of the profile: only a lap race of one run, ranked by distance, without
/// knock-outs.
pub(super) fn pursuit_rules(
    file: PursuitFile,
    mode: RaceMode,
    meeting: Option<&MeetingFormat>,
    ranking: Ranking,
    knockout: Option<KnockoutRules>,
) -> Result<PursuitRules, ProfileError> {
    let max_gap = positive_seconds(file.max_gap_s)
        .filter(|_| file.max_gap_s <= MAX_PURSUIT_GAP_S)
        .ok_or_else(|| {
            invalid(format!(
                "pursuit: max_gap_s must be above 0 and at most {MAX_PURSUIT_GAP_S}"
            ))
        })?;
    if !matches!(mode, RaceMode::Laps(_)) {
        return Err(invalid("pursuit: only a lap race starts in pursuit"));
    }
    if meeting.is_some() {
        return Err(invalid(
            "pursuit: a pursuit race is one run; it cannot be driven in heats",
        ));
    }
    if knockout.is_some() {
        return Err(invalid("pursuit: a knock-out race cannot start in pursuit"));
    }
    if ranking != Ranking::Distance {
        return Err(invalid(
            "pursuit: a consistency race cannot start in pursuit",
        ));
    }
    Ok(PursuitRules {
        order: match file.order {
            PursuitOrderFile::Pursuit => PursuitOrder::Pursuit,
            PursuitOrderFile::Handicap => PursuitOrder::Handicap,
        },
        max_gap,
    })
}

/// A knock-out race: how long each section lasts and when the driver in
/// danger is warned.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct KnockoutFile {
    every: ModeFile,
    #[serde(default = "default_knockout_warn_laps")]
    warn_laps: usize,
    #[serde(default = "default_knockout_warn_s")]
    warn_s: f64,
}

fn default_knockout_warn_laps() -> usize {
    KnockoutRules::WARN_LAPS
}

fn default_knockout_warn_s() -> f64 {
    KnockoutRules::WARN_TIME.as_secs_f64()
}

/// The rules of a knock-out race from its section, checked against the
/// rest of the profile.
pub(super) fn knockout_rules(
    file: KnockoutFile,
    meeting: Option<&MeetingFormat>,
    ranking: Ranking,
) -> Result<KnockoutRules, ProfileError> {
    let every = match file.every {
        ModeFile::Laps { laps: 0 } => {
            return Err(invalid("knockout: laps must be at least 1"));
        }
        ModeFile::Laps { laps } => KnockoutInterval::Laps(laps),
        ModeFile::Time { duration_s } => KnockoutInterval::Time(
            positive_seconds(duration_s)
                .ok_or_else(|| invalid("knockout: duration_s must be above 0"))?,
        ),
    };
    let warn_time = seconds_or_zero(file.warn_s)
        .ok_or_else(|| invalid("knockout: warn_s must not be below 0"))?;
    match meeting {
        None
        | Some(MeetingFormat::HeatsAndFinal {
            final_rotation: None,
            ..
        }) => {}
        Some(_) => {
            return Err(invalid(
                "knockout: only a race of one heat or a final of one heat knocks out",
            ));
        }
    }
    if ranking != Ranking::Distance {
        return Err(invalid("knockout: a knock-out race is placed by going out"));
    }
    Ok(KnockoutRules {
        every,
        warn_laps: file.warn_laps,
        warn_time,
    })
}

pub(super) fn knockout_file(rules: KnockoutRules) -> KnockoutFile {
    KnockoutFile {
        every: match rules.every {
            KnockoutInterval::Laps(laps) => ModeFile::Laps { laps },
            KnockoutInterval::Time(duration) => ModeFile::Time {
                duration_s: duration.as_secs_f64(),
            },
        },
        warn_laps: rules.warn_laps,
        warn_s: rules.warn_time.as_secs_f64(),
    }
}

/// How a race with more drivers than lanes is driven in heats, as a race
/// profile's `meeting` has it; the API sends it the same way.
// The core's `MeetingFormat` is made from it with `try_from`, which checks
// it, and turns back into it with `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = MeetingFormat))]
#[serde(tag = "format", rename_all = "snake_case", deny_unknown_fields)]
pub enum MeetingFormatFile {
    /// Every driver drives once on every lane; the result adds up all
    /// heats.
    Rotation { rotation: LaneRotationFile },
    /// Drivers drive heats in groups; the best of the heats drive a final,
    /// which decides their places.
    HeatsAndFinal {
        seeding: GroupSeedingFile,
        /// Without it, each group drives one heat.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        heat_rotation: Option<LaneRotationFile>,
        /// Without it, one finalist per lane.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        finalists: Option<usize>,
        /// Without it, the final is one heat.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        final_rotation: Option<LaneRotationFile>,
    },
    /// A tournament bracket: duels of two runs with the lanes swapped,
    /// whoever loses is out; the losers of the semi-finals drive for third
    /// place.
    Bracket,
}

/// How drivers change lanes from one heat to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = Rotation))]
#[serde(rename_all = "snake_case")]
pub enum LaneRotationFile {
    Sequential,
    Alternating,
}

/// How drivers are split into groups for heats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = Seeding))]
#[serde(rename_all = "snake_case")]
pub enum GroupSeedingFile {
    Consecutive,
    Spread,
}

impl From<LaneRotationFile> for LaneRotation {
    fn from(file: LaneRotationFile) -> Self {
        match file {
            LaneRotationFile::Sequential => LaneRotation::Sequential,
            LaneRotationFile::Alternating => LaneRotation::Alternating,
        }
    }
}

impl From<LaneRotation> for LaneRotationFile {
    fn from(rotation: LaneRotation) -> Self {
        match rotation {
            LaneRotation::Sequential => LaneRotationFile::Sequential,
            LaneRotation::Alternating => LaneRotationFile::Alternating,
        }
    }
}

impl From<GroupSeedingFile> for GroupSeeding {
    fn from(file: GroupSeedingFile) -> Self {
        match file {
            GroupSeedingFile::Consecutive => GroupSeeding::Consecutive,
            GroupSeedingFile::Spread => GroupSeeding::Spread,
        }
    }
}

impl From<GroupSeeding> for GroupSeedingFile {
    fn from(seeding: GroupSeeding) -> Self {
        match seeding {
            GroupSeeding::Consecutive => GroupSeedingFile::Consecutive,
            GroupSeeding::Spread => GroupSeedingFile::Spread,
        }
    }
}

impl TryFrom<MeetingFormatFile> for MeetingFormat {
    type Error = ProfileError;

    fn try_from(file: MeetingFormatFile) -> Result<Self, ProfileError> {
        Ok(match file {
            MeetingFormatFile::Rotation { rotation } => MeetingFormat::Rotation {
                rotation: rotation.into(),
            },
            MeetingFormatFile::HeatsAndFinal {
                seeding,
                heat_rotation,
                finalists,
                final_rotation,
            } => {
                if finalists.is_some_and(|count| !(1..=MAX_LANES).contains(&count)) {
                    return Err(invalid(format!(
                        "meeting: finalists must be from 1 to {MAX_LANES}"
                    )));
                }
                MeetingFormat::HeatsAndFinal {
                    seeding: seeding.into(),
                    heat_rotation: heat_rotation.map(Into::into),
                    finalists,
                    final_rotation: final_rotation.map(Into::into),
                }
            }
            MeetingFormatFile::Bracket => MeetingFormat::Bracket,
        })
    }
}

impl From<MeetingFormat> for MeetingFormatFile {
    fn from(format: MeetingFormat) -> Self {
        match format {
            MeetingFormat::Rotation { rotation } => MeetingFormatFile::Rotation {
                rotation: rotation.into(),
            },
            MeetingFormat::HeatsAndFinal {
                seeding,
                heat_rotation,
                finalists,
                final_rotation,
            } => MeetingFormatFile::HeatsAndFinal {
                seeding: seeding.into(),
                heat_rotation: heat_rotation.map(Into::into),
                finalists,
                final_rotation: final_rotation.map(Into::into),
            },
            MeetingFormat::Bracket => MeetingFormatFile::Bracket,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::profile::RaceProfile;
    use crate::profile::test_support::{invalid, race, race_json};
    use slotpilot_core::MeetingRules;
    use std::time::Duration;

    #[test]
    fn a_race_without_a_meeting_has_one_driver_per_lane() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.meeting, None);
        assert_eq!(profile.meeting_rules(), None);
        let mut value = race_json();
        value["meeting"] = Value::Null;
        assert_eq!(race(value).unwrap().meeting, None);
    }

    #[test]
    fn reads_a_rotation_meeting() {
        let mut value = race_json();
        value["meeting"] = json!({"format": "rotation", "rotation": "alternating"});
        let profile = race(value).unwrap();
        let format = MeetingFormat::Rotation {
            rotation: LaneRotation::Alternating,
        };
        assert_eq!(profile.meeting, Some(format));
        assert_eq!(
            profile.meeting_rules(),
            Some(MeetingRules {
                race: profile.rules.clone(),
                format
            })
        );
    }

    #[test]
    fn reads_a_meeting_with_heats_and_a_final() {
        let mut value = race_json();
        value["meeting"] = json!({"format": "heats_and_final", "seeding": "spread"});
        assert_eq!(
            race(value.clone()).unwrap().meeting,
            Some(MeetingFormat::HeatsAndFinal {
                seeding: GroupSeeding::Spread,
                heat_rotation: None,
                finalists: None,
                final_rotation: None,
            })
        );
        value["meeting"] = json!({
            "format": "heats_and_final",
            "seeding": "consecutive",
            "heat_rotation": "sequential",
            "finalists": 3,
            "final_rotation": "alternating",
        });
        assert_eq!(
            race(value).unwrap().meeting,
            Some(MeetingFormat::HeatsAndFinal {
                seeding: GroupSeeding::Consecutive,
                heat_rotation: Some(LaneRotation::Sequential),
                finalists: Some(3),
                final_rotation: Some(LaneRotation::Alternating),
            })
        );
    }

    #[test]
    fn races_knock_nobody_out_by_default() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.rules.knockout, None);
        assert!(!profile.to_json().contains("knockout"));
    }

    #[test]
    fn reads_a_knockout_race() {
        for (section, rules) in [
            (
                json!({"every": {"kind": "laps", "laps": 5}}),
                KnockoutRules {
                    every: KnockoutInterval::Laps(5),
                    warn_laps: 1,
                    warn_time: Duration::from_secs(30),
                },
            ),
            (
                json!({"every": {"kind": "time", "duration_s": 120}, "warn_laps": 2, "warn_s": 0}),
                KnockoutRules {
                    every: KnockoutInterval::Time(Duration::from_secs(120)),
                    warn_laps: 2,
                    warn_time: Duration::ZERO,
                },
            ),
        ] {
            let mut value = race_json();
            value["knockout"] = section;
            let profile = race(value).unwrap();
            assert_eq!(profile.rules.knockout, Some(rules));
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
        for wrong in [
            json!({"every": {"kind": "laps", "laps": 0}}),
            json!({"every": {"kind": "time", "duration_s": 0}}),
            json!({"every": {"kind": "laps", "laps": 5}, "warn_s": -1}),
        ] {
            let mut value = race_json();
            value["knockout"] = wrong.clone();
            assert!(invalid(race(value)), "{wrong}");
        }
        let mut value = race_json();
        value["knockout"] = json!({});
        assert!(race(value).is_err());
    }

    #[test]
    fn a_knockout_race_in_heats_is_a_knockout_final_of_one_heat() {
        let knockout = json!({"every": {"kind": "laps", "laps": 5}});
        let mut value = race_json();
        value["knockout"] = knockout.clone();
        value["meeting"] = json!({"format": "heats_and_final", "seeding": "spread"});
        assert!(race(value).unwrap().rules.knockout.is_some());
        for meeting in [
            json!({"format": "rotation", "rotation": "sequential"}),
            json!({"format": "heats_and_final", "seeding": "spread", "final_rotation": "sequential"}),
        ] {
            let mut value = race_json();
            value["knockout"] = knockout.clone();
            value["meeting"] = meeting.clone();
            assert!(invalid(race(value)), "{meeting}");
        }
        let mut value = race_json();
        value["knockout"] = knockout;
        value["ranking"] = json!("consistency");
        assert!(invalid(race(value)));
    }

    #[test]
    fn races_start_together_by_default() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.pursuit, None);
        assert!(!profile.to_json().contains("pursuit"));
    }

    #[test]
    fn reads_a_pursuit_race() {
        for (section, rules) in [
            (
                json!({"order": "pursuit"}),
                PursuitRules {
                    order: PursuitOrder::Pursuit,
                    max_gap: Duration::from_secs(30),
                },
            ),
            (
                json!({"order": "handicap", "max_gap_s": 12.5}),
                PursuitRules {
                    order: PursuitOrder::Handicap,
                    max_gap: Duration::from_millis(12_500),
                },
            ),
            (
                json!({"order": "pursuit", "max_gap_s": 300}),
                PursuitRules {
                    order: PursuitOrder::Pursuit,
                    max_gap: Duration::from_secs(300),
                },
            ),
        ] {
            let mut value = race_json();
            value["pursuit"] = section;
            let profile = race(value).unwrap();
            assert_eq!(profile.pursuit, Some(rules));
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
        for wrong in [
            json!({"order": "pursuit", "max_gap_s": 0}),
            json!({"order": "pursuit", "max_gap_s": -1}),
            json!({"order": "pursuit", "max_gap_s": 300.1}),
        ] {
            let mut value = race_json();
            value["pursuit"] = wrong.clone();
            assert!(invalid(race(value)), "{wrong}");
        }
        for wrong in [json!({}), json!({"order": "fastest"})] {
            let mut value = race_json();
            value["pursuit"] = wrong.clone();
            assert!(race(value).is_err(), "{wrong}");
        }
    }

    #[test]
    fn only_a_lap_race_of_one_run_by_distance_starts_in_pursuit() {
        let pursuit = json!({"order": "pursuit"});
        let mut time = race_json();
        time["mode"] = json!({"kind": "time", "duration_s": 300});
        let mut knockout = race_json();
        knockout["knockout"] = json!({"every": {"kind": "laps", "laps": 5}});
        let mut consistency = race_json();
        consistency["ranking"] = json!("consistency");
        let mut wrong = vec![
            ("lap race", time),
            ("knock-out", knockout),
            ("consistency", consistency),
        ];
        for meeting in [
            json!({"format": "rotation", "rotation": "sequential"}),
            json!({"format": "heats_and_final", "seeding": "spread"}),
            json!({"format": "bracket"}),
        ] {
            let mut value = race_json();
            value["meeting"] = meeting;
            wrong.push(("heats", value));
        }
        for (reason, mut value) in wrong {
            assert!(race(value.clone()).is_ok(), "{value}");
            value["pursuit"] = pursuit.clone();
            match race(value.clone()) {
                Err(ProfileError::Invalid(message)) => {
                    assert!(message.starts_with("pursuit: "), "{message}");
                    assert!(message.contains(reason), "{message}");
                }
                other => panic!("{value}: {other:?}"),
            }
        }
    }

    #[test]
    fn a_tournament_bracket_is_raced_by_distance_without_knock_outs() {
        let mut value = race_json();
        value["meeting"] = json!({"format": "bracket"});
        let profile = race(value.clone()).unwrap();
        assert_eq!(profile.meeting, Some(MeetingFormat::Bracket));
        assert!(profile.to_json().contains(r#""format": "bracket""#));
        assert_eq!(
            RaceProfile::from_json("short", &profile.to_json()),
            Ok(profile)
        );
        let mut knockout = value.clone();
        knockout["knockout"] = json!({"every": {"kind": "laps", "laps": 5}});
        assert!(invalid(race(knockout)));
        let mut consistency = value;
        consistency["ranking"] = json!("consistency");
        assert!(invalid(race(consistency)));
    }

    #[test]
    fn meetings_survive_writing_and_reading() {
        for meeting in [
            json!({"format": "rotation", "rotation": "sequential"}),
            json!({"format": "heats_and_final", "seeding": "spread"}),
            json!({
                "format": "heats_and_final",
                "seeding": "consecutive",
                "heat_rotation": "alternating",
                "finalists": 2,
                "final_rotation": "sequential",
            }),
        ] {
            let mut value = race_json();
            value["meeting"] = meeting;
            let profile = race(value).unwrap();
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
    }

    #[test]
    fn every_meeting_format_goes_to_its_file_form_and_back() {
        let rotations = [
            None,
            Some(LaneRotation::Sequential),
            Some(LaneRotation::Alternating),
        ];
        let mut formats = vec![
            MeetingFormat::Bracket,
            MeetingFormat::Rotation {
                rotation: LaneRotation::Sequential,
            },
            MeetingFormat::Rotation {
                rotation: LaneRotation::Alternating,
            },
        ];
        for seeding in [GroupSeeding::Consecutive, GroupSeeding::Spread] {
            for heat_rotation in rotations {
                for finalists in [None, Some(1), Some(MAX_LANES)] {
                    for final_rotation in rotations {
                        formats.push(MeetingFormat::HeatsAndFinal {
                            seeding,
                            heat_rotation,
                            finalists,
                            final_rotation,
                        });
                    }
                }
            }
        }
        for format in formats {
            let file = MeetingFormatFile::from(format);
            assert_eq!(MeetingFormat::try_from(file), Ok(format));
            let text = serde_json::to_string(&file).unwrap();
            assert!(!text.contains("null"), "{text}");
            let read: MeetingFormatFile = serde_json::from_str(&text).unwrap();
            assert_eq!(read, file);
        }
    }

    #[test]
    fn a_meeting_file_with_finalists_out_of_range_is_refused() {
        for finalists in [0, MAX_LANES + 1] {
            let file = MeetingFormatFile::HeatsAndFinal {
                seeding: GroupSeedingFile::Spread,
                heat_rotation: None,
                finalists: Some(finalists),
                final_rotation: None,
            };
            assert!(MeetingFormat::try_from(file).is_err(), "{finalists}");
        }
    }
}
