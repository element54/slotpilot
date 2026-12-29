//! How many runs have rain, counted from the weather the race logic draws.
//! The race profile editor says the chance of rain beside the average
//! times; its test (`ui/src/lib/profiles/rainChance.test.ts`) holds its
//! formula to these counts, in `schemas/examples/rain-chances.json`.
//!
//! `UPDATE_RAIN_CHANCES=1 cargo test -p slotpilot-store --test
//! rain_chances` writes the file anew.

use std::fs;
use std::time::Duration;

use serde_json::{Value, json};
use slotpilot_core::{RainRules, RandomRain, Weather, WeatherChange};

const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../schemas/examples/rain-chances.json"
);
const RUNS: u64 = 20_000;

/// The share of runs of each of `lengths_s` in which it rained.
fn shares(average_dry_s: u64, shortest_dry_s: u64, warning_s: u64, lengths_s: &[u64]) -> Vec<f64> {
    let longest = Duration::from_secs(*lengths_s.iter().max().unwrap());
    let first: Vec<Option<Duration>> = (0..RUNS)
        .map(|seed| {
            let rules = RainRules {
                random: Some(RandomRain {
                    average_dry: Duration::from_secs(average_dry_s),
                    shortest_dry: Duration::from_secs(shortest_dry_s),
                    ..RandomRain::default()
                }),
                grid: None,
                warning: Duration::from_secs(warning_s),
                seed,
            };
            Weather::new(rules)
                .advance(longest)
                .iter()
                .find(|event| event.kind == WeatherChange::Changed { rain: true })
                .map(|event| event.clock)
        })
        .collect();
    lengths_s
        .iter()
        .map(|&length_s| {
            let end = Duration::from_secs(length_s);
            let rained = first.iter().filter(|at| at.is_some_and(|at| at < end));
            rained.count() as f64 / RUNS as f64
        })
        .collect()
}

#[test]
fn the_rain_chances_of_the_editor_are_those_of_the_race_logic() {
    let lengths = [20, 45, 60, 300, 600, 900, 1_800, 7_200];
    let mut counted = Vec::new();
    for (average_dry_s, shortest_dry_s, warning_s) in [
        // A new race profile, and one of before converted.
        (1_200, 60, 30),
        (1_500, 60, 30),
        // The shortest dry time does not hold at the start.
        (1_200, 1_200, 30),
        // Without a warning, and with a long one.
        (300, 60, 0),
        (600, 60, 290),
        // Always as long.
        (45, 45, 45),
    ] {
        let shares = shares(average_dry_s, shortest_dry_s, warning_s, &lengths);
        for (length_s, share) in lengths.iter().zip(shares) {
            counted.push(json!({
                "average_dry_s": average_dry_s,
                "warning_s": warning_s,
                "length_s": length_s,
                "share": share
            }));
        }
    }
    if std::env::var_os("UPDATE_RAIN_CHANCES").is_some() {
        let text = serde_json::to_string_pretty(&counted).unwrap();
        fs::write(FILE, text + "\n").unwrap();
    }
    let written: Vec<Value> = serde_json::from_str(&fs::read_to_string(FILE).unwrap()).unwrap();
    assert_eq!(written, counted, "write it anew with UPDATE_RAIN_CHANCES=1");
}
