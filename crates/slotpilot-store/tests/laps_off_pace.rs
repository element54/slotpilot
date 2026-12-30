//! Laps off pace (one begun in the heat before, one completed rolling out
//! after the time) count as laps, but nothing worked out from lap times may
//! take one: a heat with two very short ones goes through all of it here.

use slotpilot_store::lap_log::{LAPS_CSV_COLUMNS, LapFilter, UsualLaps};
use slotpilot_store::{
    Database, PenaltyTarget, RaceResult, ResultCorrectionKind, ResultId, SavedResult, ghost_laps,
    run_facts, track_record, track_records,
};

/// The second heat of driver 7: the lap begun in the heat before completed
/// after 1.2 s, seven laps around 4 s, and one completed rolling out, for
/// which this test pretends 0.9 s.
const LAPS: [f64; 9] = [1.2, 4.6, 4.0, 4.2, 4.0, 4.2, 4.0, 4.2, 0.9];

fn heat() -> RaceResult {
    let mut end = 0.0;
    let timed: Vec<_> = LAPS
        .iter()
        .enumerate()
        .map(|(index, time)| {
            end += time;
            let mut lap =
                serde_json::json!({"time_s": time, "end_s": (end * 1e3_f64).round() / 1e3});
            if index == 0 || index == 8 {
                lap["off_pace"] = true.into();
            }
            lap
        })
        .collect();
    let start = serde_json::json!({
        "kind": "start", "at_s": 0.0, "lap": 1, "lane": null, "time_s": null,
        "duration_s": null, "position": null
    });
    let entry = |position: usize, driver: i64| {
        serde_json::json!({
            "position": position, "lane": position, "laps": 9, "time_s": end,
            "driver": {"id": driver, "name": format!("Driver {driver}"), "short_name": "DRI"},
            "car": null, "best_lap_s": 4.0, "penalty_s": 0.0, "finished": false, "heats": null,
            "lap_times_s": LAPS, "timed_laps": timed, "laps_off_pace": [1, 9]
        })
    };
    serde_json::from_value(serde_json::json!({
        "format": "slotpilot.result", "version": 1, "kind": "heat",
        "heat": {"number": 2, "round": "heats"},
        "started_at": "2026-12-06T14:00:00Z", "ended_at": "2026-12-06T14:05:00Z",
        "track": {"id": "home", "name": "Home"},
        "race_profile": {"id": "time", "name": "Time"},
        "length": {"kind": "time", "duration_s": 30.0},
        "entries": [entry(1, 7), entry(2, 8)],
        "events": [start], "metre_lap_end": true
    }))
    .unwrap()
}

fn saved(result: RaceResult) -> SavedResult {
    SavedResult {
        id: ResultId(1),
        run: "run".to_owned(),
        result,
        certificate: None,
        imported: false,
        past: None,
        name: None,
    }
}

const FIRST: PenaltyTarget = PenaltyTarget {
    run: None,
    lane: Some(1),
    driver: Some(7),
};

#[test]
fn no_record_ghost_or_figure_takes_a_lap_off_pace() {
    let results = [saved(heat())];
    assert_eq!(track_record(&results, "home"), Some(4.0));
    let records = &track_records(&results)[0];
    assert_eq!(
        (records.fastest.time_s, records.fastest.lap),
        (4.0, Some(3))
    );
    assert!(records.drivers.iter().all(|lap| lap.time_s == 4.0));
    let ghosts = &ghost_laps(&results)["home"];
    assert_eq!(ghosts.record.as_ref().map(|lap| lap.time_ms), Some(4_000));

    let facts = &run_facts(
        &results,
        50,
        &UsualLaps::default(),
        &slotpilot_store::OwnTracks::default(),
    )[0];
    let entry = &facts.entries[0];
    assert_eq!(entry.drove[0].laps, 9, "they count as laps");
    assert_eq!(entry.drove[0].best_s, Some(4.0));
    // 4.6, 4.0, 4.2 …: without the two off pace.
    let rating = &results[0].result.consistency(50, &[])[0];
    assert_eq!((rating.counted, rating.left_out), (7, 2));
    assert_eq!(entry.spread_s, rating.spread_s);
}

#[test]
fn a_heat_that_was_nobodys_last_is_known_to_have_no_finish() {
    let heat = heat();
    assert!(heat.entries.iter().all(|entry| entry.metre_lap.is_none()));
    assert!(heat.ended_by_metre_lap());
    let facts = &run_facts(
        &[saved(heat)],
        50,
        &UsualLaps::default(),
        &slotpilot_store::OwnTracks::default(),
    )[0];
    assert!(!facts.by_distance);
    // Its cars began anywhere on the track, so who led says nothing.
    assert_eq!(facts.moments.as_ref().unwrap().lead, None);
    // Saved before that was kept: the metre laps tell it.
    let mut old = self::heat();
    old.metre_lap_end = false;
    assert!(!old.ended_by_metre_lap());
    old.entries[0].metre_lap = Some(0);
    assert!(old.ended_by_metre_lap());
}

#[test]
fn a_correction_after_the_run_keeps_the_laps_off_pace_apart() {
    let mut result = heat();
    let entry = |result: &RaceResult| {
        let entry = result.entries.iter().find(|entry| entry.lane == Some(1));
        entry.unwrap().clone()
    };
    result
        .correct(FIRST, ResultCorrectionKind::SplitLap { lap: 2 })
        .unwrap();
    let split = entry(&result);
    assert_eq!(split.laps_off_pace, [1, 10]);
    assert_eq!((split.laps, split.best_lap_s), (10, Some(2.3)));
    result.revoke_correction(0).unwrap();
    assert_eq!(entry(&result).laps_off_pace, [1, 9]);
    assert_eq!(entry(&result).best_lap_s, Some(4.0));
    // The lap a removed one goes into is no measure either.
    result
        .correct(FIRST, ResultCorrectionKind::RemoveLap { lap: 1 })
        .unwrap();
    let removed = entry(&result);
    assert_eq!(removed.laps_off_pace, [1, 8]);
    assert_eq!((removed.laps, removed.best_lap_s), (8, Some(4.0)));
}

#[test]
fn the_exports_name_the_laps_off_pace() {
    let result = heat();
    let csv = result.to_csv(&[]);
    let mut lines = csv.lines();
    let column = |line: &str, name: &str| {
        let at = csv
            .lines()
            .next()
            .unwrap()
            .split(',')
            .position(|c| c == name);
        line.split(',').nth(at.unwrap()).unwrap().to_owned()
    };
    lines.next();
    let first = lines.next().unwrap();
    assert_eq!(column(first, "laps_off_pace"), "1 9");
    assert_eq!(column(first, "lap_1"), "1.200");
    // Without any, nothing changes in either file.
    let mut plain = result;
    for entry in &mut plain.entries {
        entry.laps_off_pace.clear();
        for lap in &mut entry.timed_laps {
            lap.off_pace = false;
        }
    }
    plain.metre_lap_end = false;
    assert!(!plain.to_csv(&[]).contains("off_pace"));
    assert!(!plain.to_json().contains("off_pace") && !plain.to_json().contains("metre_lap_end"));
}

#[test]
fn the_lap_log_marks_them_and_takes_none_for_a_usual_lap() {
    let db = Database::open_in_memory().unwrap();
    for run in 0..7 {
        db.save_result(&format!("run-{run}"), &heat()).unwrap();
    }
    db.take_over_results(1_000, |_| false).unwrap();
    let page = db.read_laps(&LapFilter::default(), None, 200).unwrap();
    let off_pace: Vec<_> = page.laps.iter().filter(|lap| lap.off_pace).collect();
    assert_eq!((page.laps.len(), off_pace.len()), (126, 28));
    assert!(off_pace.iter().all(|lap| lap.time_ms <= Some(1_200)));
    let at = LAPS_CSV_COLUMNS.iter().position(|c| *c == "off_pace");
    let row = off_pace[0].csv_row();
    assert_eq!(row.trim_end().split(',').nth(at.unwrap()), Some("true"));

    let mut sums = slotpilot_store::lap_log::SumUp::default();
    while sums.add(db.lap_rows(sums.last(), 1_000).unwrap()) {}
    let usual = sums.usual(&db.lap_drives().unwrap());
    // A usual time takes 100 laps: these are 126, but 98 at pace.
    assert_eq!(usual, UsualLaps::default());
}
