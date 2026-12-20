//! The fuel section of a race profile.

use std::collections::BTreeSet;
use std::time::Duration;

use super::{ProfileError, invalid, positive_seconds};
use serde::{Deserialize, Serialize};
use slotpilot_core::{EmptyTank, FULL_TANK, FuelRules, Refuelling};

/// Fuel for races and practice; amounts in percent of a full tank.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FuelFile {
    consumption_per_lap: f64,
    #[serde(default = "default_low_level")]
    low_level: f64,
    #[serde(default = "default_reminders")]
    reminders: Vec<u8>,
    #[serde(default = "default_refuel")]
    refuel: RefuelFile,
    #[serde(default = "default_refuel_delay")]
    delay_s: f64,
    #[serde(default = "default_empty_tank")]
    empty_tank: EmptyTankFile,
    /// Missing in files from before the setting; always written.
    #[serde(default = "default_carry_between_heats")]
    carry_between_heats: bool,
}

#[derive(Serialize, Deserialize)]
// Struct variants, so that unknown fields are refused for every mode.
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum RefuelFile {
    Rate { per_second: f64 },
    Amount { amount: f64 },
    Full {},
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum EmptyTankFile {
    LapsDoNotCount {},
    Penalty { penalty_s: f64 },
}

// What a file leaves out is as in the core's default rules.

fn default_low_level() -> f64 {
    FuelRules::default().low_level
}

fn default_reminders() -> Vec<u8> {
    FuelRules::default().reminders
}

fn default_refuel() -> RefuelFile {
    fuel_file(FuelRules::default()).refuel
}

fn default_refuel_delay() -> f64 {
    FuelRules::default().delay.as_secs_f64()
}

fn default_empty_tank() -> EmptyTankFile {
    fuel_file(FuelRules::default()).empty_tank
}

fn default_carry_between_heats() -> bool {
    FuelRules::default().carry_between_heats
}

/// Whether the reminder levels are whole percents from 1 to 99, none of
/// them twice.
pub(super) fn valid_reminders(reminders: &[u8]) -> bool {
    let distinct: BTreeSet<_> = reminders.iter().collect();
    distinct.len() == reminders.len() && reminders.iter().all(|level| (1..100).contains(level))
}

/// A percentage above 0 and at most a full tank.
pub(super) fn percent(value: f64) -> bool {
    value.is_finite() && value > 0.0 && value <= FULL_TANK
}

pub(super) fn fuel_rules(file: FuelFile) -> Result<FuelRules, ProfileError> {
    if !percent(file.consumption_per_lap) {
        return Err(invalid(
            "fuel: consumption_per_lap must be above 0 and at most 100",
        ));
    }
    if !(file.low_level.is_finite() && (0.0..=FULL_TANK).contains(&file.low_level)) {
        return Err(invalid("fuel: low_level must be from 0 to 100"));
    }
    if !valid_reminders(&file.reminders) {
        return Err(invalid(
            "fuel: reminders must be different whole percents from 1 to 99",
        ));
    }
    let refuelling = match file.refuel {
        RefuelFile::Rate { per_second } if per_second.is_finite() && per_second > 0.0 => {
            Refuelling::Rate { per_second }
        }
        RefuelFile::Rate { .. } => return Err(invalid("fuel: per_second must be above 0")),
        RefuelFile::Amount { amount } if percent(amount) => Refuelling::Amount(amount),
        RefuelFile::Amount { .. } => {
            return Err(invalid("fuel: amount must be above 0 and at most 100"));
        }
        RefuelFile::Full {} => Refuelling::Full,
    };
    let delay = if file.delay_s == 0.0 {
        Duration::ZERO
    } else {
        positive_seconds(file.delay_s).ok_or_else(|| invalid("fuel: delay_s must be 0 or more"))?
    };
    let empty_tank = match file.empty_tank {
        EmptyTankFile::LapsDoNotCount {} => EmptyTank::LapsDoNotCount,
        EmptyTankFile::Penalty { penalty_s } => EmptyTank::Penalty(
            positive_seconds(penalty_s)
                .ok_or_else(|| invalid("fuel: penalty_s must be above 0"))?,
        ),
    };
    Ok(FuelRules {
        consumption_per_lap: file.consumption_per_lap,
        low_level: file.low_level,
        reminders: file.reminders,
        refuelling,
        delay,
        empty_tank,
        carry_between_heats: file.carry_between_heats,
    })
}

pub(super) fn fuel_file(rules: FuelRules) -> FuelFile {
    FuelFile {
        consumption_per_lap: rules.consumption_per_lap,
        low_level: rules.low_level,
        reminders: rules.reminders,
        refuel: match rules.refuelling {
            Refuelling::Rate { per_second } => RefuelFile::Rate { per_second },
            Refuelling::Amount(amount) => RefuelFile::Amount { amount },
            Refuelling::Full => RefuelFile::Full {},
        },
        delay_s: rules.delay.as_secs_f64(),
        empty_tank: match rules.empty_tank {
            EmptyTank::LapsDoNotCount => EmptyTankFile::LapsDoNotCount {},
            EmptyTank::Penalty(penalty) => EmptyTankFile::Penalty {
                penalty_s: penalty.as_secs_f64(),
            },
        },
        carry_between_heats: rules.carry_between_heats,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::profile::RaceProfile;
    use crate::profile::test_support::{race, race_json};

    #[test]
    fn reads_fuel_with_defaults() {
        let mut value = race_json();
        value["fuel"] = json!({"consumption_per_lap": 4.5});
        assert_eq!(
            race(value).unwrap().rules.fuel,
            Some(FuelRules {
                consumption_per_lap: 4.5,
                low_level: 20.0,
                reminders: vec![20, 10, 5],
                refuelling: Refuelling::Rate { per_second: 15.0 },
                delay: Duration::from_secs(2),
                empty_tank: EmptyTank::LapsDoNotCount,
                carry_between_heats: true,
            })
        );
        assert_eq!(race(race_json()).unwrap().rules.fuel, None);
    }

    #[test]
    fn reads_every_fuel_setting() {
        let mut value = race_json();
        value["fuel"] = json!({
            "consumption_per_lap": 10,
            "low_level": 0,
            "reminders": [30, 7],
            "refuel": {"mode": "amount", "amount": 40},
            "delay_s": 0,
            "empty_tank": {"mode": "penalty", "penalty_s": 2.5},
            "carry_between_heats": false,
        });
        assert_eq!(
            race(value.clone()).unwrap().rules.fuel,
            Some(FuelRules {
                consumption_per_lap: 10.0,
                low_level: 0.0,
                reminders: vec![30, 7],
                refuelling: Refuelling::Amount(40.0),
                delay: Duration::ZERO,
                empty_tank: EmptyTank::Penalty(Duration::from_millis(2_500)),
                carry_between_heats: false,
            })
        );
        value["fuel"]["refuel"] = json!({"mode": "full"});
        assert_eq!(
            race(value).unwrap().rules.fuel.unwrap().refuelling,
            Refuelling::Full
        );
    }

    #[test]
    fn a_profile_says_whether_fuel_is_taken_to_the_next_heat() {
        let mut value = race_json();
        value["fuel"] = json!({"consumption_per_lap": 4.5});
        // A file from before the setting gets it switched on, and says so
        // once it is written again.
        let written: Value = serde_json::from_str(&race(value.clone()).unwrap().to_json()).unwrap();
        assert_eq!(written["fuel"]["carry_between_heats"], true);
        value["fuel"]["carry_between_heats"] = json!(false);
        let written: Value = serde_json::from_str(&race(value.clone()).unwrap().to_json()).unwrap();
        assert_eq!(written["fuel"]["carry_between_heats"], false);
        value["fuel"]["carry_between_heats"] = json!("no");
        assert!(race(value).is_err());
    }

    #[test]
    fn practice_uses_the_fuel_of_the_profile() {
        assert_eq!(race(race_json()).unwrap().practice_rules().fuel, None);
        let mut value = race_json();
        value["fuel"] = json!({"consumption_per_lap": 4.5});
        let profile = race(value).unwrap();
        assert_eq!(profile.practice_rules().fuel, profile.rules.fuel);
    }

    #[test]
    fn fuel_survives_writing_and_reading() {
        for fuel in [
            json!({"consumption_per_lap": 3}),
            json!({
                "consumption_per_lap": 7.5,
                "low_level": 15,
                "reminders": [],
                "refuel": {"mode": "full"},
                "delay_s": 2,
                "empty_tank": {"mode": "penalty", "penalty_s": 3},
            }),
        ] {
            let mut value = race_json();
            value["fuel"] = fuel;
            let profile = race(value).unwrap();
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
    }
}
