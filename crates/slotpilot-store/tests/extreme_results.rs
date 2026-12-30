//! Results whose numbers no run gives, as a file of another installation may
//! hold them: every number of a result in turn at its extremes, through all
//! that reads saved results. Nothing may panic, run over or take memory by
//! such a number.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use serde_json::{Value, json};
use slotpilot_store::lap_log::UsualLaps;
use slotpilot_store::{
    Database, MAX_ENTRY_RUNS, MAX_QUALIFYING_RUNS, MAX_RESULT_LAPS, PenaltyTarget, PointsScheme,
    RaceResult, ResultCorrectionKind, ResultPenaltyKind, RoundSlot, SeriesId, SeriesInput,
    SeriesKind, StatisticsFilter, TieBreak, car_statistics, driver_statistics, duel,
    foreign_result_fits, ghost_laps, highlights, overview, recent_results, run_facts, series_csv,
    team_statistics, track_records,
};

/// A result with every number a result can have (as no single run would).
const EVERY_NUMBER: &str = include_str!("data/every-number.result.json");

const KINDS: [&str; 5] = ["race", "heat", "qualifying", "practice", "meeting"];

/// The JSON pointers of every number in `value`, by where it is, whatever
/// the place in its list.
fn numbers(value: &Value) -> BTreeMap<String, Vec<String>> {
    fn walk(value: &Value, at: &str, place: &str, found: &mut BTreeMap<String, Vec<String>>) {
        match value {
            Value::Number(_) => found.entry(place.into()).or_default().push(at.into()),
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    walk(item, &format!("{at}/{index}"), &format!("{place}/*"), found);
                }
            }
            Value::Object(fields) => {
                for (name, field) in fields {
                    walk(
                        field,
                        &format!("{at}/{name}"),
                        &format!("{place}/{name}"),
                        found,
                    );
                }
            }
            _ => {}
        }
    }
    let mut found = BTreeMap::new();
    walk(value, "", "", &mut found);
    found
}

/// Saves `result` and has everything read it that reads saved results.
fn read_everywhere(db: &Database, series: SeriesId, result: &RaceResult, imported: bool) {
    let id = if imported {
        db.save_imported_result("run", result).unwrap()
    } else {
        let id = db.save_result("run", result).unwrap();
        db.take_over_results(usize::MAX, |_| false).unwrap();
        id
    };
    let saved = db.result(id).unwrap().unwrap();
    let kept = &saved.result;
    let rated = kept.consistency(50, std::slice::from_ref(kept));
    kept.to_csv(&rated);
    kept.timing_csv();
    for run in kept.runs_driven() {
        kept.of_run(run);
    }
    kept.by_stint();
    let all = db.results().unwrap();
    track_records(&all);
    ghost_laps(&all);
    recent_results(&all, 5);
    let runs = run_facts(&all, 50, &UsualLaps::default(), &Default::default());
    let filter = StatisticsFilter::default();
    overview(&runs, &filter);
    highlights(&runs, "2020", "2020");
    driver_statistics(&runs, &filter, 7, None);
    car_statistics(&runs, &filter, 1, None);
    team_statistics(&runs, &filter, 3, None);
    duel(&runs, &filter, 7, 8);
    if RoundSlot::of(kept).is_some() {
        db.assign_result(series, None, id).unwrap();
        let series = db.series(series).unwrap().unwrap();
        series_csv(&series, &db.table_of(&series).unwrap());
    }
    change(kept);
    db.update_result(id, kept).unwrap();
    db.delete_result(id).unwrap();
}

/// Corrects and penalises each entry after the run, and takes it back.
fn change(result: &RaceResult) {
    for entry in &result.entries {
        let mut result = result.clone();
        let target = PenaltyTarget {
            lane: entry.lane,
            driver: entry.driver.as_ref().map(|driver| driver.id),
            run: None,
        };
        for kind in [
            ResultCorrectionKind::SplitLap { lap: 1 },
            ResultCorrectionKind::AdjustLaps { laps: 1 },
        ] {
            if let Ok(id) = result.correct(target, kind) {
                result.revoke_correction(id).unwrap();
            }
        }
        for kind in [
            ResultPenaltyKind::Laps { laps: 1 },
            ResultPenaltyKind::Time { time_ms: 1_000 },
            ResultPenaltyKind::Disqualified {},
        ] {
            if let Ok(id) = result.give_penalty(target, kind, None) {
                result.revoke_penalty(id).unwrap();
            }
        }
    }
}

/// `whole` as a result of `kind`: only a qualifying and a practice have
/// runs, and only the overall result of a race in heats a bracket.
fn of_kind(whole: &Value, kind: &str) -> Value {
    let mut result = whole.clone();
    result["kind"] = json!(kind);
    if kind == "meeting" {
        result["ranking"] = json!("bracket");
    }
    if !["qualifying", "practice"].contains(&kind) {
        for (list, field) in [
            ("entries", "runs"),
            ("events", "run"),
            ("penalties", "run"),
            ("corrections", "run"),
        ] {
            for item in result[list].as_array_mut().unwrap() {
                item.as_object_mut().unwrap().remove(field);
            }
        }
    }
    result
}

#[test]
fn no_number_of_a_result_brings_its_readers_down() {
    let whole: Value = serde_json::from_str(EVERY_NUMBER).unwrap();
    let mut failed = Vec::new();
    for kind in ["race", "qualifying", "practice"] {
        let whole = of_kind(&whole, kind);
        for (place, pointers) in &numbers(&whole) {
            // Entries as those of the run.
            if place.starts_with("/standings_after") {
                continue;
            }
            let (mut db, mut series) = database();
            for value in [json!(0), json!(i64::MIN), json!(i64::MAX), json!(u64::MAX)] {
                // The first alone, then all of them.
                for count in [1, usize::MAX] {
                    let mut changed = whole.clone();
                    for pointer in pointers.iter().take(count) {
                        *changed.pointer_mut(pointer).unwrap() = value.clone();
                    }
                    let Ok(result) = serde_json::from_value::<RaceResult>(changed) else {
                        continue;
                    };
                    let imported = count == 1;
                    let read = catch_unwind(AssertUnwindSafe(|| {
                        read_everywhere(&db, series, &result, imported);
                    }));
                    if read.is_err() {
                        failed.push(format!("{kind} {place} = {value}"));
                        (db, series) = database();
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn a_result_of_elsewhere_with_a_number_no_run_gives_is_refused() {
    let whole: Value = serde_json::from_str(EVERY_NUMBER).unwrap();
    for kind in KINDS {
        let whole = of_kind(&whole, kind);
        let result: RaceResult = serde_json::from_value(whole.clone()).unwrap();
        assert!(foreign_result_fits(&result), "{kind}");
        for (place, pointers) in numbers(&whole) {
            // Ids of drivers, cars and teams are replaced anyway, the years
            // of birth are the schema's.
            let id = [
                "driver/id",
                "drivers/*/id",
                "car/id",
                "team/id",
                "birth_year",
            ];
            let who = [
                "sides/*/driver",
                "driver_changes/*/driver",
                "lap_drivers/*",
                "events/*/driver",
            ];
            if id.iter().chain(&who).any(|end| place.ends_with(end)) {
                continue;
            }
            for value in [
                json!(-1),
                json!(10_000_000_000_000_u64),
                json!(u64::MAX),
                json!(i64::MIN),
                json!(1e308),
                json!(-1e308),
            ] {
                let mut changed = whole.clone();
                *changed.pointer_mut(&pointers[0]).unwrap() = value.clone();
                let Ok(result) = serde_json::from_value::<RaceResult>(changed) else {
                    continue;
                };
                // Fewer laps, and what comes before the start, can be.
                if value == json!(-1) && (place.ends_with("at_s") || place.ends_with("laps")) {
                    continue;
                }
                assert!(!foreign_result_fits(&result), "{kind} {place} = {value}");
            }
        }
    }
}

#[test]
fn a_result_of_elsewhere_has_no_longer_lists_than_a_run_makes() {
    let whole: Value = serde_json::from_str(EVERY_NUMBER).unwrap();
    let fits = |kind: &str, change: &dyn Fn(&mut RaceResult)| {
        let mut result = serde_json::from_value(of_kind(&whole, kind)).unwrap();
        change(&mut result);
        foreign_result_fits(&result)
    };
    let laps = |count: usize| {
        move |result: &mut RaceResult| result.entries[0].lap_times_s = vec![5.0; count]
    };
    assert!(fits("race", &laps(MAX_RESULT_LAPS)));
    assert!(!fits("race", &laps(MAX_RESULT_LAPS + 1)));
    let runs = |count: usize| {
        move |result: &mut RaceResult| {
            let run = result.entries[0].runs[0].clone();
            result.entries[0].runs = vec![run; count];
        }
    };
    assert!(fits("practice", &runs(MAX_ENTRY_RUNS)));
    assert!(!fits("practice", &runs(MAX_ENTRY_RUNS + 1)));
    // A practice counts the stints of all its drivers in turn.
    let numbered =
        |number: usize| move |result: &mut RaceResult| result.entries[0].runs[0].run = number;
    assert!(fits("qualifying", &numbered(MAX_QUALIFYING_RUNS)));
    assert!(!fits("qualifying", &numbered(MAX_QUALIFYING_RUNS + 1)));
    assert!(fits("practice", &numbered(MAX_QUALIFYING_RUNS + 1)));
}

fn database() -> (Database, SeriesId) {
    let db = Database::open_in_memory().unwrap();
    let series = db
        .create_series(&SeriesInput {
            name: "Cup".into(),
            kind: SeriesKind::Teams,
            scheme: PointsScheme::f1(),
            drop_results: 0,
            tie_break: TieBreak::Places,
        })
        .unwrap();
    (db, SeriesId(series.id))
}
