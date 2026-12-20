//! How the drivers of a team take turns in a race.

use std::time::Duration;

use super::penalties::{PenaltyFile, penalty, penalty_file};
use super::{ProfileError, invalid, positive_seconds};
use serde::{Deserialize, Serialize};
use slotpilot_core::Penalty;

/// How the drivers of a team take turns in a race; nothing planned by
/// default, race control changes them by hand while the car drives on, and
/// no rules.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DriverChangeSettings {
    /// When the service hands a team car to the next driver on its own.
    pub plan: Option<ChangePlan>,
    /// What happens on the track at a change.
    pub procedure: ChangeProcedure,
    /// The fewest changes a team must make.
    pub min_changes: Option<ChangeRule<u32>>,
    /// The longest a driver may drive at a stretch.
    pub max_stint: Option<ChangeRule<Duration>>,
    /// The least share of the team's driving time, in percent, each of its
    /// drivers must drive.
    pub min_share: Option<ChangeRule<u32>>,
}

/// What happens on the track at a driver change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChangeProcedure {
    /// The car drives on; the drivers hand the controller over.
    #[default]
    OnTrack,
    /// A planned change waits for the car's next pit stop.
    Pit,
    /// The team's lane gets no power for `off` after each change.
    PowerOff { off: Duration },
}

/// A rule of driver changes: its limit, and what breaking it brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeRule<T> {
    pub limit: T,
    pub then: RuleBreach,
}

/// What breaking a rule of driver changes brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleBreach {
    /// Announced and shown; race control decides.
    Warn,
    /// The penalty, given at once.
    Penalty(Penalty),
}

/// A planned driver change every `every` on the race clock after the last
/// change (or the start), to the next of the lane's drivers in their order,
/// announced `warn` before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangePlan {
    pub every: Duration,
    /// Zero: no warning.
    pub warn: Duration,
}

/// Driver changes of teams; left out while nothing is set.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DriverChangesFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plan: Option<ChangePlanFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    procedure: Option<ProcedureFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min_changes: Option<MinChangesFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_stint: Option<MaxStintFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min_share: Option<MinShareFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ProcedureFile {
    OnTrack {},
    Pit {},
    PowerOff { off_s: f64 },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MinChangesFile {
    changes: u32,
    then: BreachFile,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MaxStintFile {
    stint_s: f64,
    then: BreachFile,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MinShareFile {
    percent: u32,
    then: BreachFile,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum BreachFile {
    Warn {},
    Penalty { penalty: PenaltyFile },
}

fn breach(file: BreachFile, what: &str) -> Result<RuleBreach, ProfileError> {
    Ok(match file {
        BreachFile::Warn {} => RuleBreach::Warn,
        BreachFile::Penalty { penalty: file } => RuleBreach::Penalty(penalty(file, what)?),
    })
}

fn breach_file(then: RuleBreach) -> BreachFile {
    match then {
        RuleBreach::Warn => BreachFile::Warn {},
        RuleBreach::Penalty(penalty) => BreachFile::Penalty {
            penalty: penalty_file(penalty),
        },
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangePlanFile {
    every_s: f64,
    #[serde(default = "default_change_warning_s")]
    warn_s: f64,
}

fn default_change_warning_s() -> f64 {
    60.0
}

pub(super) fn driver_change_settings(
    file: Option<DriverChangesFile>,
) -> Result<DriverChangeSettings, ProfileError> {
    let Some(file) = file else {
        return Ok(DriverChangeSettings::default());
    };
    let plan = file
        .plan
        .map(|plan| {
            let every = positive_seconds(plan.every_s)
                .ok_or_else(|| invalid("driver_changes: plan: every_s must be above 0"))?;
            let warn = if plan.warn_s == 0.0 {
                Duration::ZERO
            } else {
                positive_seconds(plan.warn_s)
                    .ok_or_else(|| invalid("driver_changes: plan: warn_s must not be below 0"))?
            };
            if warn >= every {
                return Err(invalid(
                    "driver_changes: plan: warn_s must be less than every_s",
                ));
            }
            Ok(ChangePlan { every, warn })
        })
        .transpose()?;
    let procedure = match file.procedure {
        None | Some(ProcedureFile::OnTrack {}) => ChangeProcedure::OnTrack,
        Some(ProcedureFile::Pit {}) => ChangeProcedure::Pit,
        Some(ProcedureFile::PowerOff { off_s }) => ChangeProcedure::PowerOff {
            off: positive_seconds(off_s)
                .ok_or_else(|| invalid("driver_changes: procedure: off_s must be above 0"))?,
        },
    };
    let min_changes = file
        .min_changes
        .map(|rule| {
            if rule.changes == 0 {
                return Err(invalid(
                    "driver_changes: min_changes: changes must be at least 1",
                ));
            }
            Ok(ChangeRule {
                limit: rule.changes,
                then: breach(rule.then, "driver_changes min_changes")?,
            })
        })
        .transpose()?;
    let max_stint = file
        .max_stint
        .map(|rule| {
            Ok(ChangeRule {
                limit: positive_seconds(rule.stint_s)
                    .ok_or_else(|| invalid("driver_changes: max_stint: stint_s must be above 0"))?,
                then: breach(rule.then, "driver_changes max_stint")?,
            })
        })
        .transpose()?;
    let min_share = file
        .min_share
        .map(|rule| {
            if !(1..=100).contains(&rule.percent) {
                return Err(invalid(
                    "driver_changes: min_share: percent must be from 1 to 100",
                ));
            }
            Ok(ChangeRule {
                limit: rule.percent,
                then: breach(rule.then, "driver_changes min_share")?,
            })
        })
        .transpose()?;
    Ok(DriverChangeSettings {
        plan,
        procedure,
        min_changes,
        max_stint,
        min_share,
    })
}

/// `None` when nothing is set, so the section is left out.
pub(super) fn driver_changes_file(settings: DriverChangeSettings) -> Option<DriverChangesFile> {
    (settings != DriverChangeSettings::default()).then(|| DriverChangesFile {
        plan: settings.plan.map(|plan| ChangePlanFile {
            every_s: plan.every.as_secs_f64(),
            warn_s: plan.warn.as_secs_f64(),
        }),
        procedure: match settings.procedure {
            ChangeProcedure::OnTrack => None,
            ChangeProcedure::Pit => Some(ProcedureFile::Pit {}),
            ChangeProcedure::PowerOff { off } => Some(ProcedureFile::PowerOff {
                off_s: off.as_secs_f64(),
            }),
        },
        min_changes: settings.min_changes.map(|rule| MinChangesFile {
            changes: rule.limit,
            then: breach_file(rule.then),
        }),
        max_stint: settings.max_stint.map(|rule| MaxStintFile {
            stint_s: rule.limit.as_secs_f64(),
            then: breach_file(rule.then),
        }),
        min_share: settings.min_share.map(|rule| MinShareFile {
            percent: rule.limit,
            then: breach_file(rule.then),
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
    fn plans_no_driver_changes_by_default() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.driver_changes, DriverChangeSettings::default());
        assert!(!profile.to_json().contains("driver_changes"));
    }

    #[test]
    fn reads_a_driver_change_plan() {
        let mut value = race_json();
        value["driver_changes"] = json!({"plan": {"every_s": 600, "warn_s": 30}});
        let profile = race(value).unwrap();
        assert_eq!(
            profile.driver_changes.plan,
            Some(ChangePlan {
                every: Duration::from_secs(600),
                warn: Duration::from_secs(30),
            })
        );
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["driver_changes"] = json!({"plan": {"every_s": 300}});
        let plan = race(value).unwrap().driver_changes.plan.unwrap();
        assert_eq!(plan.warn, Duration::from_secs(60));
        let mut value = race_json();
        value["driver_changes"] = json!({"plan": {"every_s": 300, "warn_s": 0}});
        assert_eq!(
            race(value).unwrap().driver_changes.plan.unwrap().warn,
            Duration::ZERO
        );
    }

    #[test]
    fn reads_the_change_procedure_and_rules() {
        let mut value = race_json();
        value["driver_changes"] = json!({
            "procedure": {"kind": "power_off", "off_s": 5},
            "min_changes": {"changes": 2, "then": {"kind": "warn"}},
            "max_stint": {"stint_s": 1200, "then": {"kind": "penalty", "penalty": {"kind": "time", "time_s": 30}}},
            "min_share": {"percent": 25, "then": {"kind": "penalty", "penalty": {"kind": "laps", "laps": 2}}},
        });
        let profile = race(value).unwrap();
        assert_eq!(
            profile.driver_changes,
            DriverChangeSettings {
                plan: None,
                procedure: ChangeProcedure::PowerOff {
                    off: Duration::from_secs(5)
                },
                min_changes: Some(ChangeRule {
                    limit: 2,
                    then: RuleBreach::Warn,
                }),
                max_stint: Some(ChangeRule {
                    limit: Duration::from_secs(1200),
                    then: RuleBreach::Penalty(Penalty::Time(Duration::from_secs(30))),
                }),
                min_share: Some(ChangeRule {
                    limit: 25,
                    then: RuleBreach::Penalty(Penalty::Laps(2)),
                }),
            }
        );
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["driver_changes"] = json!({"procedure": {"kind": "pit"}});
        let profile = race(value).unwrap();
        assert_eq!(profile.driver_changes.procedure, ChangeProcedure::Pit);
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["driver_changes"] = json!({"procedure": {"kind": "on_track"}});
        assert_eq!(
            race(value).unwrap().driver_changes,
            DriverChangeSettings::default()
        );
    }

    #[test]
    fn a_change_is_warned_of_before_it_is_due() {
        let mut value = race_json();
        value["driver_changes"] = json!({"plan": {"every_s": 60, "warn_s": 60}});
        assert!(invalid(race(value)));
    }
}
