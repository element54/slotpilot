//! The penalties of a race profile: its catalog, those given automatically,
//! and how a stop-and-go is served.

use super::{ProfileError, invalid, positive_seconds};
use serde::{Deserialize, Serialize};
use slotpilot_core::{MAX_PENALTY_NAME_CHARS, Penalty, StopAndGoRules};

/// The penalties of a race profile. Default: no catalog and none given
/// automatically.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PenaltySettings {
    /// Named penalties race control picks from; it may also give any
    /// other.
    pub catalog: Vec<NamedPenalty>,
    /// Given to a driver whose car passes start/finish while the start
    /// lights are red.
    pub false_start: Option<Penalty>,
    /// Given to the driver whose lane's chaos button calls chaos.
    pub chaos: Option<Penalty>,
}

impl PenaltySettings {
    /// Holds the catalog's names to [`MAX_PENALTY_NAME_CHARS`] as new
    /// input, apart from names `kept` (the profile it replaces) has
    /// already. Files are read with longer names, so profiles written
    /// before the limit stay usable; only names saved anew are held to it.
    pub fn check_new_names(&self, kept: Option<&PenaltySettings>) -> Result<(), ProfileError> {
        let had =
            |name: &str| kept.is_some_and(|kept| kept.catalog.iter().any(|old| old.name == name));
        if self
            .catalog
            .iter()
            .any(|named| named.name.chars().count() > MAX_PENALTY_NAME_CHARS && !had(&named.name))
        {
            return Err(invalid(format!(
                "penalties: catalog: a name has at most {MAX_PENALTY_NAME_CHARS} characters"
            )));
        }
        Ok(())
    }
}

/// A penalty of the catalog, e.g. "Pushing: 5 s".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPenalty {
    pub name: String,
    pub penalty: Penalty,
}

/// Penalties: how a stop-and-go is served, the catalog, and those given
/// automatically (none unless set).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PenaltiesFile {
    #[serde(default)]
    stop_and_go: StopAndGoFile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    catalog: Vec<NamedPenaltyFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    false_start: Option<PenaltyFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chaos: Option<PenaltyFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopAndGoFile {
    #[serde(default = "default_stand")]
    stand_s: f64,
    #[serde(default = "default_within_laps")]
    within_laps: usize,
    #[serde(default = "default_replacement")]
    replacement_s: f64,
}

impl Default for StopAndGoFile {
    fn default() -> Self {
        stop_and_go_file(StopAndGoRules::default())
    }
}

fn default_stand() -> f64 {
    StopAndGoRules::default().stand.as_secs_f64()
}

fn default_within_laps() -> usize {
    StopAndGoRules::default().within_laps
}

fn default_replacement() -> f64 {
    StopAndGoRules::default().replacement.as_secs_f64()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedPenaltyFile {
    name: String,
    penalty: PenaltyFile,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum PenaltyFile {
    Time { time_s: f64 },
    Laps { laps: usize },
    StopAndGo {},
    Disqualified {},
}

pub(super) fn penalty(file: PenaltyFile, what: &str) -> Result<Penalty, ProfileError> {
    match file {
        PenaltyFile::Time { time_s } => positive_seconds(time_s)
            .map(Penalty::Time)
            .ok_or_else(|| invalid(format!("penalties: {what}: time_s must be above 0"))),
        PenaltyFile::Laps { laps: 0 } => Err(invalid(format!(
            "penalties: {what}: laps must be at least 1"
        ))),
        PenaltyFile::Laps { laps } => Ok(Penalty::Laps(laps)),
        PenaltyFile::StopAndGo {} => Ok(Penalty::StopAndGo),
        PenaltyFile::Disqualified {} => Ok(Penalty::Disqualified),
    }
}

pub(super) fn penalty_file(penalty: Penalty) -> PenaltyFile {
    match penalty {
        Penalty::Time(time) => PenaltyFile::Time {
            time_s: time.as_secs_f64(),
        },
        Penalty::Laps(laps) => PenaltyFile::Laps { laps },
        Penalty::StopAndGo => PenaltyFile::StopAndGo {},
        Penalty::Disqualified => PenaltyFile::Disqualified {},
    }
}

pub(super) fn penalty_settings(
    file: Option<PenaltiesFile>,
) -> Result<(StopAndGoRules, PenaltySettings), ProfileError> {
    let Some(file) = file else {
        return Ok((StopAndGoRules::default(), PenaltySettings::default()));
    };
    let stop_and_go = StopAndGoRules {
        stand: positive_seconds(file.stop_and_go.stand_s)
            .ok_or_else(|| invalid("penalties: stop_and_go: stand_s must be above 0"))?,
        within_laps: file.stop_and_go.within_laps,
        replacement: positive_seconds(file.stop_and_go.replacement_s)
            .ok_or_else(|| invalid("penalties: stop_and_go: replacement_s must be above 0"))?,
    };
    let catalog = file
        .catalog
        .into_iter()
        .map(|named| {
            let name = named.name.trim().to_owned();
            if name.is_empty() {
                return Err(invalid("penalties: catalog: every penalty needs a name"));
            }
            let penalty = penalty(named.penalty, &name)?;
            Ok(NamedPenalty { name, penalty })
        })
        .collect::<Result<_, _>>()?;
    Ok((
        stop_and_go,
        PenaltySettings {
            catalog,
            false_start: file
                .false_start
                .map(|file| penalty(file, "false_start"))
                .transpose()?,
            chaos: file.chaos.map(|file| penalty(file, "chaos")).transpose()?,
        },
    ))
}

fn stop_and_go_file(rules: StopAndGoRules) -> StopAndGoFile {
    StopAndGoFile {
        stand_s: rules.stand.as_secs_f64(),
        within_laps: rules.within_laps,
        replacement_s: rules.replacement.as_secs_f64(),
    }
}

/// `None` when everything is the default, so the section is left out.
pub(super) fn penalties_file(
    stop_and_go: StopAndGoRules,
    settings: &PenaltySettings,
) -> Option<PenaltiesFile> {
    if stop_and_go == StopAndGoRules::default() && *settings == PenaltySettings::default() {
        return None;
    }
    Some(PenaltiesFile {
        stop_and_go: stop_and_go_file(stop_and_go),
        catalog: settings
            .catalog
            .iter()
            .map(|named| NamedPenaltyFile {
                name: named.name.clone(),
                penalty: penalty_file(named.penalty),
            })
            .collect(),
        false_start: settings.false_start.map(penalty_file),
        chaos: settings.chaos.map(penalty_file),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::profile::RaceProfile;
    use crate::profile::test_support::{race, race_json};
    use std::time::Duration;

    #[test]
    fn penalties_default_to_none_and_standard_stop_and_go() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.penalties, PenaltySettings::default());
        assert_eq!(profile.rules.stop_and_go, StopAndGoRules::default());
        assert!(!profile.to_json().contains("penalties"));
    }

    #[test]
    fn reads_every_penalty_setting() {
        let mut value = race_json();
        value["penalties"] = json!({
            "stop_and_go": {"stand_s": 3, "within_laps": 2, "replacement_s": 12.5},
            "catalog": [
                {"name": "Pushing", "penalty": {"kind": "time", "time_s": 5}},
                {"name": "Cutting", "penalty": {"kind": "laps", "laps": 1}},
                {"name": "Drive-through", "penalty": {"kind": "stop_and_go"}},
                {"name": "Black flag", "penalty": {"kind": "disqualified"}},
            ],
            "false_start": {"kind": "time", "time_s": 10},
            "chaos": {"kind": "stop_and_go"},
        });
        let profile = race(value).unwrap();
        assert_eq!(
            profile.rules.stop_and_go,
            StopAndGoRules {
                stand: Duration::from_secs(3),
                within_laps: 2,
                replacement: Duration::from_millis(12_500),
            }
        );
        let catalog: Vec<_> = profile
            .penalties
            .catalog
            .iter()
            .map(|named| (named.name.as_str(), named.penalty))
            .collect();
        assert_eq!(
            catalog,
            [
                ("Pushing", Penalty::Time(Duration::from_secs(5))),
                ("Cutting", Penalty::Laps(1)),
                ("Drive-through", Penalty::StopAndGo),
                ("Black flag", Penalty::Disqualified),
            ]
        );
        assert_eq!(
            profile.penalties.false_start,
            Some(Penalty::Time(Duration::from_secs(10)))
        );
        assert_eq!(profile.penalties.chaos, Some(Penalty::StopAndGo));
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
    }

    fn named(name: &str) -> NamedPenalty {
        NamedPenalty {
            name: name.to_owned(),
            penalty: Penalty::StopAndGo,
        }
    }

    #[test]
    fn long_catalog_names_are_read_but_not_taken_anew() {
        let long = "x".repeat(MAX_PENALTY_NAME_CHARS + 1);
        let mut value = race_json();
        value["penalties"] = json!({
            "catalog": [{"name": long, "penalty": {"kind": "stop_and_go"}}],
        });
        // Files written before the limit stay usable.
        let profile = race(value).unwrap();
        assert_eq!(profile.penalties.catalog[0].name, long);

        let fits = PenaltySettings {
            catalog: vec![named(&"ä".repeat(MAX_PENALTY_NAME_CHARS))],
            ..PenaltySettings::default()
        };
        assert_eq!(fits.check_new_names(None), Ok(()));
        assert_eq!(
            profile.penalties.check_new_names(None),
            Err(ProfileError::Invalid(
                "penalties: catalog: a name has at most 60 characters".to_owned()
            ))
        );
        // A name the profile had already may stay.
        assert_eq!(
            profile.penalties.check_new_names(Some(&profile.penalties)),
            Ok(())
        );
        let other = PenaltySettings {
            catalog: vec![named(&format!("{long}y"))],
            ..PenaltySettings::default()
        };
        assert!(other.check_new_names(Some(&profile.penalties)).is_err());
    }
}
