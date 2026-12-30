//! Tests of drivers taking turns on the lanes while a practice is driven.

use slotpilot_store::{CommandAction, ResultEntry};

use super::*;

/// A practice of drivers 1 to `drivers` on two lanes, not started; who has
/// no lane waits.
fn practice(drivers: i64) -> Setup {
    practice_of(race_profile("r", RaceMode::Laps(5)), drivers)
}

fn practice_of(profile: RaceProfile, drivers: i64) -> Setup {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    setup
        .session
        .set_entrants((1..=drivers).map(entrant).collect())
        .unwrap();
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup
}

fn place(setup: &mut Setup, millis: u64, driver: i64, lane: Option<usize>) {
    setup.at(millis);
    let change = setup.session.place_entrant(driver, lane);
    assert_eq!(change, Ok(()), "driver {driver} to {lane:?} at {millis}");
}

fn on_lanes(setup: &Setup) -> Vec<Option<i64>> {
    lane_drivers(&setup.session.snapshot())
}

/// The result as it would be saved now.
fn result_of(setup: &Setup) -> RaceResult {
    setup.session.run_result().unwrap().1
}

fn entry_of(result: &RaceResult, driver: i64) -> &ResultEntry {
    let of = |entry: &&ResultEntry| entry.driver.as_ref().is_some_and(|d| d.id == driver);
    result.entries.iter().find(of).unwrap()
}

/// The stints of an entry: number, lane and laps.
fn stints(entry: &ResultEntry) -> Vec<(usize, usize, usize)> {
    let stint = |run: &slotpilot_store::ResultRun| (run.run, run.lane, run.laps);
    entry.runs.iter().map(stint).collect()
}

/// Someone's place in the snapshot: driver, lane now, laps, best lap and
/// its lane.
type Place = (i64, Option<usize>, usize, Option<u64>, usize);

fn everyone(setup: &Setup) -> Vec<Place> {
    let snapshot = setup.session.snapshot();
    let standings = snapshot.practice.standings.iter();
    standings
        .map(|s| {
            let driver = s.driver.as_ref().map_or(0, |driver| driver.id);
            (driver, s.on_lane, s.laps, s.best_lap_ms, s.lane)
        })
        .collect()
}

#[test]
fn a_waiting_driver_relieves_who_is_on_the_lane() {
    let mut setup = practice(3);
    setup.command_at(0, Command::Start).unwrap();
    // The first lap runs from the start.
    setup.pass(0, 4_000);
    setup.pass(1, 4_500);
    assert!(everyone(&setup).is_empty());
    place(&mut setup, 6_000, 3, Some(0));
    assert_eq!(on_lanes(&setup), [Some(3), Some(2)]);
    // The lap driver 1 was on counts for nobody; the first pass starts the
    // new driver's first lap.
    setup.pass(0, 9_000);
    assert_eq!(setup.laps(), [(1, 1), (0, 0)]);
    setup.pass(0, 12_500);
    assert_eq!(
        everyone(&setup),
        [
            (3, Some(0), 1, Some(3_500), 0),
            (1, None, 1, Some(4_000), 0),
            (2, Some(1), 1, Some(4_500), 1),
        ]
    );
    let result = result_of(&setup);
    let order: Vec<_> = result
        .entries
        .iter()
        .map(|e| (e.driver.as_ref().unwrap().id, e.position, stints(e)))
        .collect();
    assert_eq!(
        order,
        [
            (3, 1, vec![(3, 1, 1)]),
            (1, 2, vec![(1, 1, 1)]),
            (2, 3, vec![(2, 2, 1)]),
        ]
    );
}

#[test]
fn who_comes_back_goes_on_with_their_laps() {
    let mut setup = practice(3);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    place(&mut setup, 6_000, 3, Some(0));
    setup.pass(0, 9_000);
    // Now on the other lane, whose driver waits.
    place(&mut setup, 10_000, 1, Some(1));
    assert_eq!(on_lanes(&setup), [Some(3), Some(1)]);
    setup.pass(1, 11_000);
    setup.pass(1, 14_000);
    setup.pass(1, 17_200);
    let snapshot = setup.session.snapshot();
    let row = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
    assert_eq!((row.laps, row.best_lap_ms), (3, Some(3_000)));
    assert_eq!(row.recent_laps_ms, [4_000, 3_000, 3_200]);
    assert_eq!(row.best_lap_number, Some(2));
    let result = result_of(&setup);
    let entry = entry_of(&result, 1);
    assert_eq!(stints(entry), [(1, 1, 1), (4, 2, 2)]);
    assert_eq!(entry.lap_times_s, [4.0, 3.0, 3.2]);
    // The lane of the best lap.
    assert_eq!((entry.lane, entry.laps), (Some(2), 3));
    // Someone who only stood there has an entry without laps.
    assert_eq!(stints(entry_of(&result, 2)), [(2, 2, 0)]);
}

#[test]
fn drivers_swap_lanes_and_leave_them() {
    let mut setup = practice(2);
    setup.command_at(0, Command::Start).unwrap();
    for lane in [0, 1] {
        setup.pass(lane, 1_000);
        setup.pass(lane, 5_000 + lane as u64);
    }
    place(&mut setup, 6_000, 1, Some(1));
    assert_eq!(on_lanes(&setup), [Some(2), Some(1)]);
    place(&mut setup, 7_000, 2, None);
    assert_eq!(on_lanes(&setup), [None, Some(1)]);
    // Nobody's laps, as in a practice begun with the lane free.
    setup.pass(0, 8_000);
    setup.pass(0, 12_000);
    let result = result_of(&setup);
    assert_eq!(stints(entry_of(&result, 1)), [(1, 1, 1), (4, 2, 0)]);
    assert_eq!(stints(entry_of(&result, 2)), [(2, 2, 1), (3, 1, 0)]);
    let nobody: Vec<_> = result
        .entries
        .iter()
        .filter(|e| e.driver.is_none())
        .map(stints)
        .collect();
    assert_eq!(nobody, [[(5, 1, 1)]]);
}

#[test]
fn a_change_is_possible_in_a_pause_and_in_chaos_but_not_once_it_is_over() {
    let mut setup = practice(3);
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(1_000, Command::Pause).unwrap();
    place(&mut setup, 2_000, 3, Some(0));
    setup.command_at(3_000, Command::Resume).unwrap();
    setup.pass(0, 4_000);
    setup.pass(0, 8_000);
    chaos(&mut setup, 0, 9_000);
    place(&mut setup, 10_000, 1, Some(0));
    setup.command_at(11_000, Command::Resume).unwrap();
    assert_eq!(stints(entry_of(&result_of(&setup), 3)), [(3, 1, 1)]);
    setup.command_at(12_000, Command::Pause).unwrap();
    setup.command_at(13_000, Command::End).unwrap();
    assert!(!setup.session.field_open());
    let refused = setup.session.place_entrant(3, Some(0));
    assert_eq!(refused, Err(SessionError::NotAllowed));
}

#[test]
fn added_drivers_wait_and_removed_ones_keep_their_times() {
    let mut setup = practice(1);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.at(6_000);
    setup.session.add_entrants(vec![entrant(2)]).unwrap();
    assert_eq!(on_lanes(&setup), [Some(1), None]);
    // Whoever is only on the list has not driven.
    assert_eq!(result_of(&setup).entries.len(), 1);
    setup.session.remove_entrant(1).unwrap();
    assert_eq!(on_lanes(&setup), [None, None]);
    let result = result_of(&setup);
    assert_eq!(entry_of(&result, 1).lap_times_s, [4.0]);
    // Back on the list and a lane they go on.
    setup.session.add_entrants(vec![entrant(1)]).unwrap();
    place(&mut setup, 7_000, 1, Some(1));
    setup.pass(1, 8_000);
    setup.pass(1, 11_000);
    assert_eq!(entry_of(&result_of(&setup), 1).lap_times_s, [4.0, 3.0]);
}

#[test]
fn a_practice_nobody_changed_is_saved_as_ever() {
    let mut setup = practice(2);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    // The list changed, but nobody on a lane.
    setup.at(5_500);
    setup.session.add_entrants(vec![entrant(3)]).unwrap();
    setup.session.move_entrant(3, 0).unwrap();
    place(&mut setup, 5_600, 1, Some(0));
    let result = result_of(&setup);
    assert!(result.entries.iter().all(|e| e.runs.is_empty()));
    assert!(result.events.iter().all(|e| e.run.is_none()));
    assert!(setup.session.snapshot().practice.standings.is_empty());
}

#[test]
fn another_car_begins_a_stint_of_its_own() {
    let mut setup = practice(1);
    let car = |id: i64, name: &str| CarRef {
        id,
        name: name.to_owned(),
        scale: None,
        photo: None,
    };
    let mut first = entrant(1);
    first.car = Some(car(7, "BMW"));
    setup.session.set_entrants(vec![first.clone()]).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.at(6_000);
    first.car = Some(car(8, "Porsche"));
    setup.session.assign_lane(0, Some(first), None).unwrap();
    setup.pass(0, 7_000);
    setup.pass(0, 12_000);
    let result = result_of(&setup);
    let entry = entry_of(&result, 1);
    assert_eq!(stints(entry), [(1, 1, 1), (3, 1, 1)]);
    // The entry has the car of the best lap, the stint its own.
    assert_eq!(entry.car.as_ref().unwrap().id, 7);
    let cars: Vec<_> = (entry.runs.iter())
        .map(|run| run.car.as_ref().map(|car| car.id))
        .collect();
    assert_eq!(cars, [None, Some(8)]);
    // An unchanged name of the same car is no change.
    let before = setup.session.run.as_ref().unwrap().stints.len();
    let mut renamed = entrant(1);
    renamed.car = Some(car(8, "Porsche 911"));
    setup.session.set_entrants(vec![renamed]).unwrap();
    assert_eq!(setup.session.run.as_ref().unwrap().stints.len(), before);
}

#[test]
fn a_new_driver_starts_with_a_full_tank() {
    let mut profile = fuel_profile();
    profile.id = "r".into();
    let mut setup = practice_of(profile, 3);
    setup.command_at(0, Command::Start).unwrap();
    for at in [1_000, 5_000, 9_000] {
        setup.pass(0, at);
        setup.leave(0, at + 50);
    }
    assert_eq!(percents(&setup.session.snapshot())[0], (0, Some(10)));
    place(&mut setup, 10_000, 3, Some(0));
    assert_eq!(percents(&setup.session.snapshot())[0], (0, Some(100)));
    place(&mut setup, 11_000, 1, Some(0));
    assert_eq!(percents(&setup.session.snapshot())[0], (0, Some(100)));
}

#[test]
fn a_change_is_in_the_event_log_and_the_log_of_commands() {
    let mut setup = practice(3);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.session.take_commands();
    setup.at(6_000);
    let by = Some(CommandGiver {
        name: "Boss".into(),
        token: false,
    });
    setup
        .session
        .field_given_by(by, |s| s.place_entrant(3, Some(0)))
        .unwrap();
    let nobody = setup
        .session
        .field_given_by(None, |s| s.place_entrant(2, None));
    nobody.unwrap();
    let commands: Vec<_> = (setup.session.take_commands().into_iter())
        .map(|c| (c.action, c.lane, c.driver))
        .collect();
    assert_eq!(
        commands,
        [
            (CommandAction::PutOnLane, Some(1), Some("Driver 3".into())),
            (CommandAction::TakeOffLane, Some(2), Some("Driver 2".into())),
        ]
    );
    let result = result_of(&setup);
    let changes: Vec<_> = (result.events.iter())
        .filter(|e| {
            matches!(
                e.kind,
                ResultEventKind::PutOnLane | ResultEventKind::TakenOffLane
            )
        })
        .map(|e| (e.kind, e.at_s, e.lane, e.driver, e.run))
        .collect();
    assert_eq!(
        changes,
        [
            (ResultEventKind::PutOnLane, 6.0, Some(1), Some(3), Some(3)),
            (
                ResultEventKind::TakenOffLane,
                6.0,
                Some(2),
                Some(2),
                Some(2)
            ),
        ]
    );
    // Passes say the stint they were of.
    let passes: Vec<_> = (result.events.iter())
        .filter(|e| e.kind == ResultEventKind::Pass)
        .map(|e| e.run)
        .collect();
    assert_eq!(passes, [Some(1)]);
}

#[test]
fn a_team_is_relieved_as_one_and_its_starter_drives_again() {
    let mut setup = practice(0);
    let of = |entry: LaneEntry| EntrantDto {
        driver: entry.driver.unwrap(),
        car: entry.car,
        team: entry.team,
        drivers: entry.drivers,
    };
    setup
        .session
        .set_entrants(vec![of(team(0)), entrant(2), entrant(3)])
        .unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.at(4_500);
    setup.session.change_driver(0, 11).unwrap();
    assert_eq!(on_lanes(&setup)[0], Some(11));
    setup.pass(0, 8_000);
    place(&mut setup, 9_500, 3, Some(0));
    assert_eq!(on_lanes(&setup)[0], Some(3));
    place(&mut setup, 10_000, 1, Some(0));
    assert_eq!(on_lanes(&setup)[0], Some(1));
    setup.pass(0, 11_000);
    setup.pass(0, 15_000);
    let result = result_of(&setup);
    let entry = result.entries.iter().find(|e| e.team.is_some()).unwrap();
    assert_eq!(entry.lap_times_s, [4.0, 4.0, 4.0]);
    let drivers: Vec<_> = (0..3)
        .map(|lap| entry.lap_driver(lap).unwrap().id)
        .collect();
    assert_eq!(drivers, [1, 11, 1]);
    let changes: Vec<_> = (entry.driver_changes.iter())
        .map(|change| (change.at_s, change.lap, change.driver))
        .collect();
    assert_eq!(changes, [(4.5, 2, 11), (10.0, 3, 1)]);
}

#[test]
fn a_crash_after_a_change_loses_nothing() {
    let mut before = practice(4);
    let mut journal = Vec::new();
    before.command_at(1_000, Command::Start).unwrap();
    before.pass(0, 5_000);
    before.at(6_500);
    before
        .session
        .field_given_by(None, |s| s.place_entrant(3, Some(0)))
        .unwrap();
    before.pass(0, 8_000);
    before.pass(0, 11_000);
    before.at(11_500);
    before.session.remove_entrant(4).unwrap();
    // The very last thing before the crash.
    place(&mut before, 12_000, 1, Some(1));
    journal_of(&mut before, &mut journal);
    let journal: Vec<JournalEntry> = journal
        .iter()
        .map(|entry| serde_json::from_str(&serde_json::to_string(entry).unwrap()).unwrap())
        .collect();

    let mut after = practice(2);
    after.at(300);
    after.session.offer_recovery(journal, Some(12_000));
    after.session.recover().unwrap();
    assert_eq!(on_lanes(&after), [Some(3), Some(1)]);
    let field = |setup: &Setup| setup.session.status_now().field;
    assert_eq!(field(&after), field(&before));
    assert_eq!(everyone(&after), everyone(&before));
    let (kept, was) = (result_of(&after), result_of(&before));
    assert_eq!(kept.entries, was.entries);
    let changes = |result: &RaceResult| {
        let of = |e: &&slotpilot_store::ResultEvent| e.kind == ResultEventKind::PutOnLane;
        result.events.iter().filter(of).cloned().collect::<Vec<_>>()
    };
    assert_eq!(changes(&kept), changes(&was));
    // It goes on, with changes as before.
    after.command_at(1_300, Command::Resume).unwrap();
    after.pass(1, 2_300);
    after.pass(1, 5_300);
    place(&mut after, 5_400, 2, Some(0));
    let result = result_of(&after);
    assert_eq!(entry_of(&result, 1).lap_times_s, [4.0, 3.0]);
    assert_eq!(stints(entry_of(&result, 2)), [(2, 2, 0), (5, 1, 0)]);
}

/// Whatever race control does, everyone has the laps their lane saw while
/// they sat there.
#[test]
fn everyone_has_the_laps_of_the_lanes_while_they_were_there() {
    let mut state = 0x5107_1230_u64;
    let mut below = move |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % below
    };
    for round in 0..40 {
        let mut setup = Setup::with(
            vec![track_profile("a", 3)],
            vec![race_profile("r", RaceMode::Laps(5))],
        );
        let drivers = 1 + below(6) as i64;
        setup
            .session
            .set_entrants((1..=drivers).map(entrant).collect())
            .unwrap();
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(1_000, Command::Start).unwrap();
        // The laps a person counting at the track has: by driver (0 for
        // nobody on a lane, by lane), each with its time. The first ones
        // run from the start.
        let mut counted = std::collections::BTreeMap::<(i64, usize), Vec<u64>>::new();
        let mut since: Vec<Option<u64>> = vec![Some(1_000); 3];
        let mut now = 1_000;
        for _ in 0..150 {
            now += 1_600 + below(3_000);
            let was = on_lanes(&setup);
            match below(8) {
                0 => {
                    let driver = 1 + below(7) as i64;
                    let lane = [None, Some(0), Some(1), Some(2)][below(4) as usize];
                    setup.at(now);
                    let _ = setup.session.place_entrant(driver, lane);
                }
                1 => {
                    let driver = 1 + below(7) as i64;
                    setup.at(now);
                    let lane = below(3) as usize;
                    let entrant = (below(4) > 0).then(|| entrant(driver));
                    setup.session.assign_lane(lane, entrant, None).unwrap();
                }
                2 => {
                    let driver = 1 + below(7) as i64;
                    setup.at(now);
                    let _ = match below(2) {
                        0 => setup.session.remove_entrant(driver),
                        _ => setup.session.add_entrants(vec![entrant(driver)]),
                    };
                }
                _ => {
                    let lane = below(3) as usize;
                    setup.pass(lane, now);
                    if let Some(from) = since[lane].replace(now) {
                        let who = was[lane].map_or((0, lane), |driver| (driver, 0));
                        counted.entry(who).or_default().push(now - from);
                    }
                }
            }
            for (lane, now_on) in on_lanes(&setup).into_iter().enumerate() {
                if now_on != was[lane] {
                    since[lane] = None;
                }
            }
        }
        let result = result_of(&setup);
        let mut driven = std::collections::BTreeMap::new();
        for entry in &result.entries {
            let who = match (&entry.driver, entry.lane) {
                (Some(driver), _) => (driver.id, 0),
                (None, lane) => (0, lane.unwrap() - 1),
            };
            let times: Vec<u64> = (entry.lap_times_s.iter())
                .map(|time| (time * 1_000.0).round() as u64)
                .collect();
            assert_eq!(times.len(), entry.laps, "round {round}");
            if !entry.runs.is_empty() {
                let sum: usize = entry.runs.iter().map(|run| run.laps).sum();
                assert_eq!(sum, entry.laps, "round {round}");
            }
            if !times.is_empty() {
                assert_eq!(driven.insert(who, times), None, "round {round}: twice");
            }
        }
        assert_eq!(driven, counted, "round {round}");
    }
}

/// A replay of the result shows every lane and everyone as they were.
#[test]
fn a_replay_shows_who_drove_when() {
    let mut profile = fuel_profile();
    profile.id = "r".into();
    profile.rules.fuel.as_mut().unwrap().consumption_per_lap = 10.0;
    let mut setup = practice_of(profile, 3);
    let mut seen = Vec::new();
    let look = |setup: &Setup| {
        let snapshot = setup.session.snapshot();
        let mut lanes: Vec<_> = (snapshot.standings.iter())
            .map(|s| (s.lane, s.laps, s.best_lap_ms, s.recent_laps_ms.clone()))
            .collect();
        lanes.sort();
        // Two without a lap stand in no order.
        let mut everyone = everyone(setup);
        everyone.retain(|row| row.2 > 0);
        (on_lanes(setup), lanes, everyone, percents(&snapshot))
    };
    setup.command_at(0, Command::Start).unwrap();
    let mut step = |setup: &mut Setup, at: u64| {
        setup.at(at + 100);
        setup.session.tick();
        seen.push((at + 100, look(setup)));
    };
    for (at, lane) in [(4_000, 0), (4_500, 1), (8_100, 0)] {
        setup.pass(lane, at);
        setup.leave(lane, at + 50);
        step(&mut setup, at);
    }
    place(&mut setup, 9_000, 3, Some(0));
    step(&mut setup, 9_000);
    for at in [10_000, 13_000, 16_500] {
        setup.pass(0, at);
        setup.leave(0, at + 50);
        step(&mut setup, at);
    }
    place(&mut setup, 17_000, 2, None);
    step(&mut setup, 17_000);
    place(&mut setup, 18_000, 1, Some(1));
    step(&mut setup, 18_000);
    for at in [19_000, 22_900] {
        setup.pass(1, at);
        setup.leave(1, at + 50);
        step(&mut setup, at);
    }
    setup.command_at(24_000, Command::Pause).unwrap();
    setup.command_at(24_000, Command::End).unwrap();
    let result = results(&mut setup).0.remove(0);
    let saved = slotpilot_store::SavedResult {
        id: slotpilot_store::ResultId(1),
        run: "run".into(),
        name: None,
        result,
        past: None,
        certificate: None,
        imported: false,
    };
    let known = crate::replay::Known::default();
    let run = std::slice::from_ref(&saved);
    let replay = crate::replay::Replay::new(&saved, run, known).unwrap();
    for (at, (drivers, lanes, everyone, fuel)) in seen {
        let shown = replay.snapshot(at);
        assert_eq!(lane_drivers(&shown), drivers, "at {at}");
        let mut rows: Vec<_> = (shown.standings.iter())
            .filter(|s| drivers[s.lane].is_some())
            .map(|s| (s.lane, s.laps, s.best_lap_ms, s.recent_laps_ms.clone()))
            .collect();
        rows.sort();
        let of_drivers: Vec<_> = (lanes.into_iter())
            .filter(|(lane, ..)| drivers[*lane].is_some())
            .collect();
        assert_eq!(rows, of_drivers, "at {at}");
        let mut standings: Vec<_> = (shown.practice.standings.iter())
            .map(|s| {
                let driver = s.driver.as_ref().unwrap().id;
                (driver, s.on_lane, s.laps, s.best_lap_ms, s.lane)
            })
            .collect();
        standings.retain(|row| row.2 > 0);
        assert_eq!(standings, everyone, "at {at}");
        let fuel: Vec<_> = (fuel.into_iter())
            .filter(|(lane, _)| drivers[*lane].is_some())
            .collect();
        assert_eq!(percents(&shown), fuel, "at {at}");
    }
}

#[test]
fn a_practice_all_who_drove_have_left_ends_with_its_time() {
    let mut profile = race_profile("r", RaceMode::Laps(5));
    profile.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(20));
    let mut setup = practice_of(profile, 3);
    let mut journal = Vec::new();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    // Driver 3 relieves the only one who drove, and never passes.
    place(&mut setup, 5_000, 3, Some(0));
    tick_at(&mut setup, 19_900);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    tick_at(&mut setup, 20_080);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    assert_eq!(snapshot.elapsed_ms, 20_000);
    journal_of(&mut setup, &mut journal);
    let (saved, _) = results(&mut setup);
    assert_eq!(entry_of(&saved[0], 1).laps, 1);

    // After a crash there is nothing to go on with, and the result is there.
    let mut profile = race_profile("r", RaceMode::Laps(5));
    profile.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(20));
    let mut restarted = with_profile(profile);
    restarted.session.offer_recovery(journal, None);
    assert!(restarted.session.status_now().recovery.is_none());
    let rebuilt = restarted.session.take_result_changes();
    assert!(
        matches!(&rebuilt[..], [ResultChange::SaveIfMissing { result, .. }]
        if entry_of(result, 1).laps == 1)
    );
}

#[test]
fn the_best_driver_is_named_at_the_end_also_without_a_lane() {
    let mut setup = practice(3);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 4_500);
    place(&mut setup, 6_000, 3, Some(0));
    setup.session.take_announcements();
    setup.command_at(7_000, Command::End).unwrap();
    let ends = |setup: &mut Setup| -> Vec<AnnouncementDto> {
        let said = setup.session.take_announcements().into_iter();
        said.filter(|event| {
            matches!(
                event,
                AnnouncementDto::RaceOver { .. } | AnnouncementDto::MeetingOver { .. }
            )
        })
        .collect()
    };
    let winner = Some(entrant(1).driver);
    assert_eq!(ends(&mut setup), [AnnouncementDto::MeetingOver { winner }]);

    // On a lane, by the lane as ever; and nobody without a lap.
    let mut setup = practice(3);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_500);
    place(&mut setup, 6_000, 3, Some(0));
    setup.command_at(7_000, Command::End).unwrap();
    let winner = Some(1);
    assert_eq!(ends(&mut setup), [AnnouncementDto::RaceOver { winner }]);
    let mut setup = practice(3);
    setup.command_at(0, Command::Start).unwrap();
    place(&mut setup, 6_000, 3, Some(0));
    setup.command_at(7_000, Command::End).unwrap();
    assert_eq!(
        ends(&mut setup),
        [AnnouncementDto::RaceOver { winner: None }]
    );
}

#[test]
fn laps_without_a_car_are_not_those_of_the_car_got_later() {
    let mut setup = practice(1);
    setup
        .session
        .assign_lane(
            0,
            Some(EntrantDto {
                car: None,
                ..entrant(1)
            }),
            None,
        )
        .unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 5_000);
    setup.at(6_000);
    setup
        .session
        .assign_lane(0, Some(entrant(1)), entrant(1).car)
        .unwrap();
    setup.pass(0, 7_000);
    setup.pass(0, 11_000);
    let result = result_of(&setup);
    let entry = entry_of(&result, 1);
    assert_eq!(entry.lap_times_s, [5.0, 4.0]);
    let cars = [0, 1].map(|lap| entry.car_of_lap(lap).map(|car| car.id));
    assert_eq!(cars, [None, Some(10)]);
}
