//! The driving style section of a race profile.

use std::time::Duration;

use super::fuel::percent;
use super::race::on;
use super::{ProfileError, invalid};
use serde::{Deserialize, Serialize};
use slotpilot_core::{DrivingStyle, StyleReference};

/// Fuel and tire wear by driving style; missing: the same every lap.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DrivingStyleFile {
    #[serde(default = "on")]
    fuel: bool,
    #[serde(default = "on")]
    tires: bool,
    #[serde(default)]
    reference: StyleReferenceFile,
    #[serde(default = "default_fast_factor")]
    fast_factor: f64,
    #[serde(default = "default_slow_factor")]
    slow_factor: f64,
    #[serde(default = "default_slow_percent")]
    slow_percent: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StyleReferenceFile {
    #[default]
    OwnBest,
    FastestOfAll,
}

fn default_fast_factor() -> f64 {
    DrivingStyle::default().fast_factor
}

fn default_slow_factor() -> f64 {
    DrivingStyle::default().slow_factor
}

fn default_slow_percent() -> f64 {
    DrivingStyle::default().slow_percent
}

/// The most a factor of the driving style may be.
pub const MAX_STYLE_FACTOR: f64 = 10.0;

/// The rules of a `driving_style` section, with `pit_stand` the least
/// stand of a pit stop; `None` when it applies to neither fuel nor tires.
pub(super) fn driving_style(
    file: DrivingStyleFile,
    pit_stand: Duration,
) -> Result<Option<DrivingStyle>, ProfileError> {
    let factor = |value: f64| value.is_finite() && value > 0.0 && value <= MAX_STYLE_FACTOR;
    if !factor(file.fast_factor) || !factor(file.slow_factor) {
        return Err(invalid(
            "driving_style: fast_factor and slow_factor must be above 0 and at most 10",
        ));
    }
    if !percent(file.slow_percent) {
        return Err(invalid(
            "driving_style: slow_percent must be above 0 and at most 100",
        ));
    }
    Ok((file.fuel || file.tires).then_some(DrivingStyle {
        fuel: file.fuel,
        tires: file.tires,
        reference: match file.reference {
            StyleReferenceFile::OwnBest => StyleReference::OwnBest,
            StyleReferenceFile::FastestOfAll => StyleReference::FastestOfAll,
        },
        fast_factor: file.fast_factor,
        slow_factor: file.slow_factor,
        slow_percent: file.slow_percent,
        pit_stand,
    }))
}

pub(super) fn driving_style_file(style: DrivingStyle) -> DrivingStyleFile {
    DrivingStyleFile {
        fuel: style.fuel,
        tires: style.tires,
        reference: match style.reference {
            StyleReference::OwnBest => StyleReferenceFile::OwnBest,
            StyleReference::FastestOfAll => StyleReferenceFile::FastestOfAll,
        },
        fast_factor: style.fast_factor,
        slow_factor: style.slow_factor,
        slow_percent: style.slow_percent,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::profile::RaceProfile;
    use crate::profile::test_support::{race, race_json};

    #[test]
    fn driving_style_is_off_unless_the_profile_has_it() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.rules.driving_style, None);
        assert!(!profile.to_json().contains("driving_style"));
        let mut value = race_json();
        value["driving_style"] = json!({});
        let profile = race(value).unwrap();
        assert_eq!(profile.rules.driving_style, Some(DrivingStyle::default()));
        assert_eq!(
            profile.practice_rules().driving_style,
            profile.rules.driving_style
        );
        let mut value = race_json();
        value["driving_style"] = json!({"fuel": false, "tires": false});
        assert_eq!(race(value).unwrap().rules.driving_style, None);
    }

    #[test]
    fn driving_style_takes_the_least_stand_of_a_pit_stop() {
        let mut value = race_json();
        value["driving_style"] = json!({});
        value["pit_stops"] = json!({"min_stand_s": 2.5});
        let style = race(value).unwrap().rules.driving_style.unwrap();
        assert_eq!(style.pit_stand, Duration::from_millis(2_500));
    }

    #[test]
    fn driving_style_survives_writing_and_reading() {
        for style in [
            json!({}),
            json!({
                "fuel": false,
                "tires": true,
                "reference": "fastest_of_all",
                "fast_factor": 2,
                "slow_factor": 0.5,
                "slow_percent": 30
            }),
            json!({"tires": false, "reference": "own_best"}),
        ] {
            let mut value = race_json();
            value["driving_style"] = style.clone();
            let profile = race(value).unwrap();
            let again = RaceProfile::from_json("short", &profile.to_json()).unwrap();
            assert_eq!(again.rules, profile.rules, "{style}");
        }
    }

    #[test]
    fn driving_style_out_of_range_is_refused() {
        for style in [
            json!({"fast_factor": 0}),
            json!({"slow_factor": 11}),
            json!({"slow_percent": 0}),
            json!({"slow_percent": 101}),
            json!({"reference": "leader"}),
            json!({"pace": 1}),
        ] {
            let mut value = race_json();
            value["driving_style"] = style.clone();
            assert!(race(value).is_err(), "{style}");
        }
    }
}
