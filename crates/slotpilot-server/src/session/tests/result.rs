//! Tests of the result: saving it, race events, names of runs and track
//! records.

use super::*;

/// Drives `laps` (each lane's lap times in ms) from a start at
/// `start`, the passes in the order they happen.
fn drive_laps(setup: &mut Setup, start: u64, laps: &[&[u64]]) {
    let mut passes: Vec<(u64, usize)> = Vec::new();
    for (lane, times) in laps.iter().enumerate() {
        let mut at = start;
        for time in *times {
            at += time;
            passes.push((at, lane));
        }
    }
    passes.sort_unstable();
    for (at, lane) in passes {
        setup.pass(lane, at);
    }
}

#[test]
fn a_consistency_race_shows_the_spread_and_is_saved_in_its_order() {
    let mut profile = race_profile("r", RaceMode::Laps(7));
    profile.rules.ranking = Ranking::Consistency;
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    // Lane 0 is fast but uneven, lane 1 even.
    let uneven = [3_000, 3_000, 3_500, 3_000, 3_500, 3_000, 3_500];
    let even = [4_000, 4_000, 4_100, 4_000, 4_100, 4_000, 4_100];
    drive_laps(&mut setup, 0, &[&uneven[..6], &even[..6]]);
    let snapshot = setup.session.snapshot();
    let order: Vec<usize> = snapshot.standings.iter().map(|s| s.lane).collect();
    assert_eq!(order, [1, 0]);
    let leader = &snapshot.standings[0];
    assert_eq!(leader.gap, None);
    assert_eq!(
        leader.consistency,
        Some(ConsistencyDto {
            spread_ms: Some(49),
            laps: 5,
            rated: true,
            last_off_mean_ms: Some(-40),
        })
    );
    assert_eq!(snapshot.standings[1].gap, None);
    let value = serde_json::to_value(&snapshot).unwrap();
    crate::openapi::assert_matches(
        serde_json::json!({"$ref": "#/components/schemas/Snapshot"}),
        &value,
    );
    setup.pass(0, uneven.iter().sum());
    setup.pass(1, even.iter().sum());
    let (saved, _) = results(&mut setup);
    let race = saved.last().unwrap();
    assert_eq!(race.ranking, slotpilot_store::ResultRanking::Consistency);
    let lanes: Vec<_> = race.entries.iter().map(|entry| entry.lane).collect();
    assert_eq!(lanes, [Some(2), Some(1)]);
}

#[test]
fn a_race_by_distance_shows_no_spread() {
    let mut setup = Setup::new(RaceMode::Laps(7));
    setup.command_at(0, Command::Start).unwrap();
    drive_laps(&mut setup, 0, &[&[3_000, 3_000, 3_000]]);
    let snapshot = setup.session.snapshot();
    assert!(snapshot.standings.iter().all(|s| s.consistency.is_none()));
    let value = serde_json::to_value(&snapshot).unwrap();
    assert!(value["standings"][0].get("consistency").is_none());
}

#[test]
fn a_consistency_race_in_heats_places_by_the_spread_over_the_heats() {
    let mut profile = race_profile("r", RaceMode::Laps(4));
    profile.meeting = Some(rotation());
    profile.rules.ranking = Ranking::Consistency;
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    setup
        .session
        .set_entrants([1, 2].map(entrant).into())
        .unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    // Driver 1 is fast but uneven, driver 2 even.
    let uneven: &[u64] = &[3_000, 3_000, 3_500, 3_000];
    let even: &[u64] = &[4_000, 4_000, 4_100, 4_000];
    for (heat, start) in [(0, 0), (1, 30_000)] {
        setup.command_at(start, Command::Start).unwrap();
        let seats = plan(&setup.session.snapshot())[heat].clone();
        let mut laps = [even, even];
        for (lane, driver) in seats {
            laps[lane] = if driver == 1 { uneven } else { even };
        }
        drive_laps(&mut setup, start, &laps);
        let shown = setup.session.snapshot();
        assert!(shown.standings.iter().all(|s| s.consistency.is_some()));
    }
    let snapshot = setup.session.snapshot();
    let standings = &snapshot.meeting.as_ref().unwrap().standings;
    let order: Vec<i64> = standings.iter().map(|s| s.driver).collect();
    assert_eq!(order, [2, 1]);
    assert_eq!(
        standings[0].consistency,
        Some(ConsistencyDto {
            spread_ms: Some(47),
            laps: 6,
            rated: true,
            last_off_mean_ms: None,
        })
    );
    let (saved, _) = results(&mut setup);
    let overall = saved.last().unwrap();
    assert_eq!(overall.kind, ResultKind::Meeting);
    assert_eq!(overall.ranking, slotpilot_store::ResultRanking::Consistency);
    assert!(
        saved
            .iter()
            .all(|result| result.ranking == slotpilot_store::ResultRanking::Consistency)
    );
}

#[test]
fn a_finished_race_is_saved_once_with_every_lap() {
    let mut setup = Setup::new(RaceMode::Laps(2));
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 4_500);
    assert_eq!(results(&mut setup), (vec![], vec![]));
    setup.pass(0, 7_900);
    setup.pass(1, 9_000);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    let result = &saved[0];
    assert_eq!(result.kind, slotpilot_store::ResultKind::Race);
    assert_eq!(result.length, Some(ResultLength::Laps { laps: 2 }));
    // The track as it was, to be shown without its profile.
    let track = slotpilot_store::ResultTrack::of(setup.session.track_profile("a").unwrap());
    assert_eq!(result.track, track);
    assert!(!track.lanes.is_empty());
    let entries: Vec<_> = result
        .entries
        .iter()
        .map(|e| (e.position, e.lane, e.laps, e.time_s, e.lap_times_s.clone()))
        .collect();
    assert_eq!(
        entries,
        [
            (1, Some(1), 2, Some(7.9), vec![4.0, 3.9]),
            (2, Some(2), 2, Some(9.0), vec![4.5, 4.5]),
        ]
    );
    assert_eq!(
        result.entries[0].driver.as_ref().map(|d| d.name.as_str()),
        Some("Driver 0")
    );
    // Nothing more once it is saved, also not when going back to setup.
    setup.command_at(10_000, Command::BackToSetup).unwrap();
    assert_eq!(results(&mut setup), (vec![], vec![]));
}

#[test]
fn lanes_nobody_drove_or_was_put_on_are_left_out() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    setup.command_at(5_000, Command::End).unwrap();
    let (saved, _) = results(&mut setup);
    let lanes: Vec<_> = saved[0].entries.iter().map(|e| e.lane).collect();
    assert_eq!(lanes, [Some(2)]);
}

#[test]
fn a_discarded_or_restarted_run_is_forgotten() {
    let mut setup = Setup::new(RaceMode::Laps(5));
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(1_000, Command::Restart).unwrap();
    let (saved, forgotten) = results(&mut setup);
    assert!(saved.is_empty());
    assert_eq!(forgotten.len(), 1);
    setup.command_at(1_500, Command::Start).unwrap();
    setup.command_at(2_000, Command::Discard).unwrap();
    let (_, again) = results(&mut setup);
    assert_eq!(again.len(), 1);
    assert_ne!(again[0], forgotten[0]);
}

#[test]
fn restarting_a_race_that_is_over_keeps_its_result() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 4_100);
    setup.command_at(5_000, Command::Restart).unwrap();
    let (saved, forgotten) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert!(forgotten.is_empty());
}

#[test]
fn practice_and_qualifying_are_saved_when_over() {
    let mut setup = Setup::new(RaceMode::Laps(5));
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(0, 8_000);
    setup.command_at(9_000, Command::End).unwrap();
    let (saved, _) = results(&mut setup);
    assert_eq!(saved[0].kind, slotpilot_store::ResultKind::Practice);
    assert_eq!(saved[0].length, None);
    assert_eq!(saved[0].entries[0].lap_times_s, [4.0, 4.0]);
    assert_eq!(saved[0].entries[0].time_s, None);

    setup.command_at(10_000, Command::BackToSetup).unwrap();
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(11_000, Command::Start).unwrap();
    setup.pass(1, 15_000);
    setup.command_at(20_000, Command::End).unwrap();
    let (saved, _) = results(&mut setup);
    assert_eq!(saved[0].kind, slotpilot_store::ResultKind::Qualifying);
    assert_eq!(saved[0].entries[0].lane, Some(2));
    assert_eq!(saved[0].entries[0].best_lap_s, Some(4.0));
}

#[test]
fn each_heat_and_the_overall_result_are_saved() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 5_000);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].kind, slotpilot_store::ResultKind::Heat);
    assert_eq!(
        saved[0].heat,
        Some(slotpilot_store::ResultHeat {
            number: 1,
            round: slotpilot_store::ResultRound::Heats
        })
    );
    let drivers: Vec<_> = saved[0]
        .entries
        .iter()
        .map(|e| e.driver.as_ref().unwrap().id)
        .collect();
    assert_eq!(drivers, [1, 2]);
    for heat in 1..3 {
        let at = 10_000 * heat;
        setup.command_at(at, Command::Start).unwrap();
        setup.pass(0, at + 4_000);
        setup.pass(1, at + 5_000);
    }
    let (saved, _) = results(&mut setup);
    let kinds: Vec<_> = saved.iter().map(|r| r.kind).collect();
    use slotpilot_store::ResultKind::{Heat, Meeting};
    assert_eq!(kinds, [Heat, Heat, Meeting]);
    let overall = &saved[2];
    assert!(
        overall
            .entries
            .iter()
            .all(|e| e.lane.is_none() && e.heats == Some(2))
    );
    assert_eq!(overall.entries.len(), 3);
}

/// The names given to runs since the last look, by run.
fn names(setup: &mut Setup) -> Vec<(String, String)> {
    setup
        .session
        .take_result_changes()
        .into_iter()
        .filter_map(|change| match change {
            ResultChange::Name { run, name } => Some((run, name)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_run_is_named_when_it_begins() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.name_next_run(Some("Club race".to_owned()));
    setup.command_at(0, Command::Start).unwrap();
    let run = setup.session.run_id().unwrap();
    assert_eq!(names(&mut setup), [(run.clone(), "Club race".to_owned())]);
    // Kept for a restart, which begins a new run of the same name.
    setup.command_at(1_000, Command::Restart).unwrap();
    setup.command_at(2_000, Command::Start).unwrap();
    let again = setup.session.run_id().unwrap();
    assert_ne!(again, run);
    assert_eq!(names(&mut setup), [(again, "Club race".to_owned())]);
}

#[test]
fn the_name_of_the_next_run_is_shared_until_race_control_sets_up_the_next() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    assert_eq!(setup.session.snapshot().next_run_name, None);
    setup.session.name_next_run(Some("Club race".to_owned()));
    assert_eq!(
        setup.session.snapshot().next_run_name.as_deref(),
        Some("Club race")
    );
    // Discarded, the run is started again under the same name.
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(500, Command::Discard).unwrap();
    names(&mut setup);
    setup.command_at(1_000, Command::Start).unwrap();
    let run = setup.session.run_id().unwrap();
    assert_eq!(names(&mut setup), [(run, "Club race".to_owned())]);
    assert_eq!(
        setup.session.snapshot().next_run_name.as_deref(),
        Some("Club race"),
        "shown while the run is under way"
    );
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert_eq!(
        setup.session.snapshot().next_run_name.as_deref(),
        Some("Club race")
    );
    setup.command_at(5_000, Command::BackToSetup).unwrap();
    assert_eq!(setup.session.snapshot().next_run_name, None);
    setup.command_at(6_000, Command::Start).unwrap();
    assert_eq!(names(&mut setup), []);
}

#[test]
fn the_next_heat_keeps_the_name_of_its_run() {
    let mut setup = meeting(2, 5, rotation(), &[1, 2, 3]);
    setup.session.name_next_run(Some("Club race".to_owned()));
    setup.command_at(0, Command::Start).unwrap();
    let run = setup.session.run_id().unwrap();
    assert_eq!(names(&mut setup), [(run.clone(), "Club race".to_owned())]);
    setup.command_at(6_000, Command::EndRun).unwrap();
    setup.session.name_next_run(Some("Final".to_owned()));
    setup.command_at(10_000, Command::Start).unwrap();
    assert_eq!(setup.session.run_id().unwrap(), run);
    assert_eq!(names(&mut setup), []);
}

#[test]
fn a_run_is_named_when_the_lights_go_out() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.session.name_next_run(Some("Club race".to_owned()));
    setup.command_at(1_000, Command::Start).unwrap();
    assert_eq!(names(&mut setup), []);
    tick_at(&mut setup, 6_200);
    let run = setup.session.run_id().unwrap();
    assert_eq!(names(&mut setup), [(run, "Club race".to_owned())]);
}

#[test]
fn nothing_runs_in_setup_so_there_is_no_live_result() {
    let setup = Setup::new(RaceMode::Laps(5));
    assert!(setup.session.run_result().is_none());
}

#[test]
fn the_run_under_way_is_a_result_with_its_race_events() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_lane_entries(vec![driver(0)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 4_500);
    setup.pass(0, 7_900);
    chaos(&mut setup, 1, 9_000);
    setup.command_at(13_000, Command::Resume).unwrap();
    let (run, result) = setup.session.run_result().unwrap();
    assert_eq!(run.len(), 16);
    assert_eq!(result.kind, slotpilot_store::ResultKind::Race);
    let lane = result.entries.iter().find(|e| e.lane == Some(1)).unwrap();
    assert_eq!(lane.lap_times_s, [4.0, 3.9]);
    let events = event_kinds(&result);
    assert!(
        events.contains(&(ResultEventKind::FastestLap, 2, Some(1))),
        "{events:?}"
    );
    assert!(events.contains(&(ResultEventKind::Chaos, 3, Some(2))));
    let chaos = result
        .events
        .iter()
        .find(|e| e.kind == ResultEventKind::Chaos)
        .unwrap();
    assert_eq!(chaos.at_s, 9.0);
    assert_eq!(chaos.duration_s, Some(4.0));
}

#[test]
fn practice_keeps_its_pauses() {
    let mut setup = with_profile(race_profile("r", RaceMode::Laps(2)));
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 5_000);
    setup.command_at(6_000, Command::Pause).unwrap();
    setup.command_at(8_500, Command::Resume).unwrap();
    let (_, result) = setup.session.run_result().unwrap();
    assert_eq!(result.kind, slotpilot_store::ResultKind::Practice);
    assert_eq!(event_kinds(&result), [(ResultEventKind::Pause, 2, None)]);
    assert_eq!(race_events(&result)[0].duration_s, Some(2.5));
}

#[test]
fn saved_results_carry_the_race_events() {
    let mut setup = Setup::new(RaceMode::Laps(2));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.command_at(5_000, Command::Pause).unwrap();
    setup.command_at(6_000, Command::Resume).unwrap();
    setup.pass(0, 8_000);
    setup.command_at(9_000, Command::End).unwrap();
    let (saved, _) = results(&mut setup);
    let events = event_kinds(&saved[0]);
    assert!(
        events.contains(&(ResultEventKind::Pause, 2, None)),
        "{events:?}"
    );
    assert!(events.contains(&(ResultEventKind::Finished, 2, Some(1))));
}

#[test]
fn a_refuelling_stop_is_a_race_event() {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.leave(0, 4_010);
    setup.pass(0, 8_000);
    // A second of delay, then 10 % a second.
    setup.leave(0, 11_000);
    let (_, result) = setup.session.run_result().unwrap();
    let refuel = result
        .events
        .iter()
        .find(|e| e.kind == ResultEventKind::Refuel)
        .unwrap();
    assert_eq!((refuel.lap, refuel.lane), (2, Some(1)));
    assert_eq!(refuel.duration_s, Some(3.0));
    // A fuel warning, the pit stop and the refuelling.
    assert_eq!(race_events(&result).len(), 3, "{:?}", result.events);
}

#[test]
fn a_recovered_run_has_its_race_events_again() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    chaos(&mut before, None, 5_000);
    before.command_at(7_000, Command::Resume).unwrap();
    before.pass(0, 9_000);
    journal_of(&mut before, &mut journal);
    let (_, expected) = before.session.run_result().unwrap();

    let mut after = Setup::new(RaceMode::Laps(10));
    after.session.offer_recovery(journal, Some(10_000));
    after.session.recover().unwrap();
    let (_, result) = after.session.run_result().unwrap();
    assert_eq!(result.events[..expected.events.len()], expected.events[..]);
    assert_eq!(race_events(&result)[0].kind, ResultEventKind::Chaos);
    // The crash paused it.
    assert_eq!(
        race_events(&result).last().map(|e| e.kind),
        Some(ResultEventKind::Pause)
    );
}

/// The track records announced since the last look, as (lane, ms).
fn track_records(setup: &mut Setup) -> Vec<(usize, u64)> {
    setup
        .session
        .take_announcements()
        .into_iter()
        .filter_map(|event| match event {
            AnnouncementDto::TrackRecord { lane, time_ms } => Some((lane, time_ms)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_lap_faster_than_every_saved_one_is_a_track_record() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    assert_eq!(setup.session.wants_track_record(), Some("a"));
    setup.session.set_track_record("a", Some(4_000));
    assert_eq!(setup.session.wants_track_record(), None);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 4_100);
    // A first lap may be a record, but 4.000 only equals it.
    assert_eq!(track_records(&mut setup), []);
    setup.pass(1, 7_900);
    assert_eq!(track_records(&mut setup), [(1, 3_800)]);
    // Slower than the new record: none.
    setup.pass(0, 7_950);
    assert_eq!(track_records(&mut setup), []);
    setup.pass(0, 11_700);
    assert_eq!(track_records(&mut setup), [(0, 3_750)]);
    let (_, result) = setup.session.run_result().unwrap();
    let records: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == ResultEventKind::TrackRecord)
        .map(|e| (e.lane, e.time_s, e.lap))
        .collect();
    assert_eq!(records, [(Some(2), Some(3.8), 2), (Some(1), Some(3.75), 3)]);
}

#[test]
fn no_track_record_without_a_saved_lap_or_on_another_track() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_track_record("a", None);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(0, 7_000);
    assert_eq!(track_records(&mut setup), []);

    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_track_record("elsewhere", Some(9_000));
    assert_eq!(setup.session.wants_track_record(), Some("a"));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(0, 7_000);
    assert_eq!(track_records(&mut setup), []);
}

#[test]
fn a_saved_result_asks_for_the_track_record_again() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    setup.session.set_track_record("a", Some(5_000));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(0, 8_000);
    setup.pass(1, 4_500);
    setup.pass(1, 9_000);
    assert_eq!(setup.session.wants_track_record(), None);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(setup.session.wants_track_record(), Some("a"));
}

/// A race of two laps whose track record before the run was 4.000,
/// interrupted by a crash after lane 1 beat it with 3.900 and lane 0,
/// finished, with 3.800, and
/// continued in a service started anew, which looked the record up
/// again from the saved results: the run's laps are not among them.
fn recovered_after_track_records() -> (Setup, Setup) {
    let start = || {
        let mut setup = Setup::new(RaceMode::Laps(2));
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.set_track_record("a", Some(4_000));
        setup
    };
    let mut before = start();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    before.pass(1, 3_900);
    before.pass(0, 7_800);
    assert_eq!(track_records(&mut before), [(1, 3_900), (0, 3_800)]);
    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);
    let mut after = start();
    after.session.offer_recovery(journal, Some(8_000));
    after.session.recover().unwrap();
    (before, after)
}

fn logged_track_records(setup: &Setup) -> Vec<(Option<usize>, Option<f64>)> {
    let (_, result) = setup.session.run_result().unwrap();
    result
        .events
        .iter()
        .filter(|e| e.kind == ResultEventKind::TrackRecord)
        .map(|e| (e.lane, e.time_s))
        .collect()
}

#[test]
fn a_recovered_run_keeps_the_track_record_it_beat() {
    let (before, mut after) = recovered_after_track_records();
    assert_eq!(logged_track_records(&after), logged_track_records(&before));
    // Race control ends it at once, without another lap.
    after.command_at(500, Command::End).unwrap();
    let record = after
        .session
        .snapshot()
        .podium
        .unwrap()
        .track_record
        .unwrap();
    assert_eq!((record.time_ms, record.previous_ms), (3_800, 4_000));
    assert_eq!(record.lane, Some(0));
    assert_eq!(record.driver.map(|d| d.id), Some(1));
    assert_eq!(
        logged_track_records(&after),
        [(Some(2), Some(3.9)), (Some(1), Some(3.8))]
    );
}

#[test]
fn a_recovered_run_does_not_announce_its_track_record_again() {
    let (_, mut after) = recovered_after_track_records();
    after.command_at(500, Command::Resume).unwrap();
    after.pass(1, 4_500);
    assert_eq!(after.session.snapshot().state, RaceStatus::Over);
    assert_eq!(track_records(&mut after), []);
    assert_eq!(logged_track_records(&after).len(), 2);
    let record = after
        .session
        .snapshot()
        .podium
        .unwrap()
        .track_record
        .unwrap();
    assert_eq!((record.time_ms, record.previous_ms), (3_800, 4_000));
}

#[test]
fn a_journal_without_the_track_record_replays_no_records() {
    let mut before = Setup::new(RaceMode::Laps(2));
    before.session.set_track_record("a", Some(4_000));
    before.command_at(0, Command::Start).unwrap();
    before.pass(1, 3_900);
    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);
    // As written before journals kept the record.
    let Some(JournalEntry::Begin {
        track_record_ms, ..
    }) = journal.first_mut()
    else {
        panic!("the journal begins the run");
    };
    assert_eq!(*track_record_ms, Some(4_000));
    *track_record_ms = None;
    let mut after = Setup::new(RaceMode::Laps(2));
    after.session.set_track_record("a", Some(3_000));
    after.session.offer_recovery(journal, Some(4_000));
    after.session.recover().unwrap();
    assert_eq!(logged_track_records(&after), []);
    assert_eq!(after.session.track_record_ms(), Some(3_000));
}
