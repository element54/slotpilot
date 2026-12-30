//! Results whose numbers no run gives, as a file of another installation may
//! hold them: every number of a result in turn at its extremes, through all
//! that reads saved results. Nothing may panic, run over or take memory by
//! such a number.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::Deserialize;
use serde_json::{Value, json};
use slotpilot_store::lap_log::UsualLaps;
use slotpilot_store::{
    Database, MAX_ENTRY_RUNS, MAX_QUALIFYING_RUNS, MAX_RESULT_LAPS, PenaltyTarget, PointsScheme,
    RaceResult, ResultCorrectionKind, ResultPenaltyKind, RoundInput, Series, SeriesId, SeriesInput,
    SeriesKind, StatisticsFilter, TieBreak, car_statistics, driver_statistics, duel,
    foreign_result_fits, ghost_laps, highlights, overview, recent_results, run_facts, series_csv,
    series_table, team_statistics, track_records,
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

/// Saves `result` and has everything read it that reads saved results;
/// `series` has a round for the first result.
fn read_everywhere(db: &Database, series: &Series, result: &RaceResult, imported: bool) {
    let id = if imported {
        db.save_imported_result("run", result).unwrap()
    } else {
        let id = db.save_result("run", result).unwrap();
        db.take_over_results(usize::MAX, |_| false).unwrap();
        id
    };
    let all = db.results().unwrap();
    db.delete_result(id).unwrap();
    let kept = &all[0].result;
    let rated = kept.consistency(50, std::slice::from_ref(kept));
    kept.to_csv(&rated);
    kept.timing_csv();
    for run in kept.runs_driven() {
        kept.of_run(run);
    }
    kept.by_stint();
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
    series_csv(series, &series_table(series, &[(1, kept.clone())].into()));
    change(kept);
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

/// Sets every number of a result of `kind` to its extremes. Reading holds a
/// number to its bounds, so the lowest and the highest its type takes are
/// enough.
fn sweep(kind: &str) {
    let mut failed = Vec::new();
    let series = series();
    let mut db = Database::open_in_memory().unwrap();
    let mut whole = of_kind(&serde_json::from_str(EVERY_NUMBER).unwrap(), kind);
    // Entries as those of the run.
    whole["standings_after"] = json!([]);
    for (place, pointers) in &numbers(&whole) {
        // A practice has no penalties and corrections, and what reads a
        // bracket asks for no kind.
        let elsewhere: &[&str] = match kind {
            "race" => &[],
            "qualifying" => &["/bracket"],
            _ => &["/bracket", "/penalties", "/corrections"],
        };
        if elsewhere.iter().any(|part| place.starts_with(part)) {
            continue;
        }
        let mut changed = whole.clone();
        let mut with = |value: &Value, count: usize| {
            for (index, pointer) in pointers.iter().enumerate() {
                let was = || whole.pointer(pointer).unwrap();
                let value = if index < count { value } else { was() };
                *changed.pointer_mut(pointer).unwrap() = value.clone();
            }
            RaceResult::deserialize(&changed).ok()
        };
        // The first its type takes, at every item of its list and, the
        // highest, at the first alone too.
        let every = pointers.len();
        let lowest = [json!(i64::MIN), json!(0)];
        let highest = [json!(u64::MAX), json!(i64::MAX), json!(u32::MAX)];
        let mut ways = vec![("lowest", &lowest[..], every), ("highest", &highest, every)];
        if every > 1 {
            ways.push(("highest", &highest, 1));
        }
        for (end, values, count) in ways {
            let result = values.iter().find_map(|value| with(value, count));
            let Some(result) = result else { continue };
            // Only one driven here goes into the lap log with all it has.
            let imported = count < every;
            let read = catch_unwind(AssertUnwindSafe(|| {
                read_everywhere(&db, &series, &result, imported);
            }));
            if read.is_err() {
                failed.push(format!("{kind} {place} = {end}"));
                db = Database::open_in_memory().unwrap();
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn no_number_of_a_race_brings_its_readers_down() {
    sweep("race");
}

#[test]
fn no_number_of_a_qualifying_brings_its_readers_down() {
    sweep("qualifying");
}

#[test]
fn no_number_of_a_practice_brings_its_readers_down() {
    sweep("practice");
}

#[test]
fn no_number_of_a_race_in_heats_brings_down_what_works_its_result_out() {
    let whole: Value = serde_json::from_str(EVERY_NUMBER).unwrap();
    let kinds = ["heat", "meeting"];
    let results = kinds.map(|kind| of_kind(&whole, kind));
    let mut failed = Vec::new();
    for (changed, kind) in kinds.iter().enumerate() {
        for (place, pointers) in numbers(&results[changed]) {
            for value in [json!(0), json!(u32::MAX), json!(u64::MAX)] {
                let mut results = results.clone();
                for pointer in &pointers {
                    *results[changed].pointer_mut(pointer).unwrap() = value.clone();
                }
                let [Ok(heat), Ok(overall)] = results.map(|r| RaceResult::deserialize(&r)) else {
                    continue;
                };
                let worked = catch_unwind(AssertUnwindSafe(|| {
                    let db = Database::open_in_memory().unwrap();
                    let id = db.save_result("run", &heat).unwrap();
                    db.save_result("run", &overall).unwrap();
                    let heat = db.result(id).unwrap().unwrap().result;
                    db.save_changed_result(id, &heat).unwrap();
                }));
                if worked.is_err() {
                    failed.push(format!("{kind} {place} = {value}"));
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

/// A series of teams whose one round has the race and the qualifying 1.
fn series() -> Series {
    let db = Database::open_in_memory().unwrap();
    let input = SeriesInput {
        name: "Cup".into(),
        kind: SeriesKind::Teams,
        scheme: PointsScheme::f1(),
        drop_results: 0,
        tie_break: TieBreak::Places,
    };
    let id = SeriesId(db.create_series(&input).unwrap().id);
    db.add_round(id, &RoundInput::default()).unwrap();
    let mut series = db.series(id).unwrap().unwrap();
    series.rounds[0].race = Some(1);
    series.rounds[0].qualifying = Some(1);
    series
}
