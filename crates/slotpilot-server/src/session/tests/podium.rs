//! Tests of the finish screens and the podium.

use super::*;

/// The heat's rows of the finish screen as (driver, laps).
fn heat_podium_rows(setup: &Setup) -> Option<Vec<(i64, usize)>> {
    let podium = setup.session.snapshot().heat_podium?;
    Some(
        podium
            .entries
            .iter()
            .map(|e| (e.driver.as_ref().unwrap().id, e.laps))
            .collect(),
    )
}

#[test]
fn each_heat_but_the_last_has_a_finish_screen_until_the_next_starts() {
    let mut setup = heats_with_lights();
    assert_eq!(heat_podium_rows(&setup), None);
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.pass(1, 6_000);
    assert_eq!(heat_podium_rows(&setup), None, "driver 1 still races");
    setup.pass(0, 6_500);
    let snapshot = setup.session.snapshot();
    // No final result: the winner screen is for the whole race.
    assert_eq!(snapshot.podium, None);
    let podium = snapshot.heat_podium.unwrap();
    assert_eq!(podium.ranking, PodiumRanking::Race);
    let lanes: Vec<_> = podium.entries.iter().map(|e| e.lane).collect();
    assert_eq!(lanes, [Some(1), Some(0)]);
    assert_eq!(heat_podium_rows(&setup).unwrap(), [(2, 1), (1, 1)]);

    // Gone with the countdown, and not back once it is called off.
    setup.command_at(10_000, Command::Start).unwrap();
    assert_eq!(heat_podium_rows(&setup), None);
    setup.command_at(11_000, Command::Pause).unwrap();
    assert_second_heat_up(&setup);
    assert_eq!(heat_podium_rows(&setup), None);

    setup.command_at(12_000, Command::Start).unwrap();
    tick_at(&mut setup, 16_200);
    assert_eq!(heat_podium_rows(&setup), None);
    // A heat thrown away has no result.
    setup.command_at(17_000, Command::DiscardHeat).unwrap();
    assert_eq!(heat_podium_rows(&setup), None);
    setup.command_at(18_000, Command::Start).unwrap();
    tick_at(&mut setup, 22_200);
    setup.pass(0, 25_000);
    setup.pass(1, 26_000);
    assert_eq!(heat_podium_rows(&setup).unwrap(), [(3, 1), (1, 1)]);

    // After the last heat only the overall result.
    setup.command_at(30_000, Command::Start).unwrap();
    tick_at(&mut setup, 34_200);
    setup.pass(0, 37_000);
    setup.pass(1, 38_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    assert_eq!(snapshot.heat_podium, None);
    let podium = snapshot.podium.unwrap();
    assert_eq!(podium.entries.len(), 3);
    assert!(podium.entries.iter().all(|e| e.lane.is_none()));
}

fn overall_order(setup: &Setup) -> Vec<i64> {
    let snapshot = setup.session.snapshot();
    let meeting = snapshot.meeting.unwrap();
    meeting.standings.iter().map(|s| s.driver).collect()
}

#[test]
fn laps_set_by_hand_alone_come_after_as_many_laps_driven_overall() {
    let mut setup = meeting(2, 2, rotation(), &[1, 2]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    setup.pass(1, 8_000);
    // Driver 1 on lane 0 completed no lap at any time.
    correct(&mut setup, 9_000, 0, CorrectionDto::AdjustLaps { laps: 2 });
    assert_eq!(overall_order(&setup), [2, 1]);
}

#[test]
fn laps_added_by_hand_come_after_as_many_laps_driven_overall() {
    let mut setup = meeting(2, 2, rotation(), &[1, 2]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 4_000);
    setup.pass(1, 8_000);
    // The sensor missed the second pass of driver 1 on lane 0.
    correct(&mut setup, 9_000, 0, CorrectionDto::AdjustLaps { laps: 1 });
    assert_eq!(overall_order(&setup), [2, 1]);
    // Begun by a version that took them as completed at the last
    // pass, it is replayed so.
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let mut after = meeting(2, 2, rotation(), &[1, 2]);
    after
        .session
        .offer_recovery(raced_by(&journal, 4), Some(9_000));
    after.session.recover().unwrap();
    assert_eq!(overall_order(&after), [1, 2]);
}

#[test]
fn laps_added_by_hand_come_after_as_many_laps_driven_in_a_race() {
    let new = || {
        Setup::with(
            vec![track_profile("a", 3)],
            vec![race_profile("r", RaceMode::Laps(3))],
        )
    };
    let order = |setup: &Setup| -> Vec<usize> {
        let snapshot = setup.session.snapshot();
        snapshot.standings.iter().map(|s| s.lane).collect()
    };
    let mut setup = new();
    setup.command_at(0, Command::Start).unwrap();
    for (lane, at) in [(0, 4_000), (1, 5_000), (0, 8_000), (1, 10_000), (1, 15_000)] {
        setup.pass(lane, at);
    }
    // The sensor missed the last pass on lane 0.
    correct(&mut setup, 16_000, 0, CorrectionDto::AdjustLaps { laps: 1 });
    assert_eq!(order(&setup), [1, 0, 2]);
    // Begun by a version that took them as completed at the last
    // pass, it is replayed so.
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let mut after = new();
    after
        .session
        .offer_recovery(raced_by(&journal, 4), Some(16_000));
    after.session.recover().unwrap();
    assert_eq!(order(&after), [0, 1, 2]);
}

#[test]
fn the_finish_screen_of_a_heat_follows_penalties_and_corrections() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_000);
    setup.pass(0, 3_500);
    assert_eq!(heat_podium_rows(&setup).unwrap(), [(2, 1), (1, 1)]);
    give(&mut setup, 4_000, 1, PenaltyDto::Time { time_ms: 1_000 });
    assert_eq!(heat_podium_rows(&setup).unwrap(), [(1, 1), (2, 1)]);
    correct(&mut setup, 4_500, 1, CorrectionDto::AdjustLaps { laps: 2 });
    assert_eq!(heat_podium_rows(&setup).unwrap(), [(2, 3), (1, 1)]);
    give(&mut setup, 5_000, 1, PenaltyDto::Disqualified);
    let podium = setup.session.snapshot().heat_podium.unwrap();
    assert!(podium.entries[1].disqualified);
    assert_eq!(podium.entries[1].lane, Some(1));
    // As the heat is saved.
    let (saved, _) = results(&mut setup);
    let lanes: Vec<_> = saved[0].entries.iter().map(|e| e.lane).collect();
    assert_eq!(lanes, [Some(1), Some(2)]);

    // After a crash it is there again.
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let mut after = meeting(2, 1, rotation(), &[1, 2, 3]);
    after.session.offer_recovery(journal, Some(5_000));
    after.session.recover().unwrap();
    assert_eq!(
        after.session.snapshot().heat_podium,
        setup.session.snapshot().heat_podium
    );
}

#[test]
fn the_finish_screen_of_a_heat_names_a_record_of_that_heat_only() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.session.set_track_record("a", Some(4_000));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_000);
    setup.pass(0, 3_500);
    let podium = setup.session.snapshot().heat_podium.unwrap();
    assert_eq!(podium.track_record.unwrap().time_ms, 3_000);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 13_500);
    setup.pass(1, 14_000);
    let podium = setup.session.snapshot().heat_podium.unwrap();
    assert!(podium.track_record.is_none());
}

/// The podium's rows as (position, lane, driver id, laps, time in ms,
/// best lap in ms).
type PodiumRow = (
    usize,
    Option<usize>,
    Option<i64>,
    usize,
    Option<u64>,
    Option<u64>,
);

fn podium_rows(podium: &PodiumDto) -> Vec<PodiumRow> {
    podium
        .entries
        .iter()
        .map(|e| {
            (
                e.position,
                e.lane,
                e.driver.as_ref().map(|d| d.id),
                e.laps,
                e.time_ms,
                e.best_lap_ms,
            )
        })
        .collect()
}

#[test]
fn a_race_shows_its_podium_once_it_is_over() {
    let mut setup = Setup::new(RaceMode::Laps(2));
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    assert!(setup.session.snapshot().podium.is_none());
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 4_500);
    setup.pass(1, 8_000);
    // Lane 1 is through, lane 0 still drives: no podium yet.
    assert!(setup.session.snapshot().podium.is_none());
    setup.pass(0, 9_500);

    let podium = setup.session.snapshot().podium.unwrap();
    assert_eq!(podium.ranking, PodiumRanking::Race);
    assert_eq!(
        podium_rows(&podium),
        [
            (1, Some(1), Some(2), 2, Some(8_000), Some(3_500)),
            (2, Some(0), Some(1), 2, Some(9_500), Some(4_000)),
        ]
    );
    assert_eq!(
        podium.entries[0].driver.as_ref().map(|d| d.name.as_str()),
        Some("Driver 1")
    );
    assert!(podium.track_record.is_none());

    // Back in setup it is gone.
    setup.command_at(10_000, Command::BackToSetup).unwrap();
    assert!(setup.session.snapshot().podium.is_none());
}

#[test]
fn a_race_ended_by_race_control_shows_its_podium() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(0, 8_000);
    setup.command_at(9_000, Command::End).unwrap();
    let podium = setup.session.snapshot().podium.unwrap();
    // The empty lane drove nothing and has no driver: not classified.
    assert_eq!(
        podium_rows(&podium),
        [(1, Some(0), None, 2, Some(8_000), Some(4_000))]
    );
}

#[test]
fn the_podium_names_the_melody_of_each_driver_or_team() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    let mut solo = driver(1);
    if let Some(driver) = &mut solo.driver {
        driver.melody = Some("/api/drivers/2/melody?v=1".into());
    }
    let mut crew = team(0);
    if let Some(team) = &mut crew.team {
        team.melody = Some("/api/teams/1/melody?v=1".into());
    }
    // The starting driver's own melody is not the team's.
    if let Some(driver) = &mut crew.driver {
        driver.melody = Some("/api/drivers/1/melody?v=1".into());
    }
    setup.session.set_lane_entries(vec![crew, solo]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 5_000);
    setup.command_at(9_000, Command::End).unwrap();
    let podium = setup.session.snapshot().podium.unwrap();
    let melodies: Vec<_> = podium
        .entries
        .iter()
        .map(|entry| entry.melody.as_deref())
        .collect();
    assert_eq!(
        melodies,
        [
            Some("/api/teams/1/melody?v=1"),
            Some("/api/drivers/2/melody?v=1")
        ]
    );
}

#[test]
fn practice_has_no_podium() {
    let mut setup = Setup::new(RaceMode::Laps(2));
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.command_at(5_000, Command::End).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert!(setup.session.snapshot().podium.is_none());
}

#[test]
fn a_qualifying_over_shows_its_pole() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 5_000);
    setup.pass(1, 4_000);
    assert!(setup.session.snapshot().podium.is_none());
    setup.command_at(6_000, Command::End).unwrap();

    let podium = setup.session.snapshot().podium.unwrap();
    assert_eq!(podium.ranking, PodiumRanking::Qualifying);
    let rows: Vec<_> = podium_rows(&podium)
        .into_iter()
        .map(|(position, lane, driver, _, _, best)| (position, lane, driver, best))
        .collect();
    assert_eq!(
        rows,
        [
            (1, Some(1), Some(2), Some(4_000)),
            (2, Some(0), Some(1), Some(5_000))
        ]
    );
}

#[test]
fn a_race_in_heats_shows_its_overall_podium_only_at_the_end() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.session.set_track_record("a", Some(4_000));
    setup.command_at(0, Command::Start).unwrap();
    // Driver 2 on lane 1 beats the track record with 3.000.
    setup.pass(1, 3_000);
    setup.pass(0, 3_500);
    // Between heats: none.
    assert!(setup.session.snapshot().podium.is_none());
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 13_000);
    setup.pass(1, 14_000);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 23_000);
    setup.pass(1, 24_000);

    let podium = setup.session.snapshot().podium.unwrap();
    assert_eq!(podium.ranking, PodiumRanking::Race);
    // Driver 2 wins overall (as in
    // `the_end_of_the_last_heat_names_the_overall_winner`); the overall
    // result has no lanes.
    let first = &podium.entries[0];
    assert_eq!((first.position, first.lane), (1, None));
    assert_eq!(first.driver.as_ref().map(|d| d.id), Some(2));
    assert_eq!(podium.entries.len(), 3);
    let record = podium.track_record.unwrap();
    assert_eq!((record.time_ms, record.previous_ms), (3_000, 4_000));
    assert_eq!(record.lane, None);
    assert_eq!(record.driver.map(|d| d.id), Some(2));
}

#[test]
fn the_podium_names_a_track_record_of_the_run() {
    let mut setup = Setup::new(RaceMode::Laps(2));
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.set_track_record("a", Some(4_000));
    setup.command_at(0, Command::Start).unwrap();
    // Lane 1 beats 4.000 with 3.900, then lane 0 with 3.800.
    setup.pass(1, 3_900);
    setup.pass(0, 3_800);
    setup.pass(1, 8_000);
    setup.pass(0, 8_500);
    let podium = setup.session.snapshot().podium.unwrap();
    let record = podium.track_record.unwrap();
    assert_eq!((record.time_ms, record.previous_ms), (3_800, 4_000));
    assert_eq!(record.lane, Some(0));
    assert_eq!(record.driver.map(|d| d.id), Some(1));
    // Saving the result leaves it on show.
    results(&mut setup);
    assert!(
        setup
            .session
            .snapshot()
            .podium
            .unwrap()
            .track_record
            .is_some()
    );
}

#[test]
fn a_track_record_of_a_heat_thrown_away_is_none() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2]);
    setup.session.set_track_record("a", Some(3_000));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 2_000);
    setup.command_at(2_100, Command::DiscardHeat).unwrap();
    for start in [10_000, 20_000] {
        setup.command_at(start, Command::Start).unwrap();
        setup.pass(0, start + 4_000);
        setup.pass(1, start + 5_000);
    }
    assert_eq!(setup.session.snapshot().podium.unwrap().track_record, None);
}

#[test]
fn a_race_in_heats_shows_the_heat_under_way_on_track_lanes() {
    let mut setup = meeting(2, 2, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    let (_, result) = setup.session.run_result().unwrap();
    assert_eq!(result.kind, slotpilot_store::ResultKind::Heat);
    assert_eq!(result.heat.map(|h| h.number), Some(1));
    let lane = result.entries.iter().find(|e| e.lap_times_s == [4.0]);
    assert_eq!(lane.and_then(|e| e.lane), Some(2));
    setup.pass(0, 4_500);
    setup.pass(1, 8_000);
    setup.pass(0, 9_000);
    // Between heats: the heat just driven.
    let (_, result) = setup.session.run_result().unwrap();
    assert_eq!(result.heat.map(|h| h.number), Some(1));
    assert!(
        event_kinds(&result).contains(&(ResultEventKind::Finished, 2, Some(2))),
        "{:?}",
        result.events
    );
}
