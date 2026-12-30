use super::*;
use crate::cars::CarInput;
use crate::photos::Photos;
use crate::result_corrections::ResultCorrectionKind;
use crate::results::tests::sample;
use crate::results::utc_timestamp;
use crate::results::{
    PassStatus, PenaltyTarget, ResultDriver, ResultDriverChange, ResultEntry, ResultEvent,
    ResultEventKind, ResultHeat, ResultLapLevel, ResultLevel, ResultLevels, ResultPenaltyKind,
    ResultPitStop, ResultTeam, ResultTimedLap,
};

/// Numbers that look random and are the same at every run.
pub(super) struct Dice(pub(super) u64);

impl Dice {
    pub(super) fn below(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }
}

const STARTED: &str = "2026-12-06T14:00:00Z";

fn seconds(ms: u64) -> f64 {
    ms as f64 / 1_000.0
}

fn driver(id: i64) -> ResultDriver {
    ResultDriver {
        id,
        name: format!("Driver {id}"),
        short_name: format!("D{id:02}"),
        birth_year: None,
    }
}

fn event(kind: ResultEventKind, at_ms: u64) -> ResultEvent {
    ResultEvent {
        kind,
        at_s: seconds(at_ms),
        lap: 0,
        lane: None,
        by: None,
        duration_s: None,
        ..sample().events[0].clone()
    }
}

/// A run of `kind` with an entry per element of `laps`, its lap times in
/// ms: with its passes among the race events, the first 500 ms after the
/// start, and teams changing drivers if `teams`.
pub(super) fn run(kind: ResultKind, laps: &[Vec<u64>], teams: bool) -> RaceResult {
    let mut result = sample();
    result.kind = kind;
    result.heat = (kind == ResultKind::Heat).then_some(ResultHeat {
        number: 1,
        round: ResultRound::Heats,
    });
    result.events = vec![event(ResultEventKind::Start, 0)];
    let blank = result.entries[1].clone();
    result.entries = laps
        .iter()
        .enumerate()
        .map(|(index, times)| {
            let (lane, id) = (index + 1, 10 * (index as i64 + 1));
            let mut clock = 500;
            let mut timed = Vec::new();
            let mut pass = |clock: u64, status, time: Option<u64>| {
                result.events.push(ResultEvent {
                    lane: Some(lane),
                    pass: Some(status),
                    time_s: time.map(seconds),
                    ..event(ResultEventKind::Pass, clock)
                });
            };
            pass(clock, PassStatus::Started, None);
            for &time in times {
                clock += time;
                pass(clock, PassStatus::Lap, Some(time));
                let from = if kind == ResultKind::Qualifying {
                    500
                } else {
                    0
                };
                timed.push(ResultTimedLap {
                    time_s: seconds(time),
                    end_s: seconds(clock - from),
                    off_pace: false,
                });
            }
            let team = teams && times.len() > 1 && kind != ResultKind::Qualifying;
            let half = times.len() / 2;
            ResultEntry {
                position: index + 1,
                lane: Some(lane),
                driver: Some(driver(id)),
                laps: times.len(),
                penalty_s: 0.0,
                time_s: timed.last().map(|lap| lap.end_s),
                lap_times_s: times.iter().copied().map(seconds).collect(),
                best_lap_s: times.iter().copied().min().map(seconds),
                team: team.then(|| ResultTeam {
                    id: None,
                    name: "Team".to_owned(),
                    short_name: "TEA".to_owned(),
                }),
                drivers: if team {
                    vec![driver(id), driver(id + 1)]
                } else {
                    Vec::new()
                },
                driver_changes: if team {
                    vec![ResultDriverChange {
                        at_s: timed[half - 1].end_s + 0.001,
                        lap: half + 1,
                        driver: id + 1,
                    }]
                } else {
                    Vec::new()
                },
                lap_drivers: if team {
                    (0..times.len())
                        .map(|lap| if lap < half { id } else { id + 1 })
                        .collect()
                } else {
                    Vec::new()
                },
                timed_laps: if kind == ResultKind::Practice {
                    Vec::new()
                } else {
                    timed
                },
                ..blank.clone()
            }
        })
        .collect();
    result.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
    result
}

/// What the session would note of `result` as it was driven.
pub(super) fn notes(result: &RaceResult) -> LapNotes {
    let mut notes = LapNotes::of_result(result);
    notes.lane_lengths_mm = vec![Some(12_350), None, Some(13_000), Some(13_500)];
    for (index, stint) in notes.stints.iter_mut().enumerate() {
        for lap in &mut stint.laps {
            lap.place = Some(index + 1);
            lap.device = Some("due".to_owned());
        }
    }
    notes
}

/// A database with the drivers `run` names, and one car.
pub(super) fn database() -> Database {
    let db = Database::open_in_memory().unwrap();
    let mut insert = db
        .conn()
        .prepare("INSERT INTO drivers (id, first_name, short_name) VALUES (?1, ?2, ?3)")
        .unwrap();
    for lane in 1..=4 {
        for id in [10 * lane, 10 * lane + 1] {
            insert
                .execute(params![id, format!("Driver {id}"), format!("D{id:02}")])
                .unwrap();
        }
    }
    drop(insert);
    db
}

/// A counted lap: its time in ms, how many laps the row stands for, and
/// the driver.
type Counted = (Option<u64>, usize, Option<i64>);

/// Checks the rule: the counted laps in the log are those of the results
/// saved, one by one with their times and drivers, and nothing else counts.
#[track_caller]
pub(super) fn check(db: &Database) {
    let mut expected: Vec<(i64, usize, Vec<Counted>)> = Vec::new();
    for saved in db.results().unwrap() {
        if saved.result.kind == ResultKind::Meeting || db.logged(saved.id).unwrap() != Logged::Yes {
            continue;
        }
        for entry in &saved.result.entries {
            let timed = entry.laps.min(entry.lap_times_s.len());
            let mut laps: Vec<_> = (0..timed)
                .map(|lap| {
                    let driver = entry.lap_driver(lap).map(|driver| driver.id);
                    (Some(notes::millis(entry.lap_times_s[lap])), 1, driver)
                })
                .collect();
            if entry.laps > timed {
                let last = entry.lap_times_s.len().checked_sub(1);
                let driver = match last {
                    Some(last) => entry.lap_driver(last),
                    None => entry.driver.as_ref(),
                };
                laps.push((None, entry.laps - timed, driver.map(|driver| driver.id)));
            }
            if !laps.is_empty() {
                expected.push((saved.id.0, entry.lane.unwrap(), laps));
            }
        }
    }
    expected.sort();
    let mut logged: BTreeMap<(i64, usize), Vec<Counted>> = BTreeMap::new();
    let mut statement = db
        .conn()
        .prepare(
            "SELECT result, lane, time_ms, laps, driver FROM lap_log WHERE state = 'counted'
             ORDER BY result, entry, number IS NULL, number",
        )
        .unwrap();
    let mut rows = statement.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        logged
            .entry((row.get(0).unwrap(), row.get(1).unwrap()))
            .or_default()
            .push((
                row.get(2).unwrap(),
                row.get(3).unwrap(),
                row.get(4).unwrap(),
            ));
    }
    let logged: Vec<_> = logged
        .into_iter()
        .map(|((id, lane), laps)| (id, lane, laps))
        .collect();
    assert_eq!(logged, expected);
}

pub(super) fn number(db: &Database, sql: &str) -> i64 {
    db.conn().query_row(sql, [], |row| row.get(0)).unwrap()
}

/// One random correction or penalty on `result`, or one taken back.
fn change(result: &mut RaceResult, dice: &mut Dice) {
    let entry = &result.entries[dice.below(result.entries.len())];
    let target = PenaltyTarget {
        run: None,
        lane: entry.lane,
        driver: entry.driver.as_ref().map(|driver| driver.id),
    };
    let lap = 1 + dice.below(entry.lap_times_s.len().max(1));
    // Refused where it does not fit; the result then stays as it was.
    let _ = match dice.below(9) {
        0 | 1 => result
            .correct(target, ResultCorrectionKind::SplitLap { lap })
            .map(drop)
            .ok(),
        2 | 3 => result
            .correct(target, ResultCorrectionKind::RemoveLap { lap })
            .map(drop)
            .ok(),
        4 => {
            let time_ms = 2_000 + dice.below(3_000) as u64;
            result
                .correct(target, ResultCorrectionKind::SetLapTime { lap, time_ms })
                .map(drop)
                .ok()
        }
        5 => {
            let laps = dice.below(7) as i64 - 3;
            result
                .correct(target, ResultCorrectionKind::AdjustLaps { laps })
                .map(drop)
                .ok()
        }
        6 => {
            let latest = result.corrections.iter().rposition(|c| !c.revoked);
            latest.and_then(|id| result.revoke_correction(id).ok())
        }
        7 => result
            .give_penalty(
                target,
                ResultPenaltyKind::Laps {
                    laps: 1 + dice.below(3),
                },
                None,
            )
            .map(drop)
            .ok(),
        _ => result
            .give_penalty(target, ResultPenaltyKind::Disqualified {}, None)
            .map(drop)
            .ok(),
    };
}

#[test]
fn the_counted_laps_are_those_of_the_results_whatever_is_changed() {
    let mut dice = Dice(0x5107_0001);
    let kinds = [
        ResultKind::Practice,
        ResultKind::Qualifying,
        ResultKind::Race,
        ResultKind::Heat,
    ];
    for round in 0..200 {
        let db = database();
        let kind = kinds[round % kinds.len()];
        let laps: Vec<Vec<u64>> = (0..1 + dice.below(4))
            .map(|_| {
                (0..dice.below(8))
                    .map(|_| 3_000 + dice.below(2_000) as u64)
                    .collect()
            })
            .collect();
        let mut result = run(kind, &laps, dice.below(2) == 0);
        result.mini = kind == ResultKind::Race && dice.below(2) == 0;
        let notes = notes(&result);
        // Corrected and punished during the run already.
        for _ in 0..dice.below(4) {
            change(&mut result, &mut dice);
        }
        let taken_over = dice.below(3) == 0;
        let id = if taken_over {
            let id = db.save_result("run", &result).unwrap();
            db.take_over_results(1_000, |_| false).unwrap();
            id
        } else {
            let saved = db.save_run_result("run", &result, Some(&notes)).unwrap();
            saved.laps.unwrap();
            saved.id
        };
        check(&db);
        for _ in 0..6 {
            change(&mut result, &mut dice);
            if !taken_over && dice.below(3) == 0 {
                // Changed while the run is still here: saved again.
                let saved = db.save_run_result("run", &result, Some(&notes)).unwrap();
                saved.laps.unwrap();
                assert_eq!(saved.id, id);
            } else {
                assert!(db.update_result(id, &result).unwrap());
            }
            check(&db);
        }
        // Every pass that ended a lap is still known, counted or struck.
        let driven: usize = laps.iter().map(Vec::len).sum();
        let passes = number(&db, "SELECT count(driven) FROM laps")
            + number(&db, "SELECT count(driven) FROM lap_passes");
        assert_eq!(passes, driven as i64);
        let before = number(&db, "SELECT coalesce(sum(laps), 0) FROM laps");
        assert!(db.delete_result(id).unwrap());
        check(&db);
        assert_eq!(
            number(
                &db,
                "SELECT coalesce(sum(laps), 0) FROM lap_log WHERE state = 'deleted'"
            ),
            before
        );
    }
}

#[test]
fn a_lap_keeps_all_that_is_known_of_it_through_corrections() {
    let db = database();
    let mut result = run(ResultKind::Race, &[vec![4_000, 4_100, 4_200]], false);
    let entry = &mut result.entries[0];
    entry.pit_stops = vec![ResultPitStop {
        lap: 1,
        at_s: 5.0,
        stood_s: 1.0,
    }];
    entry.levels = Some(ResultLevels {
        start: ResultLevel {
            fuel: Some(100.0),
            tires: None,
        },
        laps: [(4.5, 90.0), (8.6, 80.5), (12.8, 70.0)]
            .map(|(at_s, fuel)| ResultLapLevel {
                at_s,
                fuel: Some(fuel),
                tires: None,
                pace: Some(1.5),
            })
            .to_vec(),
        refuels: Vec::new(),
    });
    let notes = notes(&result);
    let saved = db.save_run_result("run", &result, Some(&notes)).unwrap();
    saved.laps.unwrap();
    let row = |lap: usize| {
        db.conn()
            .query_row(
                "SELECT ended_at, clock_ms, place, length_mm, device, fuel, pace, pit_stop, last
                 FROM lap_log WHERE driven = ?1",
                [lap],
                |row| {
                    Ok((
                        (row.get::<_, i64>(0)?, row.get::<_, i64>(1)?),
                        row.get::<_, Option<i64>>(2)?,
                        row.get::<_, Option<i64>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<f64>>(5)?,
                        row.get::<_, Option<f64>>(6)?,
                        (row.get::<_, bool>(7)?, row.get::<_, bool>(8)?),
                    ))
                },
            )
            .unwrap()
    };
    let started = utc_millis(STARTED).unwrap();
    let due = Some("due".to_owned());
    let second = (
        (started + 8_600, 8_600),
        Some(1),
        Some(12_350),
        due,
        Some(80.5),
        Some(1.5),
        (true, false),
    );
    assert_eq!(row(2), second);
    assert!(row(3).6.1);
    // Struck and taken back again, the lap is as it was.
    let target = PenaltyTarget {
        run: None,
        lane: Some(1),
        driver: Some(10),
    };
    let id = result
        .correct(target, ResultCorrectionKind::RemoveLap { lap: 2 })
        .unwrap();
    db.update_result(saved.id, &result).unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM laps"), 2);
    let struck = "SELECT count(*) FROM lap_passes WHERE reason = 'removed' AND driven = 2";
    assert_eq!(number(&db, struck), 1);
    result.revoke_correction(id).unwrap();
    db.update_result(saved.id, &result).unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM lap_passes"), 0);
    assert_eq!(row(2), second);
    // A lap split: its first half ended where the second began.
    result
        .correct(target, ResultCorrectionKind::SplitLap { lap: 2 })
        .unwrap();
    db.update_result(saved.id, &result).unwrap();
    let half = "SELECT ended_at FROM laps WHERE driven IS NULL";
    assert_eq!(number(&db, half), started + 6_550);
}

/// A batch of `laps` laps of lane 1 since the lap `from`, of heat `heat`.
fn batch(result: &RaceResult, laps: std::ops::Range<usize>) -> LapBatch {
    let mut new = notes(result);
    new.stints.truncate(1);
    new.stints[0].laps = new.stints[0].laps[laps.clone()].to_vec();
    LapBatch {
        run: "run".to_owned(),
        head: DriveHead::of(result),
        first: laps.start == 0,
        notes: new,
    }
}

#[test]
fn laps_of_a_run_under_way_are_replaced_by_those_of_its_result() {
    let db = database();
    let result = run(ResultKind::Race, &[vec![4_000; 5]], false);
    db.log_laps(&batch(&result, 0..2)).unwrap();
    db.log_laps(&batch(&result, 2..4)).unwrap();
    let states = |db: &Database| db.lap_counts().unwrap();
    assert_eq!(states(&db), BTreeMap::from([("under_way".to_owned(), 4)]));
    // Rebuilt from the journal after a crash, the run begins its laps anew.
    db.log_laps(&batch(&result, 0..5)).unwrap();
    assert_eq!(states(&db), BTreeMap::from([("under_way".to_owned(), 5)]));
    db.save_run_result("run", &result, Some(&notes(&result)))
        .unwrap()
        .laps
        .unwrap();
    assert_eq!(states(&db), BTreeMap::from([("counted".to_owned(), 5)]));
    assert_eq!(number(&db, "SELECT count(*) FROM lap_drives"), 1);
    check(&db);
}

#[test]
fn laps_of_runs_thrown_away_stay_with_what_became_of_them() {
    for state in [DriveState::Discarded, DriveState::Restarted] {
        let db = database();
        let mut first = run(ResultKind::Heat, &[vec![4_000; 3]], false);
        let mut second = first.clone();
        second.heat.as_mut().unwrap().number = 2;
        // The first heat driven, thrown away, driven again and saved.
        db.log_laps(&batch(&first, 0..2)).unwrap();
        db.discard_heat_laps("run", &first, &notes(&first)).unwrap();
        // Asked for again after a crash.
        db.discard_heat_laps("run", &first, &notes(&first)).unwrap();
        first.entries[0].lap_times_s[0] = 3.9;
        first.entries[0].timed_laps[0].time_s = 3.9;
        let saved = db.save_run_result("run", &first, Some(&notes(&first)));
        saved.unwrap().laps.unwrap();
        assert_eq!(number(&db, "SELECT count(*) FROM lap_drives"), 2);
        assert_eq!(db.lap_counts().unwrap()["discarded"], 3);
        check(&db);
        // Then the run in its second heat.
        db.log_laps(&batch(&second, 0..1)).unwrap();
        db.forget_run("run", state, Some((&second, &notes(&second))))
            .unwrap()
            .laps
            .unwrap();
        let counts = db.lap_counts().unwrap();
        assert_eq!(counts.values().sum::<u64>(), 9);
        let expected = if state == DriveState::Discarded { 9 } else { 6 };
        assert_eq!(counts[state.name()], expected);
        assert!(db.results().unwrap().is_empty());
        check(&db);
    }
}

#[test]
fn nothing_is_logged_of_a_run_on_the_simulator() {
    let db = database();
    let mut result = run(ResultKind::Race, &[vec![4_000; 3]], false);
    let saved = db.save_run_result("run", &result, None).unwrap();
    saved.laps.unwrap();
    change(&mut result, &mut Dice(7));
    db.update_result(saved.id, &result).unwrap();
    assert!(!db.results_to_take_over().unwrap());
    db.delete_result(saved.id).unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM lap_drives"), 0);
}

#[test]
fn the_overall_result_of_heats_has_no_laps_of_its_own() {
    let db = database();
    let mut overall = run(ResultKind::Meeting, &[Vec::new()], false);
    overall.entries[0].lane = None;
    overall.entries[0].laps = 12;
    db.save_result("run", &overall).unwrap();
    let done = db.take_over_results(1_000, |_| false).unwrap();
    assert_eq!((done.results, done.laps, done.more), (1, 0, false));
    assert_eq!(number(&db, "SELECT count(*) FROM lap_drives"), 0);
}

#[test]
fn a_result_is_saved_also_if_its_laps_cannot_be() {
    let db = database();
    let mut result = run(ResultKind::Race, &[vec![4_000; 3]], false);
    db.log_laps(&batch(&result, 0..2)).unwrap();
    db.conn()
        .execute_batch("ALTER TABLE lap_passes RENAME TO away")
        .unwrap();
    let saved = db
        .save_run_result("run", &result, Some(&notes(&result)))
        .unwrap();
    assert!(saved.laps.is_err());
    assert_eq!(db.results().unwrap().len(), 1);
    // What was written while it ran is still there.
    assert_eq!(db.lap_counts().unwrap()["under_way"], 2);
    assert!(db.take_over_results(1_000, |_| false).is_err());
    // Nothing finds it unfinished at the next start.
    assert_eq!(db.discard_unfinished_laps(None).unwrap(), 0);
    db.conn()
        .execute_batch("ALTER TABLE away RENAME TO lap_passes")
        .unwrap();
    change(&mut result, &mut Dice(3));
    db.update_result(saved.id, &result).unwrap();
    db.take_over_results(1_000, |_| true).unwrap();
    check(&db);
    // Measured here, not taken over, with what the batches knew.
    let measured = "SELECT count(*) FROM lap_log WHERE origin = 'measured' AND place = 1";
    assert!(number(&db, measured) > 0);
    assert_eq!(number(&db, "SELECT count(*) FROM lap_drives"), 1);
}

#[test]
fn results_are_taken_over_in_steps_once() {
    let db = database();
    let mut ids = Vec::new();
    for _ in 0..5 {
        let result = run(ResultKind::Race, &[vec![4_000; 10], vec![4_100; 9]], true);
        ids.push(db.save_result("run", &result).unwrap());
    }
    let imported = run(ResultKind::Race, &[vec![4_000; 10]], false);
    db.save_imported_result("other", &imported).unwrap();
    db.conn()
        .execute("INSERT INTO results (run, document) VALUES ('x', '{}')", [])
        .unwrap();
    let mut demo = imported.clone();
    demo.track.id = "demo".to_owned();
    db.save_result("demo", &demo).unwrap();
    let step = || {
        db.take_over_results(30, |result| result.track.id == "demo")
            .unwrap()
    };
    assert_eq!((step().laps, step().laps), (38, 38));
    check(&db);
    // Changed before it is taken over, and one deleted.
    db.delete_result(ids[4]).unwrap();
    assert_eq!(db.lap_counts().unwrap()["deleted"], 19);
    let last = step();
    assert!(!last.more);
    assert_eq!(step(), TakenOver::default());
    check(&db);
    let counts = db.lap_counts().unwrap();
    assert_eq!((counts["counted"], counts["deleted"]), (4 * 19, 19));
    assert_eq!(
        number(
            &db,
            "SELECT count(*) FROM lap_drives WHERE origin = 'taken_over'"
        ),
        5
    );
}

#[test]
fn results_with_a_lap_count_alone_have_their_laps_in_one_row() {
    let db = database();
    let mut result = run(ResultKind::Race, &[vec![], vec![]], false);
    result.events.clear();
    result.entries[0].laps = 23;
    db.save_result("run", &result).unwrap();
    db.take_over_results(1_000, |_| false).unwrap();
    let row = db.conn().query_row(
        "SELECT laps, time_ms, time_known, driver, ended_at FROM lap_log",
        [],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, bool>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        },
    );
    let started = utc_millis(STARTED).unwrap();
    assert_eq!(row.unwrap(), (23, None, false, 10, started));
}

#[test]
fn a_qualifying_one_at_a_time_keeps_the_laps_of_everyone_on_the_lane() {
    let db = database();
    let mut result = run(
        ResultKind::Qualifying,
        &[vec![4_000, 4_100], vec![4_200, 4_050, 4_300]],
        false,
    );
    // Both on lane 1 after each other, noted as the session does.
    let mut noted = notes(&result);
    for (entry, stint) in result.entries.iter_mut().zip(&mut noted.stints) {
        entry.lane = Some(1);
        stint.lane = Some(1);
    }
    result.entries.reverse();
    result.events = vec![event(ResultEventKind::Start, 0); 2];
    let saved = db.save_run_result("run", &result, Some(&noted)).unwrap();
    saved.laps.unwrap();
    let by_driver = |driver: i64| {
        let sql = format!(
            "SELECT sum(laps) FROM lap_log WHERE driver = {driver} AND place = {driver} / 10
                 AND time_known AND lane = 1"
        );
        number(&db, &sql)
    };
    assert_eq!((by_driver(10), by_driver(20)), (2, 3));
    // Taken over from the result alone, the times stay unknown.
    let id = db.save_result("old", &result).unwrap();
    db.take_over_results(1_000, |_| false).unwrap();
    let unknown = format!(
        "SELECT sum(laps) FROM lap_log WHERE result = {} AND NOT time_known",
        id.0
    );
    assert_eq!(number(&db, &unknown), 5);
}

#[test]
fn pauses_move_the_time_a_lap_ended_and_are_noted() {
    let db = database();
    let mut result = run(ResultKind::Race, &[vec![4_000, 4_000]], false);
    // A pause of 60 s at 6 s, for which the race clock stood still.
    let mut pause = event(ResultEventKind::Chaos, 6_000);
    pause.duration_s = Some(60.0);
    result.events.push(pause);
    result.events.push(event(ResultEventKind::Resume, 6_000));
    result.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
    db.save_result("run", &result).unwrap();
    db.take_over_results(1_000, |_| false).unwrap();
    let started = utc_millis(STARTED).unwrap();
    let of = |column: &str, lap: usize| {
        number(
            &db,
            &format!("SELECT {column} FROM laps WHERE driven = {lap}"),
        )
    };
    assert_eq!((of("paused_ms", 1), of("paused_ms", 2)), (0, 60_000));
    assert_eq!(
        (of("ended_at", 1), of("ended_at", 2)),
        (started + 4_500, started + 68_500)
    );
}

#[test]
fn laps_are_told_apart_by_what_they_usually_take_on_their_track() {
    let db = database();
    let time = crate::calendar::tests::berlin();
    // 99 laps say nothing yet.
    db.save_result("few", &run(ResultKind::Race, &[vec![4_000; 99]], false))
        .unwrap();
    db.take_over_results(1_000, |_| false).unwrap();
    let sums = db.lap_sums(&time).unwrap();
    assert!(sums.usual.0.is_empty());
    assert!(sums.laps.iter().all(|sum| sum.short + sum.timed == 0));

    // One just too short, one just long enough, one of a car that stood
    // and one of 4 s that went on through a pause of 60 s, which its time
    // holds.
    let odd = vec![1_999, 2_000, 12_001, 64_000];
    let mut result = run(ResultKind::Race, &[odd], false);
    let mut pause = event(ResultEventKind::Chaos, 17_500);
    pause.duration_s = Some(60.0);
    result.events.push(pause);
    result.events.push(event(ResultEventKind::Resume, 17_500));
    result.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
    db.save_result("odd", &result).unwrap();
    db.take_over_results(1_000, |_| false).unwrap();
    let sums = db.lap_sums(&time).unwrap();
    assert_eq!(sums.usual.0.values().collect::<Vec<_>>(), [&4_000]);
    let total = |of: fn(&crate::lap_log::LapSum) -> u64| sums.laps.iter().map(of).sum::<u64>();
    assert_eq!(total(|sum| sum.laps), 103);
    assert_eq!(total(|sum| sum.short), 1);
    assert_eq!(total(|sum| sum.timed), 101);
    assert_eq!(total(|sum| sum.time_ms), 99 * 4_000 + 2_000 + 4_000);
}

#[test]
fn the_laps_of_a_minute_come_in_turn() {
    let db = database();
    let result = run(ResultKind::Race, &[vec![4_000; 20], vec![4_100; 20]], false);
    db.save_result("run", &result).unwrap();
    db.take_over_results(1_000, |_| false).unwrap();
    let sums = db.lap_sums(&crate::calendar::tests::berlin()).unwrap();
    let mut minutes: BTreeMap<i64, usize> = BTreeMap::new();
    for sum in &sums.laps {
        *minutes.entry(sum.at).or_default() += sum.laps as usize;
    }
    assert!(minutes.len() > 1);
    for (at, laps) in minutes {
        let places = db.laps_in_minute(at).unwrap();
        assert_eq!(places.len(), laps);
        assert!(
            places
                .iter()
                .all(|(_, track)| track.as_deref() == Some("home"))
        );
    }
    let begun = utc_millis(STARTED).unwrap().div_euclid(60_000) * 60;
    let lanes: Vec<_> = db.laps_in_minute(begun).unwrap();
    let lanes: Vec<_> = lanes.into_iter().map(|(lane, _)| lane).collect();
    assert_eq!(lanes[..4], [Some(1), Some(2), Some(1), Some(2)]);
}

#[test]
fn passes_that_made_no_lap_are_kept_apart_with_their_reason() {
    let db = database();
    let mut result = run(ResultKind::Race, &[vec![4_000]], false);
    for (at, status) in [
        (4_600, PassStatus::TooSoon),
        (5_000, PassStatus::Paused),
        (9_000, PassStatus::Over),
    ] {
        result.events.push(ResultEvent {
            lane: Some(1),
            pass: Some(status),
            ..event(ResultEventKind::Pass, at)
        });
    }
    db.save_result("run", &result).unwrap();
    db.take_over_results(1_000, |_| false).unwrap();
    let passes: Vec<(String, i64)> = db
        .conn()
        .prepare("SELECT reason, gap_ms FROM lap_passes ORDER BY at")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        passes,
        [("too_soon".to_owned(), 100), ("paused".to_owned(), 400)]
    );
    check(&db);
}

#[test]
fn deleting_a_driver_or_a_car_leaves_the_laps() {
    let db = database();
    let car = db
        .create_car(&CarInput {
            name: "GT3".to_owned(),
            ..CarInput::default()
        })
        .unwrap();
    let mut result = run(ResultKind::Race, &[vec![4_000; 3]], false);
    result.entries[0].car = Some(crate::results::ResultCar {
        id: car.id.0,
        name: "GT3".to_owned(),
    });
    let saved = db
        .save_run_result("run", &result, Some(&notes(&result)))
        .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let known = "SELECT count(driver) + 10 * count(car) FROM laps";
    assert_eq!(number(&db, known), 33);
    db.delete_driver(crate::DriverId(10), &Photos::new(folder.path()))
        .unwrap();
    db.delete_car(car.id, &Photos::new(folder.path()).cars())
        .unwrap();
    assert_eq!(number(&db, known), 0);
    assert_eq!(db.lap_counts().unwrap()["counted"], 3);
    // Also when the result, which still names them, is changed.
    db.update_result(saved.id, &result).unwrap();
    assert_eq!(number(&db, known), 0);
    assert_eq!(db.lap_counts().unwrap()["counted"], 3);
}

#[test]
fn a_clock_set_back_is_marked_and_the_order_stays() {
    let db = database();
    let mut result = run(ResultKind::Race, &[vec![4_000; 3]], false);
    for (run, started, ended) in [
        ("a", STARTED, "2026-12-06T14:05:00Z"),
        ("b", "1970-01-01T00:10:00Z", "1970-01-01T00:12:00Z"),
        ("c", "2026-12-06T15:00:00Z", "2026-12-06T15:05:00Z"),
    ] {
        result.started_at = started.to_owned();
        result.ended_at = ended.to_owned();
        db.save_run_result(run, &result, Some(&notes(&result)))
            .unwrap()
            .laps
            .unwrap();
    }
    let drives: Vec<(String, bool)> = db
        .conn()
        .prepare("SELECT run, clock_behind FROM lap_drives ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let expected = [("a", false), ("b", true), ("c", false)];
    assert_eq!(
        drives,
        expected.map(|(run, behind)| (run.to_owned(), behind))
    );
}

#[test]
fn unfinished_laps_are_discarded_but_for_the_run_that_may_go_on() {
    let db = database();
    let result = run(ResultKind::Race, &[vec![4_000; 3]], false);
    db.log_laps(&batch(&result, 0..2)).unwrap();
    assert_eq!(db.discard_unfinished_laps(Some("run")).unwrap(), 0);
    assert_eq!(db.discard_unfinished_laps(None).unwrap(), 1);
    assert_eq!(db.lap_counts().unwrap()["discarded"], 2);
}

#[test]
fn utc_texts_are_read_as_milliseconds() {
    assert_eq!(utc_millis("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(utc_millis("2026-12-06T14:00:00Z"), Some(1_796_565_600_000));
    assert_eq!(utc_millis("2024-02-29T23:59:59Z"), Some(1_709_251_199_000));
    assert_eq!(utc_millis("yesterday"), None);
    for secs in [0, 951_782_400, 1_709_164_800, 4_102_444_799] {
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        let text = crate::utc_timestamp(time);
        assert_eq!(utc_millis(&text), Some(secs as i64 * 1_000), "{text}");
    }
}

/// How long the laps take, to look at by hand:
/// `cargo test --release -p slotpilot-store -- --ignored --nocapture measure`.
#[test]
fn free_driving_goes_on_in_one_drive_until_nobody_drives_for_long() {
    let db = database();
    let minute = 60_000;
    let free = |track: &str, ended_ms: i64| FreeLaps {
        track: (track.into(), "Home".into()),
        lane_lengths_mm: vec![Some(12_000), None],
        laps: vec![FreeLap {
            lane: 1,
            ended_ms,
            time_ms: 5_000,
            device: Some("main".into()),
        }],
        passes: vec![UncountedPass {
            entry: None,
            lane: Some(2),
            at_ms: Some(ended_ms + 10),
            clock_ms: None,
            reason: PassReason::TooSoon,
            device: None,
            gap_ms: Some(200),
        }],
    };
    let begun = 1_800_000_000_000;
    let stamp = db.laps_stamp();
    db.log_free_laps(&free("home", begun)).unwrap();
    assert_ne!(db.laps_stamp(), stamp);
    db.log_free_laps(&free("home", begun + 29 * minute))
        .unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM lap_drives"), 1);
    db.log_free_laps(&free("home", begun + 60 * minute))
        .unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM lap_drives"), 2);
    db.log_free_laps(&free("other", begun + 61 * minute))
        .unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM lap_drives"), 3);
    db.log_free_laps(&FreeLaps::default()).unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM lap_drives"), 3);
    let nobody = "SELECT count(*) FROM lap_log WHERE kind = 'free' AND state = 'free'
        AND driver IS NULL AND team IS NULL AND car IS NULL AND run IS NULL
        AND result IS NULL AND length_mm = 12000";
    assert_eq!(number(&db, nobody), 4);
    assert_eq!(
        number(&db, "SELECT count(*) FROM lap_passes WHERE entry IS NULL"),
        4
    );
}

#[test]
#[ignore = "measures, checks nothing"]
fn measure_a_hundred_thousand_laps() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    let db = Database::open(&path).unwrap();
    let laps: Vec<Vec<u64>> = (0..4)
        .map(|lane| (0..50).map(|lap| 4_000 + 7 * lane + lap).collect())
        .collect();
    let result = run(ResultKind::Race, &laps, true);
    db.atomically(|db| {
        for index in 0..500 {
            db.save_result(&format!("run-{index}"), &result)?;
        }
        Ok::<_, DbError>(())
    })
    .unwrap();
    let size = || std::fs::metadata(&path).unwrap().len();
    let before = size();
    let begun = std::time::Instant::now();
    let (mut steps, mut longest) = (0, std::time::Duration::ZERO);
    loop {
        let step = std::time::Instant::now();
        let done = db.take_over_results(500, |_| false).unwrap();
        longest = longest.max(step.elapsed());
        steps += 1;
        if !done.more {
            break;
        }
    }
    println!(
        "{} laps taken over in {:?}, {steps} steps, the longest {longest:?}; {} bytes, {before} before",
        number(&db, "SELECT sum(laps) FROM laps"),
        begun.elapsed(),
        size() - before,
    );
    let noted = notes(&result);
    let begun = std::time::Instant::now();
    db.save_run_result("one", &result, None).unwrap();
    println!(
        "a race of 200 laps saved without its laps: {:?}",
        begun.elapsed()
    );
    let begun = std::time::Instant::now();
    db.save_run_result("two", &result, Some(&noted)).unwrap();
    println!(
        "a race of 200 laps saved with its laps: {:?}",
        begun.elapsed()
    );
    let begun = std::time::Instant::now();
    for lap in 0..20 {
        db.log_laps(&batch(&result, lap..lap + 1)).unwrap();
    }
    println!("a batch of a run under way: {:?}", begun.elapsed() / 20);
}

/// As the pages and the export of the service use it, with other runs than
/// [`measure_a_hundred_thousand_laps`]: 1 000 of 200 laps, one an hour.
#[test]
#[ignore = "measures, checks nothing"]
fn measure_reading_and_deleting_two_hundred_thousand_laps() {
    query::STEP.set(10_000);
    let folder = tempfile::tempdir().unwrap();
    let db = Database::open(&folder.path().join("slotpilot.db")).unwrap();
    let laps: Vec<Vec<u64>> = (0..4)
        .map(|lane| (0..50).map(|lap| 4_000 + 7 * lane + lap).collect())
        .collect();
    let mut result = run(ResultKind::Race, &laps, true);
    let begun = utc_millis("2026-01-01T00:00:00Z").unwrap();
    let hour = |hours: i64| begun + hours * 3_600_000;
    let text = |ms: i64| {
        let seconds = u64::try_from(ms / 1_000).unwrap();
        utc_timestamp(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
    };
    db.atomically(|db| {
        for index in 0..1_000 {
            result.started_at = text(hour(index));
            result.ended_at = text(hour(index) + 300_000);
            db.save_run_result(&format!("run-{index}"), &result, Some(&notes(&result)))?
                .laps?;
        }
        Ok::<_, DbError>(())
    })
    .unwrap();
    println!("{} laps", number(&db, "SELECT sum(laps) FROM laps"));
    let by_state = LapFilter {
        state: Some(LapState::Restarted),
        ..LapFilter::default()
    };
    let by_lane = LapFilter {
        lane: Some(3),
        kind: Some(LapKind::Race),
        ..LapFilter::default()
    };
    let read = |what: &str, filter: &LapFilter, limit: usize, pages: usize| {
        let (begun, mut longest) = (std::time::Instant::now(), std::time::Duration::ZERO);
        let (mut before, mut found) = (None, 0);
        for _ in 0..pages {
            let step = std::time::Instant::now();
            let read = db.read_laps(filter, before, limit).unwrap();
            longest = longest.max(step.elapsed());
            found += read.laps.len();
            before = read.older;
            if before.is_none() {
                break;
            }
        }
        println!(
            "{what}: {found} laps in {:?}, the longest step {longest:?}",
            begun.elapsed()
        );
    };
    read("a page", &LapFilter::default(), 100, 1);
    read("a page of one lane", &by_lane, 100, 1);
    read("a filter nothing fits", &by_state, 100, usize::MAX);
    read(
        "all for the export",
        &LapFilter::default(),
        1_000,
        usize::MAX,
    );
    let (begun, mut longest) = (std::time::Instant::now(), std::time::Duration::ZERO);
    let (mut lanes, mut before) = (BTreeMap::new(), None);
    loop {
        let step = std::time::Instant::now();
        before = db
            .add_lap_totals(&LapFilter::default(), before, &mut lanes)
            .unwrap();
        longest = longest.max(step.elapsed());
        if before.is_none() {
            break;
        }
    }
    println!(
        "totals: {:?}, the longest step {longest:?}",
        begun.elapsed()
    );
    let begun = std::time::Instant::now();
    db.laps_to_delete(hour(0), hour(1_000)).unwrap();
    println!("counting what to delete: {:?}", begun.elapsed());
    let (begun, mut longest, mut steps) = (std::time::Instant::now(), std::time::Duration::ZERO, 0);
    loop {
        let step = std::time::Instant::now();
        let deleted = db.delete_laps(hour(0), hour(1_000), 2_000).unwrap();
        longest = longest.max(step.elapsed());
        steps += 1;
        if deleted.is_none() {
            break;
        }
    }
    println!(
        "deleting all: {:?}, {steps} steps, the longest {longest:?}",
        begun.elapsed()
    );
}

#[test]
fn a_qualifying_in_groups_keeps_the_laps_with_the_lane_of_each_run() {
    let db = database();
    let mut result = run(
        ResultKind::Qualifying,
        &[vec![4_000, 4_100, 3_900], vec![4_200, 4_050]],
        false,
    );
    let mut noted = notes(&result);
    // Driver 10 in both groups, on lanes 1 and 2; driver 20 in the first.
    let of = |run, lane, laps| crate::results::ResultRun {
        run,
        lane,
        laps,
        timed_laps: laps,
        car: None,
        without_car: false,
    };
    result.entries[0].runs = vec![of(1, 1, 2), of(2, 2, 1)];
    result.entries[0].timed_laps[2].end_s = 3.9;
    result.entries[1].runs = vec![of(1, 2, 2)];
    let mut later = noted.stints[0].clone();
    later.lane = Some(2);
    later.laps = later.laps.split_off(2);
    later.entry = 3;
    noted.stints[0].laps.truncate(2);
    noted.stints.push(later);
    let saved = db.save_run_result("run", &result, Some(&noted)).unwrap();
    saved.laps.unwrap();
    let laps = |driver: i64, lane: usize| {
        let sql =
            format!("SELECT sum(laps) FROM lap_log WHERE driver = {driver} AND lane = {lane}");
        number(&db, &sql)
    };
    assert_eq!((laps(10, 1), laps(10, 2), laps(20, 2)), (2, 1, 2));
    // Taken over from the result alone, they are the same.
    let id = db.save_result("old", &result).unwrap();
    db.take_over_results(1_000, |_| false).unwrap();
    let sql = |lane: usize| {
        format!(
            "SELECT sum(laps) FROM lap_log WHERE result = {} AND driver = 10 AND lane = {lane}",
            id.0
        )
    };
    assert_eq!((number(&db, &sql(1)), number(&db, &sql(2))), (2, 1));
}

#[test]
fn a_practice_whose_drivers_changed_keeps_the_laps_with_the_lane_of_each_stint() {
    let db = database();
    let mut result = run(
        ResultKind::Practice,
        &[vec![4_000, 4_100, 3_900], vec![4_200]],
        false,
    );
    let mut noted = notes(&result);
    // Driver 10 left lane 1 after two laps, sat on it once more without
    // a lap, and then drove on it again.
    let of = |run, lane, laps| crate::results::ResultRun {
        run,
        lane,
        laps,
        timed_laps: 0,
        car: None,
        without_car: false,
    };
    for entry in &mut result.entries {
        entry.timed_laps = Vec::new();
    }
    result.entries[0].runs = vec![of(1, 1, 2), of(3, 1, 0), of(4, 1, 1)];
    result.entries[0].lap_timing = vec![crate::results::ResultLapTiming {
        lap: 3,
        sectors_s: vec![Some(1.5)],
        top_speed_m_s: None,
    }];
    result.entries[1].runs = vec![of(2, 2, 1)];
    let mut later = noted.stints[0].clone();
    later.laps = later.laps.split_off(2);
    for (number, lap) in later.laps.iter_mut().enumerate() {
        lap.number = number + 1;
    }
    later.entry = 4;
    noted.stints[0].laps.truncate(2);
    noted.stints.push(later);
    let saved = db.save_run_result("run", &result, Some(&noted)).unwrap();
    saved.laps.unwrap();
    let laps = |entry: usize| {
        number(
            &db,
            &format!("SELECT coalesce(sum(laps), 0) FROM lap_log WHERE entry = {entry}"),
        )
    };
    assert_eq!([laps(1), laps(2), laps(3), laps(4)], [2, 1, 0, 1]);
    // The stint's one lap ended when its pass was, and has its sector.
    let found = number(
        &db,
        "SELECT count(*) FROM lap_log WHERE entry = 4 AND time_known AND sectors_ms = '[1500]'",
    );
    assert_eq!(found, 1);
}
