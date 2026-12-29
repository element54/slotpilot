//! Tests of reading the lap log by filters and of deleting from it.

use super::tests::{Dice, check, database, notes, number, run};
use super::*;
use crate::result_corrections::ResultCorrectionKind;
use crate::results::PenaltyTarget;
use crate::results::utc_timestamp;

const DAY: i64 = 86_400_000;
/// 2026-12-20, noon in UTC.
const BEGUN: i64 = 1_797_768_000_000;

/// `result` begun at `ms`, on `track`.
fn begun(mut result: RaceResult, ms: i64, track: &str) -> RaceResult {
    let at = |ms: i64| {
        let seconds = u64::try_from(ms / 1_000).unwrap();
        utc_timestamp(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
    };
    result.started_at = at(ms);
    result.ended_at = at(ms + 60_000);
    result.track.id = track.into();
    result.track.name = format!("Track {track}");
    result
}

fn free(track: &str, ended_ms: i64, lane: usize) -> FreeLaps {
    FreeLaps {
        track: (track.into(), format!("Track {track}")),
        lane_lengths_mm: vec![Some(12_000), None],
        laps: vec![FreeLap {
            lane,
            ended_ms,
            time_ms: 5_000,
            device: Some("main".into()),
        }],
        passes: vec![UncountedPass {
            entry: None,
            lane: Some(lane),
            at_ms: Some(ended_ms + 200),
            clock_ms: None,
            reason: PassReason::TooSoon,
            device: None,
            gap_ms: Some(200),
        }],
    }
}

/// Runs of three kinds, one a day, two of them thrown away or with a lap
/// taken off, and free driving on each day.
fn filled() -> Database {
    let db = database();
    let kinds = [
        ResultKind::Race,
        ResultKind::Practice,
        ResultKind::Qualifying,
    ];
    for (day, kind) in (0..6).zip(kinds.into_iter().cycle()) {
        let track = ["home", "club"][day as usize % 2];
        let laps = [vec![4_000, 4_100, 4_200], vec![5_000, 5_100]];
        let result = begun(run(kind, &laps, false), BEGUN + day * DAY, track);
        let id = format!("run-{day}");
        let saved = db.save_run_result(&id, &result, Some(&notes(&result)));
        saved.unwrap().laps.unwrap();
        db.log_free_laps(&free(track, BEGUN + day * DAY + 3_600_000, 1))
            .unwrap();
        db.log_free_laps(&free(track, BEGUN + day * DAY + 3_605_000, 2))
            .unwrap();
        if day == 3 {
            let discarded = db.forget_run(&id, DriveState::Discarded, None);
            discarded.unwrap().laps.unwrap();
        }
    }
    let target = PenaltyTarget {
        run: None,
        lane: Some(1),
        driver: Some(10),
    };
    let mut saved = db.results().unwrap().remove(0);
    saved
        .result
        .correct(target, ResultCorrectionKind::AdjustLaps { laps: -1 })
        .unwrap();
    db.update_result(saved.id, &saved.result).unwrap();
    db
}

/// All laps of `filter`, read in pages of `limit`.
fn all(db: &Database, filter: &LapFilter, limit: usize) -> Vec<LoggedLap> {
    let (mut laps, mut before) = (Vec::new(), None);
    loop {
        let read = db.read_laps(filter, before, limit).unwrap();
        assert!(read.laps.len() <= limit);
        laps.extend(read.laps);
        let Some(older) = read.older else {
            return laps;
        };
        // As it goes through an address and back.
        before = Some(older.to_string().parse().unwrap());
        assert_eq!(before, Some(older));
    }
}

fn totals(db: &Database, filter: &LapFilter) -> LapTotals {
    let (mut lanes, mut before) = (BTreeMap::new(), None);
    loop {
        before = db.add_lap_totals(filter, before, &mut lanes).unwrap();
        if before.is_none() {
            break;
        }
    }
    let mut sum = LapTotals::default();
    lanes.into_values().for_each(|lane| sum += lane);
    sum
}

#[test]
fn every_filter_gives_its_laps_and_their_totals_whatever_the_page() {
    let db = filled();
    let everything = all(&db, &LapFilter::default(), 1_000);
    assert_eq!(everything.len(), 6 * 5 + 6 * 2);
    let newest_first = everything
        .windows(2)
        .all(|two| (&two[0].ended_at, two[0].id) > (&two[1].ended_at, two[1].id));
    assert!(newest_first);
    let states: std::collections::BTreeSet<_> =
        everything.iter().map(|lap| lap.state.name()).collect();
    assert_eq!(
        states.into_iter().collect::<Vec<_>>(),
        ["counted", "deducted", "discarded", "free"]
    );
    let mut dice = Dice(0x5107_0003);
    for _ in 0..400 {
        let mut filter = LapFilter::default();
        let mut wanted = everything.clone();
        let mut pick = |choices: &[&str]| match dice.below(3) {
            0 => Some(choices[dice.below(choices.len())].to_owned()),
            _ => None,
        };
        if let Some(track) = pick(&["home", "club", "none"]) {
            wanted.retain(|lap| lap.track.as_ref().unwrap().id == track);
            filter.track = Some(track);
        }
        if let Some(kind) = pick(&["race", "practice", "qualifying", "free"]) {
            wanted.retain(|lap| lap.kind.name() == kind);
            filter.kind = Some(serde_json::from_value(kind.into()).unwrap());
        }
        if let Some(state) = pick(&["counted", "deducted", "discarded", "free", "deleted"]) {
            wanted.retain(|lap| lap.state.name() == state);
            filter.state = Some(serde_json::from_value(state.into()).unwrap());
        }
        if let Some(origin) = pick(&["measured", "taken_over"]) {
            wanted.retain(|lap| lap.origin.name() == origin);
            filter.origin = Some(serde_json::from_value(origin.into()).unwrap());
        }
        if let Some(lane) = pick(&["1", "2"]) {
            let lane = lane.parse().ok();
            wanted.retain(|lap| lap.lane == lane);
            filter.lane = lane;
        }
        if let Some(driver) = pick(&["10", "20", "99", ""]) {
            let id = driver.parse().ok();
            wanted.retain(|lap| lap.driver.as_ref().map(|driver| driver.id) == id);
            filter.driver = Some(id.map_or(LapDriver::Unknown, LapDriver::Id));
        }
        let ended = |lap: &LoggedLap| utc_millis(&lap.ended_at).unwrap();
        if dice.below(3) == 0 {
            let from = BEGUN + dice.below(6 * 24) as i64 * 3_600_000;
            wanted.retain(|lap| ended(lap) >= from);
            filter.from = Some(from);
        }
        if dice.below(3) == 0 {
            let to = BEGUN + dice.below(6 * 24) as i64 * 3_600_000;
            wanted.retain(|lap| ended(lap) < to);
            filter.to = Some(to);
        }
        let limit = 1 + dice.below(9);
        assert_eq!(all(&db, &filter, limit), wanted, "{filter:?} by {limit}");
        let expected = LapTotals {
            laps: wanted.iter().map(|lap| lap.laps).sum(),
            counted: wanted
                .iter()
                .filter(|lap| lap.state == LapState::Counted)
                .count() as i64,
            time_ms: wanted.iter().filter_map(|lap| lap.time_ms).sum(),
            distance_mm: wanted.iter().filter_map(|lap| lap.length_mm).sum(),
            without_length: wanted.iter().filter(|lap| lap.length_mm.is_none()).count() as i64,
        };
        assert_eq!(totals(&db, &filter), expected, "{filter:?}");
    }
}

#[test]
fn a_lap_is_read_with_its_names_and_written_as_csv() {
    let db = filled();
    db.set_run_name("run-0", Some("Season opener")).unwrap();
    let laps = all(&db, &LapFilter::default(), 100);
    let lap = laps.iter().find(|lap| lap.kind == LapKind::Race).unwrap();
    assert_eq!(lap.driver.as_ref().unwrap().name, "Driver 10");
    let first = laps.last().unwrap();
    assert_eq!(first.ended_at, "2026-12-20T12:00:04.500Z");
    assert_eq!(first.run_name.as_deref(), Some("Season opener"));
    let row = first.csv_row();
    let columns: Vec<_> = row.trim_end().split(',').collect();
    assert_eq!(columns.len(), LAPS_CSV_COLUMNS.len());
    let value = |name: &str| {
        let at = LAPS_CSV_COLUMNS.iter().position(|column| *column == name);
        columns[at.unwrap()]
    };
    assert_eq!(value("time_s"), "4.000");
    assert_eq!(value("length_m"), "12.350");
    assert_eq!(value("driver"), "Driver 10");
    assert_eq!(value("track"), "Track home");
    assert_eq!(value("lane"), "1");
    let free = laps.iter().find(|lap| lap.kind == LapKind::Free).unwrap();
    assert_eq!(
        (free.driver.as_ref(), free.result, free.number),
        (None, None, None)
    );
    let tracks = db.lap_tracks().unwrap();
    let names: Vec<_> = tracks.iter().map(|track| track.name.as_str()).collect();
    assert_eq!(names, ["Track club", "Track home"]);
}

#[test]
fn passes_that_did_not_count_are_summed_by_lane_and_reason() {
    let db = filled();
    let home = LapFilter {
        track: Some("home".into()),
        ..LapFilter::default()
    };
    let passes = db.uncounted_passes(&home).unwrap();
    let of = |lane| PassesCounted {
        lane: ("home".into(), lane),
        reason: "too_soon".into(),
        passes: 3,
    };
    assert_eq!(passes, [of(1), of(2)]);
    let early = db.early_passes(&home).unwrap();
    assert!(
        early
            .iter()
            .all(|early| early.free && early.gap_ms == 200 && early.passes == 3)
    );
    let runs = LapFilter {
        kind: Some(LapKind::Race),
        ..home
    };
    assert!(db.uncounted_passes(&runs).unwrap().is_empty());
}

fn delete(db: &Database, from: i64, to: i64) -> LapsDeleted {
    let mut deleted = LapsDeleted::default();
    while let Some(step) = db.delete_laps(from, to, 3).unwrap() {
        deleted += step;
    }
    deleted
}

/// The totals of the laps there and of those deleted together.
fn with_deleted(db: &Database, filter: &LapFilter) -> LapTotals {
    let mut sum = totals(db, filter);
    sum += db.deleted_lap_totals(filter).unwrap().unwrap();
    sum
}

#[test]
fn a_period_deleted_leaves_the_totals_of_the_track() {
    let db = filled();
    let filters = [
        LapFilter::default(),
        LapFilter {
            track: Some("club".into()),
            lane: Some(2),
            ..LapFilter::default()
        },
        LapFilter {
            kind: Some(LapKind::Free),
            ..LapFilter::default()
        },
    ];
    let before = filters.each_ref().map(|filter| totals(&db, filter));
    // The third day to the fifth: from in the middle of the second.
    let (from, to) = (BEGUN + DAY + DAY / 2, BEGUN + 4 * DAY + DAY / 2);
    let stamp = db.laps_stamp();
    let expected = LapsDeleted {
        laps: 3 * 7,
        passes: 3 * 2,
        runs: 3,
    };
    assert_eq!(db.laps_to_delete(from, to).unwrap(), expected);
    assert_eq!(delete(&db, from, to), expected);
    assert_ne!(db.laps_stamp(), stamp);
    assert_eq!(db.laps_to_delete(from, to).unwrap(), LapsDeleted::default());
    assert_eq!(delete(&db, from, to), LapsDeleted::default());
    let gone = LapFilter {
        from: Some(from),
        to: Some(to),
        ..LapFilter::default()
    };
    assert_eq!(totals(&db, &gone), LapTotals::default());
    let after = filters.each_ref().map(|filter| with_deleted(&db, filter));
    assert_eq!(after, before);
    assert_eq!(db.results().unwrap().len(), 5, "results stay");
    // Whose they were is gone.
    let someone = LapFilter {
        driver: Some(LapDriver::Id(10)),
        ..LapFilter::default()
    };
    assert_eq!(db.deleted_lap_totals(&someone).unwrap(), None);
}

#[test]
fn a_run_goes_as_a_whole_with_the_day_it_began() {
    let db = database();
    let result = begun(
        run(ResultKind::Race, &[vec![4_000, 4_000]], false),
        BEGUN,
        "home",
    );
    db.save_run_result("run", &result, Some(&notes(&result)))
        .unwrap();
    // Its laps ended in the period, but it began before.
    assert_eq!(delete(&db, BEGUN + 1_000, BEGUN + DAY).laps, 0);
    // It began in the period, its laps ended after.
    assert_eq!(delete(&db, BEGUN, BEGUN + 1_000).laps, 2);
}

#[test]
fn laps_deleted_never_come_back() {
    let db = database();
    let laps = [vec![4_000, 4_100, 4_200], vec![5_000]];
    let race = begun(run(ResultKind::Race, &laps, false), BEGUN, "home");
    let noted = notes(&race);
    let saved = db.save_run_result("run", &race, Some(&noted)).unwrap();
    delete(&db, BEGUN, BEGUN + DAY);
    let kept = db.deleted_lap_totals(&LapFilter::default()).unwrap();
    let unchanged = |what: &str| {
        assert_eq!(number(&db, "SELECT count(*) FROM laps"), 0, "{what}");
        assert_eq!(number(&db, "SELECT count(*) FROM lap_passes"), 0, "{what}");
        let now = db.deleted_lap_totals(&LapFilter::default()).unwrap();
        assert_eq!(now, kept, "{what}");
    };
    // The saved result is corrected.
    let mut corrected = race.clone();
    let target = PenaltyTarget {
        run: None,
        lane: Some(1),
        driver: Some(10),
    };
    corrected
        .correct(target, ResultCorrectionKind::AdjustLaps { laps: 2 })
        .unwrap();
    db.update_result(saved.id, &corrected).unwrap();
    unchanged("corrected");
    // The run, still on the race page, is saved again.
    db.save_run_result("run", &race, Some(&noted)).unwrap();
    unchanged("saved again");
    // Its log failed meanwhile, so its laps are due.
    db.set_logged(saved.id, Logged::Due).unwrap();
    db.take_over_results(100, |_| false).unwrap();
    assert!(!db.results_to_take_over().unwrap());
    unchanged("taken over");
    db.set_logged(saved.id, Logged::Due).unwrap();
    let forgotten = db.forget_run("run", DriveState::Discarded, None).unwrap();
    forgotten.laps.unwrap();
    unchanged("thrown away");
    // Another run has its laps as ever.
    let other = begun(race.clone(), BEGUN + DAY, "home");
    db.save_run_result("other", &other, Some(&noted)).unwrap();
    check(&db);
}

#[test]
fn a_run_under_way_keeps_its_laps() {
    let db = database();
    let result = begun(
        run(ResultKind::Race, &[vec![4_000, 4_000]], false),
        BEGUN,
        "home",
    );
    let batch = LapBatch {
        run: "run".into(),
        head: DriveHead::of(&result),
        first: true,
        notes: notes(&result),
    };
    db.log_laps(&batch).unwrap();
    let laps = number(&db, "SELECT count(*) FROM laps");
    assert!(laps > 0);
    assert_eq!(
        delete(&db, BEGUN - DAY, BEGUN + DAY),
        LapsDeleted::default()
    );
    assert_eq!(number(&db, "SELECT count(*) FROM laps"), laps);
}
