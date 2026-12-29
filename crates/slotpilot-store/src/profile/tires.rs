//! The tires and rain sections of a race profile.
//!
//! `tires` is tire wear; `rain` is the weather, and with it every lane has
//! a tire type, also without wear. While rain is on, the change time and
//! the penalty for the wrong type are the rain section's (`tire_change_s`,
//! `wrong_type_penalty_s`), with and without wear; while it is off they
//! stay in the tires section (`change_s`, `wrong_type_penalty_s`), where
//! older files kept them also with rain: such a file is read from there
//! and written back in the rain section.
//!
//! Rain at random is given by average times. Files up to 0.3.0 give a grid
//! of the race clock with a chance of rain instead (`every_s`, `chance`,
//! `shortest_s`, `longest_s`): they are read as the averages that come
//! closest and written back so; a run begun by such a file goes on on its
//! grid ([`rain_grid_of`]).

use std::time::Duration;

use super::fuel::{percent, valid_reminders};
use super::{ProfileError, invalid, positive_seconds, seconds_or_zero};
use serde::{Deserialize, Serialize};
use slotpilot_core::{NEW_TIRES, RainGrid, RainRules, RandomRain, TireRules, WornTires};

/// Tire wear for races and practice; levels in percent of new tires.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TiresFile {
    #[serde(default = "default_wear_per_lap")]
    wear_per_lap: f64,
    #[serde(default = "default_worn_level")]
    worn_level: f64,
    #[serde(default = "default_tire_reminders")]
    reminders: Vec<u8>,
    /// The change time while rain is off; missing: the default, or with
    /// rain the rain section's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    change_s: Option<f64>,
    #[serde(default = "default_worn")]
    worn: WornFile,
    /// Kept here while rain is off; with rain the rain section's, but
    /// older files have it here then too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wrong_type_penalty_s: Option<f64>,
    #[serde(default = "default_rain_tires_dry_factor")]
    rain_tires_dry_factor: f64,
    #[serde(default = "default_tires_carry")]
    carry_between_heats: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum WornFile {
    LapsDoNotCount {},
    Penalty { penalty_s: f64 },
    RisingPenalty { at_level_s: f64, at_zero_s: f64 },
}

fn default_wear_per_lap() -> f64 {
    TireRules::default().wear_per_lap
}

fn default_worn_level() -> f64 {
    TireRules::default().worn_level
}

fn default_tire_reminders() -> Vec<u8> {
    TireRules::default().reminders
}

fn default_worn() -> WornFile {
    tires_file(TireRules::default()).worn
}

fn default_rain_tires_dry_factor() -> f64 {
    TireRules::default().rain_tires_dry_factor
}

fn default_tires_carry() -> bool {
    TireRules::default().carry_between_heats
}

/// The tire and rain rules of the two sections: with rain, tires also
/// without wear, with the rain section's change time and penalty for the
/// wrong type (else those of the tires section, as older files had them).
pub(super) fn tires_and_rain(
    tires: Option<TiresFile>,
    rain: Option<RainFile>,
) -> Result<(Option<TireRules>, Option<RainRules>), ProfileError> {
    let Some(rain) = rain else {
        return Ok((tires.map(tire_rules).transpose()?, None));
    };
    let change_s = rain.tire_change_s;
    let wrong_type_penalty_s = rain.wrong_type_penalty_s;
    let tire_change = change_s
        .map(|change_s| {
            positive_seconds(change_s).ok_or_else(|| invalid("rain: tire_change_s must be above 0"))
        })
        .transpose()?;
    let wrong_type_penalty = wrong_type_penalty_s
        .map(|penalty_s| {
            seconds_or_zero(penalty_s)
                .ok_or_else(|| invalid("rain: wrong_type_penalty_s must be 0 or more"))
        })
        .transpose()?;
    let tires = match tires.map(tire_rules).transpose()? {
        Some(rules) => TireRules {
            change_time: tire_change.unwrap_or(rules.change_time),
            wrong_type_penalty: wrong_type_penalty.unwrap_or(rules.wrong_type_penalty),
            ..rules
        },
        None => {
            let defaults = TireRules::default();
            TireRules::without_wear(
                tire_change.unwrap_or(defaults.change_time),
                wrong_type_penalty.unwrap_or(defaults.wrong_type_penalty),
            )
        }
    };
    Ok((Some(tires), Some(rain_rules(rain)?)))
}

/// The two sections of the tire and rain rules: with rain, the change time
/// and penalty for the wrong type in the rain section, and the tires
/// section only for wear.
pub(super) fn tires_and_rain_files(
    tires: Option<TireRules>,
    rain: Option<RainRules>,
) -> (Option<TiresFile>, Option<RainFile>) {
    let Some(rain) = rain else {
        let tires = tires.filter(|rules| rules.wear).map(tires_file);
        return (tires, None);
    };
    let mut rain = rain_file(rain);
    if let Some(rules) = &tires {
        rain.tire_change_s = Some(rules.change_time.as_secs_f64());
        rain.wrong_type_penalty_s = Some(rules.wrong_type_penalty.as_secs_f64());
    }
    let tires = tires.filter(|rules| rules.wear).map(|rules| TiresFile {
        change_s: None,
        wrong_type_penalty_s: None,
        ..tires_file(rules)
    });
    (tires, Some(rain))
}

fn tire_rules(file: TiresFile) -> Result<TireRules, ProfileError> {
    if !percent(file.wear_per_lap) {
        return Err(invalid(
            "tires: wear_per_lap must be above 0 and at most 100",
        ));
    }
    if !(file.worn_level.is_finite() && (0.0..=NEW_TIRES).contains(&file.worn_level)) {
        return Err(invalid("tires: worn_level must be from 0 to 100"));
    }
    if !valid_reminders(&file.reminders) {
        return Err(invalid(
            "tires: reminders must be different whole percents from 1 to 99",
        ));
    }
    let defaults = TireRules::default();
    let change_time = match file.change_s {
        None => defaults.change_time,
        Some(change_s) => {
            positive_seconds(change_s).ok_or_else(|| invalid("tires: change_s must be above 0"))?
        }
    };
    let worn = match file.worn {
        WornFile::LapsDoNotCount {} => WornTires::LapsDoNotCount,
        WornFile::Penalty { penalty_s } => WornTires::Penalty(
            positive_seconds(penalty_s)
                .ok_or_else(|| invalid("tires: penalty_s must be above 0"))?,
        ),
        WornFile::RisingPenalty {
            at_level_s,
            at_zero_s,
        } => WornTires::RisingPenalty {
            at_level: seconds_or_zero(at_level_s)
                .ok_or_else(|| invalid("tires: at_level_s must be 0 or more"))?,
            at_zero: seconds_or_zero(at_zero_s)
                .ok_or_else(|| invalid("tires: at_zero_s must be 0 or more"))?,
        },
    };
    let wrong_type_penalty = match file.wrong_type_penalty_s {
        None => defaults.wrong_type_penalty,
        Some(penalty_s) => seconds_or_zero(penalty_s)
            .ok_or_else(|| invalid("tires: wrong_type_penalty_s must be 0 or more"))?,
    };
    if !(file.rain_tires_dry_factor.is_finite()
        && (1.0..=10.0).contains(&file.rain_tires_dry_factor))
    {
        return Err(invalid("tires: rain_tires_dry_factor must be from 1 to 10"));
    }
    Ok(TireRules {
        wear: true,
        wear_per_lap: file.wear_per_lap,
        worn_level: file.worn_level,
        reminders: file.reminders,
        change_time,
        worn,
        wrong_type_penalty,
        rain_tires_dry_factor: file.rain_tires_dry_factor,
        carry_between_heats: file.carry_between_heats,
        change_fitting: false,
    })
}

fn tires_file(rules: TireRules) -> TiresFile {
    TiresFile {
        wear_per_lap: rules.wear_per_lap,
        worn_level: rules.worn_level,
        reminders: rules.reminders,
        change_s: Some(rules.change_time.as_secs_f64()),
        worn: match rules.worn {
            WornTires::LapsDoNotCount => WornFile::LapsDoNotCount {},
            WornTires::Penalty(penalty) => WornFile::Penalty {
                penalty_s: penalty.as_secs_f64(),
            },
            WornTires::RisingPenalty { at_level, at_zero } => WornFile::RisingPenalty {
                at_level_s: at_level.as_secs_f64(),
                at_zero_s: at_zero.as_secs_f64(),
            },
        },
        wrong_type_penalty_s: Some(rules.wrong_type_penalty.as_secs_f64()),
        rain_tires_dry_factor: rules.rain_tires_dry_factor,
        carry_between_heats: rules.carry_between_heats,
    }
}

/// Rain for races and practice.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RainFile {
    /// Missing: the defaults; `null`: only when race control calls it.
    #[serde(default = "default_random_rain")]
    random: Option<RandomRainFile>,
    #[serde(default = "default_rain_warning_s")]
    warning_s: f64,
    /// How long a car stands at its refuel point for new tires, with and
    /// without wear; missing: the tires section's, else the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tire_change_s: Option<f64>,
    /// Added for every lap on the wrong type for the weather; missing: the
    /// tires section's, else the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wrong_type_penalty_s: Option<f64>,
}

/// The least an average of rain at random may be, and the most any of its
/// times, in seconds.
pub const MIN_RAIN_AVERAGE_S: f64 = 1.0;
pub const MAX_RAIN_TIME_S: f64 = 86_400.0;

/// Rain at random, by average times or, in files up to 0.3.0, by a grid;
/// never both. Written by average times only.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RandomRainFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    average_dry_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    average_rain_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shortest_rain_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shortest_dry_s: Option<f64>,
    // The grid of files up to 0.3.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    every_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shortest_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    longest_s: Option<f64>,
}

impl RandomRainFile {
    fn has_averages(&self) -> bool {
        [
            self.average_dry_s,
            self.average_rain_s,
            self.shortest_rain_s,
            self.shortest_dry_s,
        ]
        .iter()
        .any(Option::is_some)
    }

    fn has_grid(&self) -> bool {
        [self.every_s, self.chance, self.shortest_s, self.longest_s]
            .iter()
            .any(Option::is_some)
    }

    /// The grid, a missing field as the versions that wrote it took it.
    fn grid(&self) -> Result<RainGrid, ProfileError> {
        let every = positive_seconds(self.every_s.unwrap_or(300.0))
            .ok_or_else(|| invalid("rain: every_s must be above 0"))?;
        let chance = self.chance.unwrap_or(20.0);
        if !(chance.is_finite() && (0.0..=100.0).contains(&chance)) {
            return Err(invalid("rain: chance must be from 0 to 100"));
        }
        let shortest = positive_seconds(self.shortest_s.unwrap_or(120.0))
            .ok_or_else(|| invalid("rain: shortest_s must be above 0"))?;
        let longest = positive_seconds(self.longest_s.unwrap_or(300.0))
            .ok_or_else(|| invalid("rain: longest_s must be above 0"))?;
        if longest < shortest {
            return Err(invalid("rain: longest_s must not be below shortest_s"));
        }
        Ok(RainGrid {
            every,
            chance,
            shortest,
            longest,
        })
    }
}

fn default_random_rain() -> Option<RandomRainFile> {
    Some(RandomRainFile::default())
}

fn default_rain_warning_s() -> f64 {
    RainRules::default().warning.as_secs_f64()
}

fn random_rain_file(random: RandomRain) -> RandomRainFile {
    RandomRainFile {
        average_dry_s: Some(random.average_dry.as_secs_f64()),
        average_rain_s: Some(random.average_rain.as_secs_f64()),
        shortest_rain_s: Some(random.shortest_rain.as_secs_f64()),
        shortest_dry_s: Some(random.shortest_dry.as_secs_f64()),
        ..RandomRainFile::default()
    }
}

/// The rain of a grid by average times: dry for the time between slots
/// over their chance, rain for the middle of its shortest and longest time.
/// Times out of range take the nearest in it, and an average is never
/// below `warning`. `None` for a grid without a chance of rain.
fn averages_of(grid: RainGrid, warning: Duration) -> Option<RandomRain> {
    if grid.chance <= 0.0 {
        return None;
    }
    let most = Duration::from_secs_f64(MAX_RAIN_TIME_S);
    let average = |seconds: f64| {
        positive_seconds(seconds.clamp(MIN_RAIN_AVERAGE_S, MAX_RAIN_TIME_S))
            .unwrap_or(most)
            .max(warning)
    };
    let average_dry = average(grid.every.as_secs_f64() * 100.0 / grid.chance);
    let middle = (grid.shortest.as_secs_f64() + grid.longest.as_secs_f64()) / 2.0;
    let average_rain = average(middle);
    Some(RandomRain {
        average_dry,
        average_rain,
        shortest_rain: grid.shortest.min(average_rain),
        shortest_dry: RandomRain::default().shortest_dry.min(average_dry),
    })
}

/// The rain of average times `file`, announced `warning` before. A missing
/// time is the default, or the nearest that fits the others.
fn random_rain(file: &RandomRainFile, warning: Duration) -> Result<RandomRain, ProfileError> {
    let time = |name: &str, seconds: Option<f64>, least: f64| {
        seconds
            .map(|seconds| {
                seconds_or_zero(seconds)
                    .filter(|_| (least..=MAX_RAIN_TIME_S).contains(&seconds))
                    .ok_or_else(|| {
                        invalid(format!(
                            "rain: {name} must be from {least} to {MAX_RAIN_TIME_S}"
                        ))
                    })
            })
            .transpose()
    };
    let phase = |weather: &str,
                 (average_s, shortest_s): (Option<f64>, Option<f64>),
                 (average, shortest): (Duration, Duration)| {
        let given = time(
            &format!("average_{weather}_s"),
            average_s,
            MIN_RAIN_AVERAGE_S,
        )?;
        let least = time(&format!("shortest_{weather}_s"), shortest_s, 0.0)?;
        let average = given.unwrap_or(average.max(least.unwrap_or_default()).max(warning));
        let shortest = least.unwrap_or(shortest.min(average));
        if average < shortest {
            return Err(invalid(format!(
                "rain: average_{weather}_s must not be below shortest_{weather}_s"
            )));
        }
        if average < warning {
            return Err(invalid(format!(
                "rain: average_{weather}_s must not be below warning_s, \
                 as every change is announced that long before"
            )));
        }
        Ok((average, shortest))
    };
    let defaults = RandomRain::default();
    let (average_dry, shortest_dry) = phase(
        "dry",
        (file.average_dry_s, file.shortest_dry_s),
        (defaults.average_dry, defaults.shortest_dry),
    )?;
    let (average_rain, shortest_rain) = phase(
        "rain",
        (file.average_rain_s, file.shortest_rain_s),
        (defaults.average_rain, defaults.shortest_rain),
    )?;
    Ok(RandomRain {
        average_dry,
        average_rain,
        shortest_rain,
        shortest_dry,
    })
}

fn rain_rules(file: RainFile) -> Result<RainRules, ProfileError> {
    let mut warning = seconds_or_zero(file.warning_s)
        .ok_or_else(|| invalid("rain: warning_s must be 0 or more"))?;
    if file
        .random
        .as_ref()
        .is_some_and(|file| !file.has_averages())
    {
        // Such files could have any warning.
        warning = warning.min(Duration::from_secs_f64(MAX_RAIN_TIME_S));
    }
    let random = match file.random {
        None => None,
        Some(random) if random.has_grid() => {
            if random.has_averages() {
                return Err(invalid(
                    "rain: random has either average times or every_s, chance, \
                     shortest_s and longest_s, not both",
                ));
            }
            averages_of(random.grid()?, warning)
        }
        Some(random) => Some(random_rain(&random, warning)?),
    };
    Ok(RainRules {
        random,
        grid: None,
        warning,
        seed: 0,
    })
}

/// The grid on which rain comes at random by the race profile file `json`,
/// for a run begun when it was drawn so; `None` if the file has no rain at
/// random or gives it by average times.
pub fn rain_grid_of(json: &str) -> Option<RainGrid> {
    #[derive(Deserialize)]
    struct File {
        rain: Option<RainFile>,
    }
    let random = serde_json::from_str::<File>(json).ok()?.rain?.random?;
    (!random.has_averages())
        .then(|| random.grid().ok())
        .flatten()
}

fn rain_file(rules: RainRules) -> RainFile {
    RainFile {
        random: rules.random.map(random_rain_file),
        warning_s: rules.warning.as_secs_f64(),
        tire_change_s: None,
        wrong_type_penalty_s: None,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::profile::RaceProfile;
    use crate::profile::test_support::{race, race_json};

    #[test]
    fn tires_and_rain_are_off_unless_the_profile_has_them() {
        let profile = race(race_json()).unwrap();
        assert_eq!(
            (profile.rules.tires.as_ref(), profile.rules.rain.as_ref()),
            (None, None)
        );
        assert!(!profile.to_json().contains("tires"));
        let mut value = race_json();
        value["tires"] = json!({});
        value["rain"] = json!({});
        let profile = race(value).unwrap();
        assert_eq!(profile.rules.tires, Some(TireRules::default()));
        assert_eq!(profile.rules.rain, Some(RainRules::default()));
        assert_eq!(profile.practice_rules().tires, profile.rules.tires);
        assert_eq!(profile.practice_rules().rain, profile.rules.rain);
    }

    #[test]
    fn tires_and_rain_survive_writing_and_reading() {
        for (tires, rain) in [
            (json!({}), json!({})),
            (
                json!({
                    "wear_per_lap": 3.5,
                    "worn_level": 15,
                    "reminders": [40, 25],
                    "change_s": 7.5,
                    "worn": {"mode": "penalty", "penalty_s": 0.5},
                    "wrong_type_penalty_s": 0,
                    "rain_tires_dry_factor": 2,
                    "carry_between_heats": false
                }),
                json!({"random": null, "warning_s": 0}),
            ),
            (
                json!({"worn": {"mode": "laps_do_not_count"}}),
                json!({"random": {
                    "average_dry_s": 600,
                    "average_rain_s": 90.5,
                    "shortest_rain_s": 45,
                    "shortest_dry_s": 0
                }}),
            ),
        ] {
            let mut value = race_json();
            value["tires"] = tires.clone();
            value["rain"] = rain.clone();
            let profile = race(value).unwrap();
            let again = RaceProfile::from_json("short", &profile.to_json()).unwrap();
            assert_eq!(again.rules, profile.rules, "{tires} {rain}");
        }
        let mut value = race_json();
        value["rain"] = json!({"random": null});
        assert_eq!(race(value).unwrap().rules.rain.unwrap().random, None);
    }

    fn reread(profile: &RaceProfile) -> (RaceProfile, serde_json::Value) {
        let json = profile.to_json();
        let again = RaceProfile::from_json("short", &json).unwrap();
        (again, serde_json::from_str(&json).unwrap())
    }

    #[test]
    fn rain_without_tire_wear_gives_every_lane_a_tire_type() {
        let mut value = race_json();
        value["rain"] = json!({});
        let profile = race(value).unwrap();
        let defaults = TireRules::default();
        assert_eq!(
            profile.rules.tires,
            Some(TireRules::without_wear(
                defaults.change_time,
                defaults.wrong_type_penalty
            ))
        );
        assert_eq!(profile.practice_rules().tires, profile.rules.tires);
        let mut value = race_json();
        value["rain"] = json!({"tire_change_s": 8, "wrong_type_penalty_s": 0.5});
        let profile = race(value).unwrap();
        let tires = profile.rules.tires.clone().unwrap();
        assert!(!tires.wear);
        assert_eq!(tires.change_time, Duration::from_secs(8));
        assert_eq!(tires.wrong_type_penalty, Duration::from_millis(500));
        let (again, file) = reread(&profile);
        assert_eq!(again.rules, profile.rules);
        assert_eq!(file.get("tires"), None);
        assert_eq!(file["rain"]["tire_change_s"], 8.0);
    }

    #[test]
    fn an_older_profile_with_tires_and_rain_races_as_before() {
        // Before, the change time and the penalty for the wrong type were
        // in the tires section also with rain.
        let mut value = race_json();
        value["tires"] = json!({
            "wear_per_lap": 3,
            "change_s": 7.5,
            "wrong_type_penalty_s": 2,
            "rain_tires_dry_factor": 2
        });
        value["rain"] = json!({"random": null, "warning_s": 10});
        let profile = race(value).unwrap();
        let tires = profile.rules.tires.clone().unwrap();
        assert_eq!(
            tires,
            TireRules {
                wear_per_lap: 3.0,
                change_time: Duration::from_millis(7_500),
                wrong_type_penalty: Duration::from_secs(2),
                rain_tires_dry_factor: 2.0,
                ..TireRules::default()
            }
        );
        // Written back, they move to the rain section.
        let (again, file) = reread(&profile);
        assert_eq!(again.rules, profile.rules);
        assert_eq!(file["tires"].get("change_s"), None);
        assert_eq!(file["tires"].get("wrong_type_penalty_s"), None);
        assert_eq!(file["rain"]["tire_change_s"], 7.5);
        assert_eq!(file["rain"]["wrong_type_penalty_s"], 2.0);
        // Without rain the tires section keeps them as before.
        let mut value = race_json();
        value["tires"] = json!({"change_s": 7.5, "wrong_type_penalty_s": 2});
        let profile = race(value).unwrap();
        let (again, file) = reread(&profile);
        assert_eq!(again.rules, profile.rules);
        assert_eq!(file["tires"]["change_s"], 7.5);
        assert_eq!(file["tires"]["wrong_type_penalty_s"], 2.0);
        assert_eq!(file.get("rain"), None);
    }

    #[test]
    fn the_rain_section_sets_the_change_and_the_penalty_with_wear_too() {
        let mut value = race_json();
        value["tires"] = json!({"change_s": 7.5, "wrong_type_penalty_s": 2});
        value["rain"] = json!({"tire_change_s": 3, "wrong_type_penalty_s": 0});
        let tires = race(value).unwrap().rules.tires.unwrap();
        assert!(tires.wear);
        assert_eq!(tires.change_time, Duration::from_secs(3));
        assert_eq!(tires.wrong_type_penalty, Duration::ZERO);
    }

    /// The rain of a profile with the rain section `rain`, which is written
    /// back by average times and reads the same then.
    fn rain_of(rain: serde_json::Value) -> RainRules {
        let mut value = race_json();
        value["rain"] = rain.clone();
        let profile = race(value).unwrap_or_else(|error| panic!("{rain}: {error}"));
        let (again, file) = reread(&profile);
        assert_eq!(again.rules, profile.rules, "{rain}");
        for old in ["every_s", "chance", "shortest_s", "longest_s"] {
            assert_eq!(file["rain"]["random"].get(old), None, "{rain}");
        }
        profile.rules.rain.unwrap()
    }

    /// Average times in seconds.
    fn averages(dry: f64, rain: f64, shortest_rain: f64, shortest_dry: f64) -> RandomRain {
        RandomRain {
            average_dry: Duration::from_secs_f64(dry),
            average_rain: Duration::from_secs_f64(rain),
            shortest_rain: Duration::from_secs_f64(shortest_rain),
            shortest_dry: Duration::from_secs_f64(shortest_dry),
        }
    }

    #[test]
    fn rain_on_a_grid_is_read_as_the_averages_that_come_closest() {
        let grid = |every: f64, chance: f64, shortest: f64, longest: f64| {
            let random = json!({
                "every_s": every, "chance": chance, "shortest_s": shortest, "longest_s": longest
            });
            rain_of(json!({"random": random, "warning_s": 30})).random
        };
        for (old, new) in [
            // The defaults of before.
            (
                grid(300.0, 20.0, 120.0, 300.0),
                averages(1_500.0, 210.0, 120.0, 60.0),
            ),
            (
                grid(240.0, 30.0, 60.0, 180.0),
                averages(800.0, 120.0, 60.0, 60.0),
            ),
            // At every slot, always as long.
            (
                grid(300.0, 100.0, 120.0, 120.0),
                averages(300.0, 120.0, 120.0, 60.0),
            ),
            // Shorter than the warning.
            (grid(5.0, 100.0, 2.0, 4.0), averages(30.0, 30.0, 2.0, 30.0)),
            // Longer than a race profile takes now.
            (
                grid(300.0, 1e-300, 90_000.0, 1e9),
                averages(86_400.0, 86_400.0, 86_400.0, 60.0),
            ),
        ] {
            assert_eq!(old, Some(new));
        }
        // Without a chance it never rained at random.
        assert_eq!(grid(300.0, 0.0, 120.0, 300.0), None);
        // Missing fields are those of before.
        let rain = rain_of(json!({"random": {"every_s": 60}}));
        assert_eq!(rain.random, Some(averages(300.0, 210.0, 120.0, 60.0)));
        let unwarned = json!({
            "random": {"every_s": 0.01, "chance": 100, "shortest_s": 0.01, "longest_s": 0.01},
            "warning_s": 0
        });
        let rain = rain_of(unwarned);
        assert_eq!(rain.random, Some(averages(1.0, 1.0, 0.01, 1.0)));
        // Any warning, also one longer than the times may be.
        for random in [json!({"every_s": 300}), json!({})] {
            let rain = rain_of(json!({"random": random, "warning_s": 200_000}));
            assert_eq!(rain.warning, Duration::from_secs(86_400));
            assert_eq!(rain.random, Some(averages(86_400.0, 86_400.0, 120.0, 60.0)));
        }
    }

    #[test]
    fn averages_that_say_nothing_else_are_the_rain_of_before() {
        let before = averages(1_500.0, 210.0, 120.0, 60.0);
        assert_eq!(rain_of(json!({})).random, Some(before));
        assert_eq!(rain_of(json!({"random": {}})).random, Some(before));
        // A missing time gives way to those given.
        let rain = rain_of(json!({"random": {"average_rain_s": 40, "shortest_dry_s": 3_000}}));
        assert_eq!(rain.random, Some(averages(3_000.0, 40.0, 40.0, 3_000.0)));
    }

    #[test]
    fn an_average_that_cannot_be_reached_is_refused_with_the_reason() {
        for (random, reason) in [
            (
                json!({"average_dry_s": 60, "shortest_dry_s": 61}),
                "average_dry_s must not be below shortest_dry_s",
            ),
            (
                json!({"average_rain_s": 60, "shortest_rain_s": 90}),
                "average_rain_s must not be below shortest_rain_s",
            ),
            (
                json!({"average_rain_s": 20, "shortest_rain_s": 10}),
                "average_rain_s must not be below warning_s",
            ),
            (
                json!({"average_dry_s": 20}),
                "average_dry_s must not be below warning_s",
            ),
            (
                json!({"average_dry_s": 0}),
                "average_dry_s must be from 1 to 86400",
            ),
        ] {
            let mut value = race_json();
            value["rain"] = json!({"random": random, "warning_s": 30});
            let error = race(value).unwrap_err().to_string();
            assert!(error.contains(reason), "{error}");
        }
        // An average as long as the shortest time and the warning is taken.
        let rain = json!({
            "random": {"average_dry_s": 30, "average_rain_s": 30, "shortest_rain_s": 30},
            "warning_s": 30
        });
        assert_eq!(rain_of(rain).random, Some(averages(30.0, 30.0, 30.0, 30.0)));
    }

    #[test]
    fn the_grid_of_a_file_is_there_for_the_run_it_began() {
        let grid = |rain: serde_json::Value| rain_grid_of(&json!({ "rain": rain }).to_string());
        assert_eq!(
            grid(json!({
                "random": {"every_s": 60, "chance": 50, "shortest_s": 30, "longest_s": 40.5},
                "warning_s": 2
            })),
            Some(RainGrid {
                every: Duration::from_secs(60),
                chance: 50.0,
                shortest: Duration::from_secs(30),
                longest: Duration::from_millis(40_500),
            })
        );
        let before = RainGrid {
            every: Duration::from_secs(300),
            chance: 20.0,
            shortest: Duration::from_secs(120),
            longest: Duration::from_secs(300),
        };
        assert_eq!(grid(json!({})), Some(before));
        assert_eq!(grid(json!({"random": null})), None);
        assert_eq!(grid(json!({"random": {"average_dry_s": 600}})), None);
        assert_eq!(rain_grid_of("{}"), None);
        assert_eq!(rain_grid_of(r#"{"rain": null}"#), None);
    }

    #[test]
    fn tires_and_rain_out_of_range_are_refused() {
        for (key, section) in [
            ("tires", json!({"wear_per_lap": 0})),
            ("tires", json!({"worn_level": 101})),
            ("tires", json!({"reminders": [0]})),
            ("tires", json!({"change_s": 0})),
            (
                "tires",
                json!({"worn": {"mode": "penalty", "penalty_s": 0}}),
            ),
            ("tires", json!({"wrong_type_penalty_s": -1})),
            ("tires", json!({"rain_tires_dry_factor": 0.5})),
            ("tires", json!({"grip": 1})),
            ("rain", json!({"random": {"every_s": 0}})),
            ("rain", json!({"random": {"chance": 120}})),
            (
                "rain",
                json!({"random": {"shortest_s": 60, "longest_s": 30}}),
            ),
            ("rain", json!({"random": {"average_dry_s": 0.5}})),
            ("rain", json!({"random": {"average_rain_s": 90_000}})),
            ("rain", json!({"random": {"shortest_dry_s": -1}})),
            ("rain", json!({"random": {"every": 60}})),
            (
                "rain",
                json!({"random": {"average_dry_s": 600, "chance": 20}}),
            ),
            ("rain", json!({"warning_s": -5})),
            ("rain", json!({"tire_change_s": 0})),
            ("rain", json!({"wrong_type_penalty_s": -1})),
        ] {
            let mut value = race_json();
            value[key] = section.clone();
            assert!(race(value).is_err(), "{key} {section}");
        }
    }
}
