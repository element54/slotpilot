//! A race set up without a race profile, for a quick start.

use super::ProfileError;
use super::race::{RACE_FORMAT, RACE_FORMAT_VERSION, RaceProfile};
use serde::{Deserialize, Serialize};
use slotpilot_core::RaceMode;

/// A race set up without a race profile, for a quick start: its length,
/// fuel and start lights. Everything else is as a race profile has it by
/// default: each driver finishes, the running lap continues through a
/// pause, the clock of a time race runs on, no penalties.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct MiniRace {
    pub length: MiniLength,
    /// Percent of a full tank used per lap; missing or `null`: no fuel.
    #[serde(default)]
    pub fuel_per_lap: Option<f64>,
    /// Five-light start lights before the start and before resuming.
    #[serde(default)]
    pub start_lights: bool,
}

/// How long a mini race lasts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MiniLength {
    /// A lap race of `laps` laps.
    Laps { laps: usize },
    /// A time race of `duration_s` seconds.
    Time { duration_s: f64 },
}

impl Default for MiniRace {
    fn default() -> Self {
        Self {
            length: MiniLength::Laps { laps: 10 },
            fuel_per_lap: None,
            start_lights: true,
        }
    }
}

impl MiniRace {
    /// The race profile it stands for, with an empty id and name; refused
    /// as a race profile file with these values would be.
    pub fn profile(&self) -> Result<RaceProfile, ProfileError> {
        let mut file = serde_json::json!({
            "format": RACE_FORMAT,
            "version": RACE_FORMAT_VERSION,
            "name": "Mini",
            "mode": match self.length {
                MiniLength::Laps { laps } => serde_json::json!({"kind": "laps", "laps": laps}),
                MiniLength::Time { duration_s } => {
                    serde_json::json!({"kind": "time", "duration_s": duration_s})
                }
            },
            "finish": "each_driver",
            "pause": {"running_lap": "continue", "race_clock": "runs"},
        });
        if let Some(consumption) = self.fuel_per_lap {
            file["fuel"] = serde_json::json!({"consumption_per_lap": consumption});
        }
        if self.start_lights {
            file["start_lights"] = serde_json::json!({"qualifying": false});
        }
        let mut profile = RaceProfile::from_json("", &file.to_string())?;
        profile.name.clear();
        Ok(profile)
    }

    /// The settings of a profile made by [`MiniRace::profile`].
    pub fn of_profile(profile: &RaceProfile) -> Self {
        Self {
            length: match profile.rules.mode {
                RaceMode::Laps(laps) => MiniLength::Laps { laps },
                RaceMode::Time(duration) => MiniLength::Time {
                    duration_s: duration.as_secs_f64(),
                },
            },
            fuel_per_lap: profile
                .rules
                .fuel
                .as_ref()
                .map(|fuel| fuel.consumption_per_lap),
            start_lights: profile.start_lights.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::profile::PenaltySettings;
    use slotpilot_core::{FinishRule, StartMode};
    use std::time::Duration;

    #[test]
    fn a_mini_race_is_a_profile_with_defaults_and_no_name() {
        let mini = MiniRace {
            length: MiniLength::Laps { laps: 7 },
            fuel_per_lap: None,
            start_lights: false,
        };
        let profile = mini.profile().unwrap();
        assert_eq!(profile.id, "");
        assert_eq!(profile.name, "");
        assert_eq!(profile.rules.mode, RaceMode::Laps(7));
        assert_eq!(profile.rules.finish_rule, FinishRule::EachDriver);
        assert!(profile.rules.fuel.is_none());
        assert!(profile.start_lights.is_none());
        assert!(profile.meeting.is_none());
        assert_eq!(profile.penalties, PenaltySettings::default());
        assert_eq!(MiniRace::of_profile(&profile), mini);
    }

    #[test]
    fn a_mini_race_may_have_fuel_and_start_lights_and_run_on_time() {
        let mini = MiniRace {
            length: MiniLength::Time { duration_s: 180.0 },
            fuel_per_lap: Some(4.5),
            start_lights: true,
        };
        let profile = mini.profile().unwrap();
        assert_eq!(profile.rules.mode, RaceMode::Time(Duration::from_secs(180)));
        assert_eq!(
            profile.rules.fuel.as_ref().unwrap().consumption_per_lap,
            4.5
        );
        // Five-light start lights before the start and before resuming.
        let lights = profile.start_lights.unwrap();
        assert_eq!(
            (lights.race, lights.qualifying, lights.resume),
            (Some(StartMode::F1), None, Some(StartMode::F1))
        );
        assert_eq!(MiniRace::of_profile(&profile), mini);
    }

    #[test]
    fn a_mini_race_is_refused_as_a_profile_would_be() {
        let refused = |length, fuel_per_lap| {
            MiniRace {
                length,
                fuel_per_lap,
                start_lights: false,
            }
            .profile()
            .is_err()
        };
        assert!(refused(MiniLength::Laps { laps: 0 }, None));
        assert!(refused(MiniLength::Time { duration_s: 0.0 }, None));
        assert!(refused(MiniLength::Laps { laps: 5 }, Some(0.0)));
        assert!(refused(MiniLength::Laps { laps: 5 }, Some(101.0)));
    }

    #[test]
    fn a_mini_race_reads_from_json() {
        let mini: MiniRace = serde_json::from_value(
            json!({"length": {"kind": "time", "duration_s": 60}, "fuel_per_lap": 5}),
        )
        .unwrap();
        assert_eq!(mini.length, MiniLength::Time { duration_s: 60.0 });
        assert_eq!(mini.fuel_per_lap, Some(5.0));
        assert!(!mini.start_lights);
    }

    #[test]
    fn a_mini_race_notices_bouncing_sensors() {
        let mini = MiniRace::default();
        assert!(mini.profile().unwrap().sensor_bounce_notice);
    }
}
