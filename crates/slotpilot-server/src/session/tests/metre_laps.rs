//! Tests of time races that end with the metre lap: the power goes off
//! when the time runs out, and race control enters how far each car got.

use super::*;
use slotpilot_core::TimeEnd;

/// A time race of `seconds` on two lanes, both with a driver, that ends
/// with the metre lap.
fn metre_race(seconds: u64) -> Setup {
    let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(seconds)));
    profile.rules.time_end = TimeEnd::MetreLap;
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup
}

/// Two laps on each lane of a race started at 0, lane 0 ahead, then the
/// time of 10 s runs out.
fn to_time_up(setup: &mut Setup) {
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    setup.pass(0, 6_000);
    setup.pass(1, 6_500);
    tick_at(setup, 10_001);
}

/// A race in heats of 10 s each for drivers 1 and 2 on two lanes, which
/// end with the metre lap: each drives each lane once.
fn metre_heats() -> Setup {
    let mut setup = meeting(2, 1, rotation(), &[1, 2]);
    let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(10)));
    profile.meeting = Some(rotation());
    profile.rules.time_end = TimeEnd::MetreLap;
    setup
        .session
        .set_profiles(vec![track_profile("a", 2)], vec![profile])
        .unwrap();
    setup
}

/// The lanes of the standings in their order, with laps and metre laps.
fn standings(setup: &Setup) -> Vec<(usize, usize, Option<u32>)> {
    setup
        .session
        .snapshot()
        .standings
        .iter()
        .map(|s| (s.lane, s.laps, s.metre_lap))
        .collect()
}

#[test]
fn the_time_running_out_switches_the_power_off_until_the_metre_laps_are_entered() {
    let mut setup = metre_race(10);
    to_time_up(&mut setup);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::MetreLaps);
    assert!(!snapshot.track_power);
    assert_eq!(snapshot.elapsed_ms, 10_000);
    assert!(!snapshot.race_clock_running);
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::TimeUp)
    );
    // A pass once the cars rolled out no longer counts.
    setup.pass(0, 13_001);
    assert_eq!(standings(&setup), [(0, 2, None), (1, 2, None)]);
    // Nothing goes on meanwhile but the entry, an end or a discard.
    assert!(setup.command_at(14_000, Command::Pause).is_err());
    assert!(setup.command_at(14_000, Command::Resume).is_err());
    assert!(results(&mut setup).0.is_empty());

    setup.at(15_000);
    setup
        .session
        .enter_metre_laps(&[Some(5), Some(40)])
        .unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    // On the same laps the longer metre lap wins, though lane 0 got there
    // first.
    assert_eq!(standings(&setup), [(1, 2, Some(40)), (0, 2, Some(5))]);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::RaceOver { winner: Some(1) }]
    );
    let podium = snapshot.podium.unwrap();
    assert_eq!(
        podium
            .entries
            .iter()
            .map(|e| (e.lane, e.metre_lap))
            .collect::<Vec<_>>(),
        [(Some(1), Some(40)), (Some(0), Some(5))]
    );
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(
        saved[0]
            .entries
            .iter()
            .map(|e| (e.lane, e.laps, e.metre_lap))
            .collect::<Vec<_>>(),
        [(Some(2), 2, Some(40)), (Some(1), 2, Some(5))]
    );
    // Entered once: the result stands.
    assert!(
        setup
            .session
            .enter_metre_laps(&[Some(50), Some(0)])
            .is_err()
    );
}

#[test]
fn metre_laps_wait_for_the_time_of_a_race_ending_with_them() {
    let mut setup = metre_race(10);
    setup.command_at(0, Command::Start).unwrap();
    setup.at(5_000);
    assert_eq!(
        setup.session.enter_metre_laps(&[Some(1), Some(1)]),
        Err(SessionError::NotAllowed)
    );
    // More lanes than the track has.
    tick_at(&mut setup, 10_001);
    assert_eq!(
        setup.session.enter_metre_laps(&[Some(1), Some(1), Some(1)]),
        Err(SessionError::Invalid)
    );

    // A race finishing the lap never waits for them.
    let mut setup = Setup::new(RaceMode::Time(Duration::from_secs(10)));
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    tick_at(&mut setup, 10_001);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(
        setup.session.enter_metre_laps(&[Some(1), Some(1)]),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn a_race_ended_while_its_metre_laps_are_entered_stands_without_them() {
    let mut setup = metre_race(10);
    to_time_up(&mut setup);
    setup.command_at(11_000, Command::End).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert_eq!(standings(&setup), [(0, 2, None), (1, 2, None)]);
    let (saved, _) = results(&mut setup);
    assert!(saved[0].entries.iter().all(|e| e.metre_lap.is_none()));
}

#[test]
fn the_metre_laps_are_entered_as_a_command_of_race_control() {
    let mut setup = metre_race(10);
    to_time_up(&mut setup);
    setup.session.take_commands();
    setup.at(12_000);
    let by = CommandGiver {
        name: "Rita".into(),
        token: false,
    };
    setup
        .session
        .given_by(Some(by), CommandAction::EnterMetreLaps, |session| {
            session.enter_metre_laps(&[Some(5), Some(40)])
        })
        .unwrap();
    let commands = setup.session.take_commands();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].action, CommandAction::EnterMetreLaps);
    assert_eq!(
        commands[0].by.as_ref().map(|by| by.name.as_str()),
        Some("Rita")
    );
}

/// The overall standings: driver, laps and metre laps.
fn overall(setup: &Setup) -> Vec<(i64, usize, Option<u64>)> {
    let meeting = setup.session.snapshot().meeting.unwrap();
    let standings = meeting.standings.iter();
    standings
        .map(|s| (s.driver, s.laps, s.metre_laps))
        .collect()
}

#[test]
fn only_the_last_heat_waits_for_the_metre_laps_and_they_alone_count() {
    let mut setup = metre_heats();
    // Heat 1: driver 1 on lane 0, driver 2 on lane 1.
    to_time_up(&mut setup);
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);
    assert!(!power(&setup));
    setup.take_result_changes_and_announcements();
    tick_at(&mut setup, 13_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);
    // Both have a heat to come: once the cars rolled out, it is over.
    tick_at(&mut setup, 13_001);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    // The power is back on between the heats.
    assert!(snapshot.track_power);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::HeatOver { heat: 1 }]
    );
    let metre_laps = |saved: &RaceResult| {
        let entries = saved.entries.iter();
        entries
            .map(|e| (e.driver.as_ref().unwrap().id, e.metre_lap))
            .collect::<Vec<_>>()
    };
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(metre_laps(&saved[0]), [(1, None), (2, None)]);
    // Nobody finished, and nobody was to.
    assert!(saved[0].metre_lap_end);
    // Heat 2: driver 2 on lane 0, driver 1 on lane 1, again two laps each.
    to_time_up_from(&mut setup, 20_000);
    tick_at(&mut setup, 60_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);
    setup
        .session
        .enter_metre_laps(&[Some(25), Some(4)])
        .unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert_eq!(overall(&setup), [(2, 4, Some(25)), (1, 4, Some(4))]);
    let (saved, _) = results(&mut setup);
    let of = |kind| saved.iter().find(|result| result.kind == kind).unwrap();
    for kind in [ResultKind::Heat, ResultKind::Meeting] {
        assert!(of(kind).metre_lap_end);
        assert_eq!(metre_laps(of(kind)), [(2, Some(25)), (1, Some(4))]);
    }
}

#[test]
fn metre_laps_entered_where_nobody_owes_one_only_say_where_the_cars_go_on() {
    let mut setup = metre_heats();
    to_time_up(&mut setup);
    setup.at(11_000);
    setup.session.enter_metre_laps(&[Some(30), None]).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    assert_eq!(overall(&setup), [(1, 2, None), (2, 2, None)]);
    let Some(Heat::Meeting { meeting, .. }) = &setup.session.heat else {
        panic!("a race in heats");
    };
    assert_eq!(meeting.start_position(1, 1), Some(30));
    // Left empty.
    assert_eq!(meeting.start_position(1, 0), None);
    assert!(meeting.starts_within_lap(1, 0));
}

#[test]
fn a_heat_waiting_for_nobody_is_over_before_whatever_comes_next() {
    // No tick came since the time ran out: the start is that of heat 2.
    let mut setup = metre_heats();
    to_time_up(&mut setup);
    setup.take_result_changes_and_announcements();
    setup.command_at(20_000, Command::Start).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.meeting.unwrap().current_heat, Some(1));
    let said = setup.session.take_announcements();
    assert!(said.contains(&AnnouncementDto::HeatOver { heat: 1 }));
    assert_eq!(results(&mut setup).0.len(), 1);

    // A pass far too late ends it as well.
    let mut setup = metre_heats();
    to_time_up(&mut setup);
    setup.take_result_changes_and_announcements();
    setup.pass(0, 13_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    let said = setup.session.take_announcements();
    assert_eq!(said, [AnnouncementDto::HeatOver { heat: 1 }]);
    assert_eq!(overall(&setup), [(1, 2, None), (2, 2, None)]);
}

#[test]
fn a_short_lap_carried_into_a_heat_is_nowhere_a_best_lap() {
    let mut setup = metre_heats();
    // Laps of 3 s for driver 1, who goes on on lane 1.
    to_time_up(&mut setup);
    tick_at(&mut setup, 13_001);
    setup.session.take_result_changes();
    setup.command_at(20_000, Command::Start).unwrap();
    setup.session.take_announcements();
    // A second to the line, and one of 3.5 s for driver 2.
    setup.pass(1, 21_000);
    setup.pass(0, 21_500);
    let said = setup.session.take_announcements();
    assert!(
        !said.iter().any(|event| matches!(
            event,
            AnnouncementDto::LapCompleted { .. }
                | AnnouncementDto::PersonalBest { .. }
                | AnnouncementDto::FastestLap { .. }
        )),
        "{said:?}"
    );
    let snapshot = setup.session.snapshot();
    let shown = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
    assert_eq!((shown.laps, shown.timed_laps), (1, 1));
    assert_eq!((shown.last_lap_ms, shown.best_lap_ms), (None, None));
    assert_eq!(shown.best_lap_number, None);
    assert_eq!(shown.laps_off_pace, [1]);
    setup.pass(1, 25_200);
    let snapshot = setup.session.snapshot();
    let shown = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
    assert_eq!(shown.best_lap_ms, Some(4_200));
    assert_eq!(shown.best_lap_number, Some(2));
    assert_eq!(shown.previous_best_lap_ms, None);
    tick_at(&mut setup, 30_001);
    setup.session.enter_metre_laps(&[Some(1), Some(2)]).unwrap();
    let (saved, _) = results(&mut setup);
    for result in &saved {
        let of_driver = |id| {
            let mut entries = result.entries.iter();
            entries
                .find(|e| e.driver.as_ref().unwrap().id == id)
                .unwrap()
        };
        let best = match result.kind {
            ResultKind::Meeting => (3.0, Some(3.0)),
            _ => (4.2, None),
        };
        assert_eq!(of_driver(1).best_lap_s, Some(best.0));
        assert_eq!(of_driver(2).best_lap_s, best.1);
        assert!(of_driver(1).reaction_s.is_none());
        if result.kind == ResultKind::Heat {
            assert_eq!(of_driver(1).laps_off_pace, [1]);
            let timed: Vec<_> = of_driver(1).timed_laps.iter().map(|l| l.off_pace).collect();
            assert_eq!(timed, [true, false]);
            // Driver 2 went on within a lap too.
            assert_eq!(of_driver(2).laps_off_pace, [1]);
        }
    }
    assert_eq!(saved.len(), 2);
}

#[test]
fn a_heat_of_before_adds_its_metre_laps_up_and_begins_at_the_line() {
    let mut setup = metre_heats();
    let mut journal = Vec::new();
    to_time_up(&mut setup);
    setup.at(11_000);
    setup
        .session
        .enter_metre_laps(&[Some(30), Some(10)])
        .unwrap();
    setup.command_at(20_000, Command::Start).unwrap();
    // Too soon for a lap by the rules before.
    setup.pass(1, 20_003);
    setup.pass(0, 23_000);
    setup.pass(1, 23_500);
    setup.pass(0, 26_000);
    setup.pass(1, 26_500);
    tick_at(&mut setup, 30_001);
    journal_of(&mut setup, &mut journal);
    assert_eq!(overall(&setup), [(1, 5, None), (2, 4, None)]);

    let recovered = |version| {
        let mut after = metre_heats();
        after
            .session
            .offer_recovery(raced_by(&journal, version), Some(31_000));
        after.session.recover().unwrap();
        assert_eq!(after.session.snapshot().state, RaceStatus::MetreLaps);
        after
            .session
            .enter_metre_laps(&[Some(25), Some(4)])
            .unwrap();
        overall(&after)
    };
    assert_eq!(recovered(10), [(1, 5, Some(4)), (2, 4, Some(25))]);
    // Driver 1: 30 + 4, driver 2: 10 + 25.
    assert_eq!(recovered(9), [(2, 4, Some(35)), (1, 4, Some(34))]);

    // Its heats wait for their metre laps however long it takes.
    let first: Vec<_> = journal
        .iter()
        .take_while(|entry| !matches!(entry, JournalEntry::MetreLaps { .. }))
        .cloned()
        .collect();
    let mut after = metre_heats();
    after
        .session
        .offer_recovery(raced_by(&first, 9), Some(10_500));
    after.session.recover().unwrap();
    tick_at(&mut after, 60_000);
    assert_eq!(after.session.snapshot().state, RaceStatus::MetreLaps);
}

#[test]
fn a_heat_that_ended_by_itself_replays_the_same_after_a_crash() {
    let mut setup = metre_heats();
    let mut journal = Vec::new();
    to_time_up(&mut setup);
    tick_at(&mut setup, 13_050);
    // Reported too late: it counts for nothing, and neither after a crash.
    setup.pass(1, 9_990);
    assert_eq!(overall(&setup), [(1, 2, None), (2, 2, None)]);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    // In the middle of heat 2, with the lap driver 1 carried done.
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(1, 20_800);
    journal_of(&mut setup, &mut journal);
    let ended = journal
        .iter()
        .filter(|entry| matches!(entry, JournalEntry::HeatRolledOut { at_ms: 13_050 }));
    assert_eq!(ended.count(), 1);

    let mut after = metre_heats();
    after.session.offer_recovery(journal, Some(21_000));
    after.session.recover().unwrap();
    assert!(results(&mut after).0.is_empty());
    assert_eq!(after.session.snapshot().state, RaceStatus::Paused);
    assert_eq!(overall(&after), overall(&setup));
    assert_eq!(standings(&after), standings(&setup));
    // Driver 2 still has their lap to complete, after the pause as before.
    after.command_at(100, Command::Resume).unwrap();
    after.pass(0, 800);
    assert_eq!(standings(&after), [(1, 1, None), (0, 1, None)]);
}

#[test]
fn a_heat_thrown_away_is_driven_again_from_where_the_cars_stood() {
    let mut setup = metre_heats();
    to_time_up(&mut setup);
    tick_at(&mut setup, 13_001);
    for start in [20_000, 40_000] {
        setup.command_at(start, Command::Start).unwrap();
        setup.pass(1, start + 500);
        assert_eq!(standings(&setup)[0], (1, 1, None));
        if start == 20_000 {
            setup
                .command_at(start + 5_000, Command::DiscardHeat)
                .unwrap();
            assert_eq!(overall(&setup), [(1, 2, None), (2, 2, None)]);
        }
    }
}

/// [`to_time_up`] for a heat started at `start`.
fn to_time_up_from(setup: &mut Setup, start: u64) {
    setup.command_at(start, Command::Start).unwrap();
    setup.pass(0, start + 3_000);
    setup.pass(1, start + 3_500);
    setup.pass(0, start + 6_000);
    setup.pass(1, start + 6_500);
    tick_at(setup, start + 10_001);
}

#[test]
fn a_crash_while_the_metre_laps_are_entered_continues_with_the_entry() {
    let mut before = metre_race(10);
    let mut journal = Vec::new();
    to_time_up(&mut before);
    before.take_result_changes_and_announcements();
    journal_of(&mut before, &mut journal);

    let mut after = metre_race(10);
    after.session.offer_recovery(journal, Some(10_500));
    after.session.recover().unwrap();
    assert_eq!(after.session.snapshot().state, RaceStatus::MetreLaps);
    assert!(!power(&after));
    let mut more = Vec::new();
    journal_of(&mut after, &mut more);
    assert!(more.is_empty(), "no pause: {more:?}");
    after
        .session
        .enter_metre_laps(&[Some(5), Some(40)])
        .unwrap();
    assert_eq!(standings(&after), [(1, 2, Some(40)), (0, 2, Some(5))]);
}

#[test]
fn metre_laps_entered_before_a_crash_are_entered_again() {
    let mut setup = metre_heats();
    let mut journal = Vec::new();
    to_time_up(&mut setup);
    setup.at(11_000);
    setup
        .session
        .enter_metre_laps(&[Some(30), Some(10)])
        .unwrap();
    assert_eq!(results(&mut setup).0.len(), 1);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 23_000);
    journal_of(&mut setup, &mut journal);
    assert!(journal.iter().any(|entry| matches!(
        entry,
        JournalEntry::MetreLaps { marks, at_ms: 11_000, .. } if marks == &[Some(30), Some(10)]
    )));

    let mut after = metre_heats();
    after.session.offer_recovery(journal, Some(23_500));
    after.session.recover().unwrap();
    // Nothing to save again: the heat was saved before the crash, as it is
    // rebuilt.
    assert!(results(&mut after).0.is_empty());
    // Driver 2 is a lap ahead in heat 2.
    assert_eq!(overall(&after), [(2, 3, None), (1, 2, None)]);
    let Some(Heat::Meeting { meeting, .. }) = &after.session.heat else {
        panic!("a race in heats");
    };
    assert_eq!(meeting.start_position(1, 0), Some(10));
    assert_eq!(meeting.start_position(1, 1), Some(30));
}

/// A race of 10 s ending with the metre lap on a track with timing points
/// and speed traps, with a lap on each lane and a stop-and-go for lane 0.
fn timed_metre_race() -> Setup {
    let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(10)));
    profile.rules.time_end = TimeEnd::MetreLap;
    profile.rules.stop_and_go.stand = Duration::from_secs(1);
    let mut setup = Setup::with(vec![timed_track()], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 2_000);
    setup.leave(0, 2_010);
    setup.pass(1, 2_500);
    give(&mut setup, 3_000, 0, PenaltyDto::StopAndGo);
    setup
}

/// What the track reports of the last seconds before the time runs out.
fn last_seconds(setup: &mut Setup) {
    setup.sector(0, 1, 3_500);
    setup.trap(0, 125, 4_000);
    setup.sector(0, 2, 5_000);
    setup.pass(0, 6_200);
    setup.leave(0, 7_700);
    setup.pass(1, 9_990);
}

/// What is driven in the run as its result has it: the entries, and the
/// events the track made that count.
fn driven(setup: &Setup) -> (String, Vec<String>) {
    use ResultEventKind as K;
    let (_, result) = setup.session.run_result().unwrap();
    let events = result
        .events
        .iter()
        // A pass after the end is logged on the lap known by then.
        .filter(|event| event.pass != Some(PassStatus::Over))
        .filter(|event| {
            matches!(
                event.kind,
                K::Pass
                    | K::Sector
                    | K::SectorTime
                    | K::Speed
                    | K::PitStop
                    | K::StopAndGoServed
                    | K::StopAndGoReplaced
            )
        })
        .map(|event| format!("{event:?}"))
        .collect();
    (format!("{:?}", result.entries), events)
}

#[test]
fn what_was_driven_before_the_time_ran_out_counts_also_when_reported_after_it() {
    let mut on_time = timed_metre_race();
    last_seconds(&mut on_time);
    tick_at(&mut on_time, 10_001);

    let mut late = timed_metre_race();
    let mut journal = Vec::new();
    tick_at(&mut late, 10_001);
    assert_eq!(late.session.snapshot().state, RaceStatus::MetreLaps);
    // Something from after the end first: the replay of the journal then
    // finds the time up before what is reported late, as the race did.
    late.sector(1, 1, 10_100);
    late.pass(1, 13_200);
    on_time.sector(1, 1, 10_100);
    on_time.pass(1, 13_200);
    late.session.take_announcements();
    last_seconds(&mut late);
    late.at(11_000);
    assert_eq!(late.session.snapshot().state, RaceStatus::MetreLaps);
    assert!(!power(&late));
    assert_eq!(late.session.snapshot().elapsed_ms, 10_000);
    assert_eq!(standings(&late), [(0, 2, None), (1, 2, None)]);
    let said = late.session.take_announcements();
    assert!(said.contains(&AnnouncementDto::StopAndGoServed { lane: 0 }));
    assert!(said.contains(&AnnouncementDto::LapCompleted {
        lane: 1,
        lap: 2,
        time_ms: 7_490
    }));
    assert_eq!(driven(&late), driven(&on_time));
    let (_, result) = late.session.run_result().unwrap();
    let pass = result
        .events
        .iter()
        .find(|e| e.lane == Some(2) && e.lap == 2 && e.kind == ResultEventKind::Pass)
        .unwrap();
    assert_eq!((pass.at_s, pass.pass), (9.99, Some(PassStatus::Lap)));

    // A crash before the metre laps are entered loses nothing of it.
    journal_of(&mut late, &mut journal);
    let mut after = Setup::with(
        vec![timed_track()],
        vec![race_profile("r", RaceMode::Laps(5))],
    );
    after.session.offer_recovery(journal, Some(11_000));
    after.session.recover().unwrap();
    assert_eq!(after.session.snapshot().state, RaceStatus::MetreLaps);
    assert_eq!(driven(&after), driven(&late));

    for setup in [&mut late, &mut after] {
        setup
            .session
            .enter_metre_laps(&[Some(5), Some(40)])
            .unwrap();
        assert_eq!(standings(setup), [(1, 2, Some(40)), (0, 2, Some(5))]);
        // Now nothing counts any more.
        setup.pass(1, 9_999);
        assert_eq!(standings(setup), [(1, 2, Some(40)), (0, 2, Some(5))]);
    }
}

#[test]
fn a_heat_takes_a_lap_reported_after_its_time_ran_out() {
    let mut setup = metre_heats();
    let mut journal = Vec::new();
    to_time_up(&mut setup);
    setup.pass(1, 9_990);
    assert_eq!(standings(&setup), [(1, 3, None), (0, 2, None)]);
    setup.at(11_000);
    setup
        .session
        .enter_metre_laps(&[Some(30), Some(10)])
        .unwrap();
    // Between the heats it belongs to none.
    setup.pass(0, 9_995);
    let (saved, _) = results(&mut setup);
    let laps = |result: &RaceResult| {
        let entries = result.entries.iter();
        entries.map(|e| (e.lane, e.laps)).collect::<Vec<_>>()
    };
    assert_eq!(laps(&saved[0]), [(Some(2), 3), (Some(1), 2)]);
    journal_of(&mut setup, &mut journal);
    let mut after = metre_heats();
    after.session.offer_recovery(journal, Some(12_000));
    after.session.recover().unwrap();
    let overall = |setup: &Setup| {
        let meeting = setup.session.snapshot().meeting.unwrap();
        let standings = meeting.standings.iter();
        standings.map(|s| (s.driver, s.laps)).collect::<Vec<_>>()
    };
    assert_eq!(overall(&after), [(2, 3), (1, 2)]);
    assert_eq!(overall(&after), overall(&setup));
}

#[test]
fn a_car_rolling_over_the_line_after_the_time_completes_a_lap_that_is_no_best_lap() {
    let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(10)));
    profile.rules.time_end = TimeEnd::MetreLap;
    let mut setup = Setup::with(vec![timed_track()], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.leave(0, 4_010);
    setup.pass(1, 4_500);
    setup.sector(0, 1, 5_000);
    setup.sector(0, 2, 7_000);
    setup.pass(1, 8_600);
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let mut late = journal.clone();
    tick_at(&mut setup, 10_001);
    setup.take_result_changes_and_announcements();
    // Faster than its lap before.
    setup.pass(0, 10_900);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::MetreLaps);
    assert_eq!(snapshot.elapsed_ms, 10_000);
    assert!(!snapshot.track_power);
    let shown = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
    assert_eq!(shown.laps, 2);
    assert_eq!(shown.last_lap_ms, Some(4_000));
    assert_eq!(shown.best_lap_ms, Some(4_000));
    assert_eq!(shown.best_lap_number, Some(1));
    assert_eq!(shown.previous_best_lap_ms, None);
    assert_eq!(shown.timed_laps, 2);
    assert_eq!(shown.pit_stops, 0);
    // No best lap, no sector and no stop where the car stands.
    let said = setup.session.take_announcements();
    assert_eq!(said, [], "still behind lane 1");
    tick_at(&mut setup, 13_500);
    setup.leave(0, 14_000);
    setup.session.enter_metre_laps(&[Some(7), Some(7)]).unwrap();
    let (saved, _) = results(&mut setup);
    let entry = saved[0].entries.iter().find(|e| e.lane == Some(1)).unwrap();
    assert_eq!((entry.laps, entry.metre_lap), (2, Some(7)));
    assert_eq!(entry.best_lap_s, Some(4.0));
    assert_eq!(entry.time_s, Some(10.9));
    assert_eq!(entry.lap_times_s, [4.0, 6.9]);
    assert_eq!(entry.laps_off_pace, [2]);
    assert!(entry.timed_laps[1].off_pace);
    assert!(entry.pit_stops.is_empty());
    // Its sectors under power are timed, the one it rolled through is not.
    let timing = entry.lap_timing.iter().find(|lap| lap.lap == 2).unwrap();
    let driven: Vec<f64> = timing.sectors_s.iter().copied().flatten().collect();
    assert_eq!(driven, [1.0, 2.0]);

    // After a crash the lap is still there, also when the journal finds no
    // tick between.
    let mut more = Vec::new();
    journal_of(&mut setup, &mut more);
    let pass = more
        .iter()
        .find(|entry| matches!(entry, JournalEntry::Pass { at_ms: 10_900, .. }));
    late.push(pass.unwrap().clone());
    let mut after = metre_race(10);
    after.session.offer_recovery(late.clone(), Some(11_000));
    after.session.recover().unwrap();
    assert_eq!(after.session.snapshot().state, RaceStatus::MetreLaps);
    assert_eq!(after.laps(), [(1, 2), (0, 2)]);

    // A race begun by the rules before replays without it.
    let mut before = metre_race(10);
    before
        .session
        .offer_recovery(raced_by(&late, 8), Some(11_000));
    before.session.recover().unwrap();
    assert_eq!(before.session.snapshot().state, RaceStatus::MetreLaps);
    assert_eq!(before.laps(), [(1, 2), (0, 1)]);
}

#[test]
fn a_heat_begun_by_the_rules_before_replays_without_the_lap_rolling_out() {
    let mut setup = metre_heats();
    let mut journal = Vec::new();
    to_time_up(&mut setup);
    setup.pass(1, 10_500);
    assert_eq!(standings(&setup), [(1, 3, None), (0, 2, None)]);
    journal_of(&mut setup, &mut journal);
    for (version, laps) in [(9, 3), (8, 2)] {
        let mut after = metre_heats();
        after
            .session
            .offer_recovery(raced_by(&journal, version), Some(11_000));
        after.session.recover().unwrap();
        assert!(standings(&after).contains(&(1, laps, None)), "{version}");
    }
}

/// `metre_race` on a track with `per_lap` marks a lap.
fn marked_race(per_lap: Option<u32>) -> Setup {
    let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(10)));
    profile.rules.time_end = TimeEnd::MetreLap;
    let mut track = track_profile("a", 2);
    track.marks_per_lap = per_lap;
    let mut setup = metre_race(10);
    setup
        .session
        .set_profiles(vec![track], vec![profile])
        .unwrap();
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup
}

#[test]
fn a_mark_the_track_does_not_have_is_refused_and_the_entry_waits_on() {
    let mut setup = marked_race(Some(120));
    to_time_up(&mut setup);
    assert_eq!(setup.session.snapshot().track.marks_per_lap, Some(120));
    setup.at(12_000);
    for marks in [[Some(120), None], [Some(0), Some(4_700)]] {
        assert_eq!(
            setup.session.enter_metre_laps(&marks),
            Err(SessionError::MarkTooLarge)
        );
    }
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);
    // The largest mark is one less than there are, and marks rank after the
    // laps, never as a part of one.
    setup
        .session
        .enter_metre_laps(&[Some(119), Some(0)])
        .unwrap();
    assert_eq!(standings(&setup), [(0, 2, Some(119)), (1, 2, Some(0))]);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved[0].marks_per_lap, Some(120));
}

#[test]
fn any_mark_may_be_entered_where_the_track_profile_does_not_say_how_many_there_are() {
    let mut setup = marked_race(None);
    to_time_up(&mut setup);
    setup.at(12_000);
    setup
        .session
        .enter_metre_laps(&[Some(4_700), Some(0)])
        .unwrap();
    assert_eq!(standings(&setup), [(0, 2, Some(4_700)), (1, 2, Some(0))]);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved[0].marks_per_lap, None);
}

#[test]
fn a_result_without_metre_laps_does_not_name_the_marks_per_lap() {
    let mut setup = marked_race(Some(120));
    to_time_up(&mut setup);
    setup.command_at(11_000, Command::End).unwrap();
    let (saved, _) = results(&mut setup);
    assert_eq!(saved[0].marks_per_lap, None);
}

/// A race in heats of 10 s each in `format` for `drivers` on two lanes,
/// which end with the metre lap, on a track with 100 marks a lap.
fn metre_format(format: MeetingFormat, drivers: &[i64]) -> Setup {
    let mut setup = meeting(2, 1, format, drivers);
    let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(10)));
    profile.meeting = Some(format);
    profile.rules.time_end = TimeEnd::MetreLap;
    let mut track = track_profile("a", 2);
    track.marks_per_lap = Some(100);
    setup
        .session
        .set_profiles(vec![track], vec![profile])
        .unwrap();
    setup
}

/// The seats of heat `heat` by lane: the driver, what is entered for them
/// after it, the position noted, whether the car starts within a lap, and
/// where.
type SeatShown = (i64, Option<SeatMetreLap>, Option<u32>, bool, Option<u32>);

fn seats(setup: &Setup, heat: usize) -> Vec<SeatShown> {
    let meeting = setup.session.snapshot().meeting.unwrap();
    let mut seats = meeting.heats[heat].seats.clone();
    seats.sort_by_key(|seat| seat.lane);
    let shown = seats.iter().map(|s| {
        (
            s.driver,
            s.metre_lap,
            s.position,
            s.starts_within_lap,
            s.start_position,
        )
    });
    shown.collect()
}

/// Who has no metre lap yet: the driver, the last position and whether it
/// is outdated.
fn open(setup: &Setup) -> Vec<(i64, Option<u32>, bool)> {
    let meeting = setup.session.snapshot().meeting.unwrap();
    let open = meeting.open_metre_laps.iter();
    open.map(|o| (o.driver, o.position, o.outdated)).collect()
}

fn note(setup: &mut Setup, heat: usize, marks: &[Option<u32>]) -> Result<(), SessionError> {
    setup.session.note_positions(heat, marks)
}

fn marks(driver: i64, marks: u32) -> DriverMetreLapDto {
    DriverMetreLapDto {
        driver: Some(driver),
        lane: None,
        marks,
    }
}

/// The metre lap of `lane`, for the end of a race of one run.
fn on_lane(lane: usize, marks: u32) -> DriverMetreLapDto {
    DriverMetreLapDto {
        driver: None,
        lane: Some(lane),
        marks,
    }
}

/// A session that takes `journal` up at `clock` after a crash.
fn recovered(mut after: Setup, journal: &[JournalEntry], clock: u64) -> Setup {
    after.session.offer_recovery(journal.to_vec(), Some(clock));
    after.session.recover().unwrap();
    after
}

const OWED: Option<SeatMetreLap> = Some(SeatMetreLap::Owed);
const POSITION: Option<SeatMetreLap> = Some(SeatMetreLap::Position);

#[test]
fn positions_are_noted_between_the_heats_and_shown_where_the_cars_go_on() {
    let mut setup = metre_format(rotation(), &[1, 2]);
    // Before the start nothing is entered for anybody.
    assert_eq!(seats(&setup, 0)[0], (1, None, None, false, None));
    assert_eq!(open(&setup), []);
    to_time_up(&mut setup);
    assert_eq!(seats(&setup, 0)[0], (1, POSITION, None, false, None));
    assert_eq!(
        note(&mut setup, 0, &[Some(4), None]),
        Err(SessionError::NotAllowed),
        "the heat is under way"
    );
    tick_at(&mut setup, 13_001);
    assert_eq!(seats(&setup, 1)[1], (1, OWED, None, true, None));
    assert_eq!(open(&setup), [(1, None, false), (2, None, false)]);

    setup.at(14_000);
    note(&mut setup, 0, &[Some(47)]).unwrap();
    note(&mut setup, 0, &[Some(48), Some(0)]).unwrap();
    assert_eq!(seats(&setup, 0)[0], (1, POSITION, Some(48), false, None));
    assert_eq!(seats(&setup, 1)[1], (1, OWED, None, true, Some(48)));
    assert_eq!(seats(&setup, 1)[0], (2, OWED, None, true, Some(0)));
    assert_eq!(open(&setup), [(1, Some(48), false), (2, Some(0), false)]);
    // A note taken back, and one left alone.
    note(&mut setup, 0, &[None]).unwrap();
    assert_eq!(open(&setup), [(1, None, false), (2, Some(0), false)]);
    note(&mut setup, 0, &[Some(47)]).unwrap();
    // It counts for nothing.
    assert_eq!(overall(&setup), [(1, 2, None), (2, 2, None)]);

    let refused = [
        (
            note(&mut setup, 0, &[Some(100)]),
            SessionError::MarkTooLarge,
        ),
        (
            note(&mut setup, 0, &[None, None, None]),
            SessionError::Invalid,
        ),
        (note(&mut setup, 1, &[Some(1)]), SessionError::NotAllowed),
        (note(&mut setup, 7, &[Some(1)]), SessionError::NotAllowed),
    ];
    for (outcome, why) in refused {
        assert_eq!(outcome, Err(why));
    }

    // Heat 2: the positions are outdated, and nobody's metre lap.
    to_time_up_from(&mut setup, 20_000);
    assert_eq!(open(&setup), [(1, Some(47), true), (2, Some(0), true)]);
    setup.session.enter_metre_laps(&[Some(5), None]).unwrap();
    assert_eq!(overall(&setup), [(2, 4, Some(5)), (1, 4, Some(0))]);
    assert_eq!(seats(&setup, 1)[1], (1, OWED, Some(0), true, Some(47)));
    assert_eq!(open(&setup), []);
    assert_eq!(
        note(&mut setup, 0, &[Some(1)]),
        Err(SessionError::NotAllowed),
        "the race is over"
    );
}

#[test]
fn only_a_drivers_next_heat_says_where_the_car_starts() {
    let mut setup = meeting(3, 1, rotation(), &[1, 2, 3]);
    let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(10)));
    profile.meeting = Some(rotation());
    profile.rules.time_end = TimeEnd::MetreLap;
    setup
        .session
        .set_profiles(vec![track_profile("a", 3)], vec![profile])
        .unwrap();
    to_time_up(&mut setup);
    setup.at(11_000);
    setup
        .session
        .enter_metre_laps(&[Some(47), Some(12), None])
        .unwrap();
    let start = |heat| {
        let of_first = seats(&setup, heat).into_iter().find(|seat| seat.0 == 1);
        of_first.map(|seat| (seat.3, seat.4)).unwrap()
    };
    assert_eq!(start(1), (true, Some(47)));
    assert_eq!(start(2), (false, None));
}

#[test]
fn a_position_is_noted_in_no_other_race() {
    let mut setup = metre_race(10);
    to_time_up(&mut setup);
    assert_eq!(
        note(&mut setup, 0, &[Some(1)]),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);

    // A race in heats finishing the lap asks for nothing.
    let mut setup = meeting(2, 1, rotation(), &[1, 2]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    assert_eq!(seats(&setup, 1)[0], (2, None, None, false, None));
    assert_eq!(
        note(&mut setup, 0, &[Some(1)]),
        Err(SessionError::NotAllowed)
    );
    setup.at(5_000);
    setup.session.end_with_metre_laps(&[marks(1, 5)]).unwrap();
    assert_eq!(overall(&setup), [(1, 1, None), (2, 1, None)]);
}

#[test]
fn positions_survive_a_crash() {
    let mut setup = metre_format(rotation(), &[1, 2]);
    let mut journal = Vec::new();
    to_time_up(&mut setup);
    setup.at(11_000);
    // Entered at once, then between the heats.
    setup.session.enter_metre_laps(&[Some(30), None]).unwrap();
    setup.at(14_000);
    note(&mut setup, 0, &[None, Some(12)]).unwrap();
    journal_of(&mut setup, &mut journal);
    let mut after = recovered(metre_format(rotation(), &[1, 2]), &journal, 15_000);
    for heat in 0..2 {
        assert_eq!(seats(&after, heat), seats(&setup, heat));
    }
    assert_eq!(seats(&after, 1)[0].4, Some(12));
    // It goes on being journaled.
    let mut more = Vec::new();
    after.session.take_journal_changes();
    after.at(100);
    note(&mut after, 0, &[Some(31)]).unwrap();
    journal_of(&mut after, &mut more);
    assert!(
        matches!(&more[..], [JournalEntry::Positions { heat: 0, marks, .. }] if marks == &[Some(31)])
    );
}

/// After heat 1 of three drivers on two lanes, each to drive two: driver 1
/// at mark 30, driver 2 at none.
fn after_the_first_of_three() -> Setup {
    let mut setup = metre_format(rotation(), &[1, 2, 3]);
    to_time_up(&mut setup);
    setup.at(11_000);
    setup.session.enter_metre_laps(&[Some(30), None]).unwrap();
    setup
}

#[test]
fn a_race_in_heats_ended_early_counts_the_metre_laps_given() {
    let mut setup = after_the_first_of_three();
    let mut journal = Vec::new();
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    // Heat 2 is under way without driver 2, whose heat 1 is saved.
    let plan = plan(&setup.session.snapshot());
    assert_eq!(plan[1], [(0, 3), (1, 1)]);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(1, 23_000);
    setup.pass(0, 23_500);
    setup.command_at(24_000, Command::Pause).unwrap();
    assert_eq!(
        open(&setup),
        [(1, Some(30), true), (2, None, false), (3, None, false)]
    );
    setup.at(25_000);
    for (given, why) in [
        (marks(1, 100), SessionError::MarkTooLarge),
        (marks(9, 1), SessionError::Invalid),
    ] {
        assert_eq!(setup.session.end_with_metre_laps(&[given]), Err(why));
    }
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    setup.session.take_announcements();
    let by = Some(CommandGiver {
        name: "Rita".into(),
        token: false,
    });
    setup.session.take_commands();
    let given = [marks(2, 35), marks(3, 20)];
    setup
        .session
        .given_by(by, CommandAction::End, |session| {
            session.end_with_metre_laps(&given)
        })
        .unwrap();
    assert_eq!(setup.session.take_commands()[0].action, CommandAction::End);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert_eq!(
        overall(&setup),
        [(1, 3, Some(0)), (2, 2, Some(35)), (3, 1, Some(20))]
    );
    assert!(setup.session.take_announcements().iter().any(
        |event| matches!(event, AnnouncementDto::MeetingOver { winner: Some(w) } if w.id == 1)
    ));
    // Heat 1 was saved before: it is saved again with driver 2's.
    let check = |saved: &[RaceResult]| {
        let entries = |kind, heat| {
            let of = |r: &&RaceResult| r.kind == kind && r.heat.map(|h| h.number) == heat;
            let result = saved.iter().find(of).expect("saved");
            let entries = result.entries.iter();
            entries
                .map(|e| (e.driver.as_ref().unwrap().id, e.metre_lap))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            entries(ResultKind::Heat, Some(1)),
            [(2, Some(35)), (1, None)]
        );
        assert_eq!(
            entries(ResultKind::Heat, Some(2)),
            [(3, Some(20)), (1, Some(0))]
        );
        assert_eq!(
            entries(ResultKind::Meeting, None),
            [(1, Some(0)), (2, Some(35)), (3, Some(20))]
        );
    };
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 3);
    check(&saved);

    // After a crash the race is as over as before, with the same results,
    // should they be missing.
    journal_of(&mut setup, &mut journal);
    let ends = |entry: &&JournalEntry| matches!(entry, JournalEntry::EndWithMetreLaps { .. });
    assert_eq!(journal.iter().filter(ends).count(), 1);
    let mut after = metre_format(rotation(), &[1, 2, 3]);
    after.session.offer_recovery(journal, Some(26_000));
    let rebuilt: Vec<_> = after
        .session
        .take_result_changes()
        .into_iter()
        .filter_map(|change| match change {
            ResultChange::SaveIfMissing { result, .. } => Some(*result),
            _ => None,
        })
        .collect();
    assert_eq!(rebuilt.len(), 3);
    check(&rebuilt);
}

#[test]
fn metre_laps_of_an_earlier_heat_show_in_the_standings_after_later_ones() {
    // Of three drivers, one sits heat 2 out and has the last one to come.
    let mut setup = metre_format(rotation(), &[1, 2, 3]);
    to_time_up(&mut setup);
    tick_at(&mut setup, 13_001);
    to_time_up_from(&mut setup, 20_000);
    setup.at(32_000);
    setup
        .session
        .enter_metre_laps(&[Some(40), Some(30)])
        .unwrap();
    results(&mut setup);
    // Before heat 3 the race ends with the one of heat 1.
    setup.at(40_000);
    let sat_out = |driver: &i64| !seats(&setup, 1).iter().any(|seat| seat.0 == *driver);
    let missing: Vec<_> = open(&setup)
        .iter()
        .map(|open| open.0)
        .filter(sat_out)
        .collect();
    assert_eq!(missing.len(), 1);
    let given: Vec<_> = missing.iter().map(|&driver| marks(driver, 55)).collect();
    setup.session.end_with_metre_laps(&given).unwrap();
    let (saved, _) = results(&mut setup);
    let number = |r: &&RaceResult| r.heat.as_ref().map(|heat| heat.number) == Some(2);
    let second = saved.iter().find(number).expect("heat 2 is saved again");
    for driver in missing {
        let entry = second
            .standings_after
            .iter()
            .find(|entry| entry.driver.as_ref().unwrap().id == driver);
        assert_eq!(entry.unwrap().metre_lap, Some(55));
    }
}

#[test]
fn a_race_in_heats_ended_early_without_metre_laps_gives_nobody_one() {
    let mut setup = after_the_first_of_three();
    results(&mut setup);
    setup.command_at(15_000, Command::End).unwrap();
    assert_eq!(overall(&setup), [(1, 2, None), (2, 2, None), (3, 0, None)]);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1, "the overall result only");

    // With them, but none given: 0 each.
    let mut setup = after_the_first_of_three();
    setup.at(15_000);
    setup.session.end_with_metre_laps(&[]).unwrap();
    assert_eq!(
        overall(&setup),
        [(1, 2, Some(0)), (2, 2, Some(0)), (3, 0, None)]
    );
}

#[test]
fn a_final_begins_anew_and_has_metre_laps_of_its_own() {
    let format = MeetingFormat::HeatsAndFinal {
        seeding: GroupSeeding::Spread,
        heat_rotation: None,
        finalists: Some(2),
        final_rotation: Some(LaneRotation::Sequential),
    };
    let mut setup = metre_format(format, &[1, 2]);
    to_time_up(&mut setup);
    assert!(seats(&setup, 0).iter().all(|seat| seat.1 == OWED));
    setup.session.enter_metre_laps(&[Some(9), Some(8)]).unwrap();
    // The final's two heats are one distance from the line.
    for seat in seats(&setup, 1) {
        assert_eq!((seat.1, seat.3, seat.4), (POSITION, false, None));
    }
    // Between the rounds nobody is without a metre lap.
    assert_eq!(open(&setup), []);
    to_time_up_from(&mut setup, 20_000);
    tick_at(&mut setup, 33_001);
    setup.at(34_000);
    note(&mut setup, 1, &[Some(47), None]).unwrap();
    let noted = seats(&setup, 1)[0].0;
    let next = seats(&setup, 2);
    let next = next.iter().find(|seat| seat.0 == noted).unwrap();
    assert_eq!((next.1, next.3, next.4), (OWED, true, Some(47)));
    assert_eq!(open(&setup).len(), 2);
}

#[test]
fn a_duel_goes_on_in_its_second_run_and_the_next_round_begins_at_the_line() {
    let mut setup = metre_format(MeetingFormat::Bracket, &[1, 2, 3, 4]);
    // On two lanes the first duel drives both its runs first or not: the
    // plan says who owes a metre lap.
    to_time_up(&mut setup);
    assert!(seats(&setup, 0).iter().all(|seat| seat.1 == POSITION));
    // Ended now, no duel is decided: nobody's metre lap is open.
    assert_eq!(open(&setup), []);
    setup.at(11_000);
    setup.session.enter_metre_laps(&[Some(47), None]).unwrap();
    let noted = seats(&setup, 0)[0].0;
    let second = setup.session.snapshot().meeting.unwrap().bracket.unwrap();
    let duel = second.duels.iter().find(|duel| duel.heats.contains(&0));
    let run = duel.unwrap().heats[1];
    let seat = seats(&setup, run)
        .into_iter()
        .find(|seat| seat.0 == noted)
        .unwrap();
    assert_eq!((seat.1, seat.3, seat.4), (OWED, true, Some(47)));
}

#[test]
fn a_team_goes_on_where_its_car_stopped() {
    let mut setup = metre_format(rotation(), &[1, 2]);
    let mut first = entrant(1);
    first.team = team(0).team;
    first.drivers = vec![
        DriverRef::named(1, "Driver 1", "DRV"),
        DriverRef::named(11, "Driver 11", "DRV"),
    ];
    setup.session.set_entrants(vec![first, entrant(2)]).unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    to_time_up(&mut setup);
    tick_at(&mut setup, 13_001);
    setup.at(14_000);
    note(&mut setup, 0, &[Some(47)]).unwrap();
    assert_eq!(seats(&setup, 1)[1], (1, OWED, None, true, Some(47)));
    setup.session.end_with_metre_laps(&[marks(1, 48)]).unwrap();
    assert_eq!(overall(&setup), [(1, 2, Some(48)), (2, 2, Some(0))]);
}

#[test]
fn only_a_heat_that_is_nobodys_last_rolls_out_by_itself() {
    let mut setup = metre_heats();
    assert!(!setup.session.rolling_out());
    to_time_up(&mut setup);
    assert!(setup.session.rolling_out());
    tick_at(&mut setup, 13_001);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    assert!(!setup.session.rolling_out());
    // The last heat waits for race control.
    setup.command_at(20_000, Command::Start).unwrap();
    tick_at(&mut setup, 30_001);
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);
    assert!(!setup.session.rolling_out());
}

/// A lap on each lane in the heat started at `start`, ended by race
/// control 5 s after its start.
fn end_heat_from(setup: &mut Setup, start: u64) {
    setup.command_at(start, Command::Start).unwrap();
    setup.pass(0, start + 2_000);
    setup.pass(1, start + 2_500);
    setup.command_at(start + 5_000, Command::EndRun).unwrap();
}

#[test]
fn ending_the_last_heat_early_asks_for_the_metre_laps() {
    let mut setup = metre_format(rotation(), &[1, 2]);
    // Nobody's last heat ends at once.
    end_heat_from(&mut setup, 0);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    setup.session.take_announcements();
    end_heat_from(&mut setup, 20_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::MetreLaps);
    assert_eq!(snapshot.elapsed_ms, 5_000);
    assert!(!snapshot.track_power && !snapshot.race_clock_running);
    assert_eq!(seats(&setup, 1)[0].1, OWED);
    let said = setup.session.take_announcements();
    assert!(said.contains(&AnnouncementDto::TimeUp), "{said:?}");
    let over = |said: &AnnouncementDto| matches!(said, AnnouncementDto::MeetingOver { .. });
    assert!(!said.iter().any(over), "{said:?}");
    // The cars roll out, and a second click ends nothing.
    setup.pass(0, 27_000);
    setup.pass(1, 28_001);
    assert_eq!(
        setup.command_at(28_500, Command::EndRun),
        Err(SessionError::NotAllowed)
    );
    results(&mut setup);
    setup.at(30_000);
    setup
        .session
        .enter_metre_laps(&[Some(40), Some(30)])
        .unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    let laps: Vec<_> = overall(&setup).iter().map(|row| (row.1, row.2)).collect();
    assert_eq!(laps, [(3, Some(40)), (2, Some(30))]);
    let said = setup.session.take_announcements();
    assert!(said.iter().any(over), "{said:?}");
    let (saved, _) = results(&mut setup);
    assert!(saved.iter().all(|result| result.metre_lap_end));
    let ends = |e: &&slotpilot_store::ResultEvent| e.kind == ResultEventKind::End;
    let heat = saved.iter().find(|r| r.kind == ResultKind::Heat).unwrap();
    assert_eq!(heat.events.iter().filter(ends).count(), 1);
}

#[test]
fn ending_a_heat_early_asks_only_for_those_whose_last_it_is() {
    let mut setup = metre_format(rotation(), &[1, 2, 3]);
    end_heat_from(&mut setup, 0);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    end_heat_from(&mut setup, 20_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);
    let shown = seats(&setup, 1);
    let owes: Vec<_> = shown.iter().filter(|seat| seat.1 == OWED).collect();
    assert_eq!(owes.len(), 1);
    setup.at(30_000);
    setup
        .session
        .enter_metre_laps(&[Some(40), Some(30)])
        .unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    // The other's is where the car goes on.
    assert!(seats(&setup, 2).iter().any(|seat| seat.4.is_some()));
    end_heat_from(&mut setup, 40_000);
    setup.at(50_000);
    setup.session.enter_metre_laps(&[Some(1), Some(2)]).unwrap();
    assert!(overall(&setup).iter().all(|row| row.2.is_some()));
}

#[test]
fn a_crash_after_ending_a_heat_early_continues_with_the_entry() {
    let mut setup = metre_format(rotation(), &[1, 2]);
    let mut journal = Vec::new();
    end_heat_from(&mut setup, 0);
    end_heat_from(&mut setup, 20_000);
    setup.pass(0, 27_000);
    journal_of(&mut setup, &mut journal);
    let shown = (overall(&setup), standings(&setup));

    let mut after = recovered(metre_format(rotation(), &[1, 2]), &journal, 90_000);
    let snapshot = after.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::MetreLaps);
    assert_eq!(snapshot.elapsed_ms, 5_000);
    assert_eq!((overall(&after), standings(&after)), shown);
    after.at(91_000);
    after
        .session
        .enter_metre_laps(&[Some(40), Some(30)])
        .unwrap();
    assert_eq!(after.session.snapshot().state, RaceStatus::Over);
}

#[test]
fn a_race_begun_by_the_rules_before_ends_its_last_heat_without_metre_laps() {
    let mut setup = metre_format(rotation(), &[1, 2]);
    let mut journal = Vec::new();
    end_heat_from(&mut setup, 0);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 22_000);
    journal_of(&mut setup, &mut journal);
    for (version, state) in [(11, RaceStatus::Over), (12, RaceStatus::MetreLaps)] {
        let old = raced_by(&journal, version);
        let mut after = recovered(metre_format(rotation(), &[1, 2]), &old, 24_000);
        after.command_at(1_000, Command::EndRun).unwrap();
        assert_eq!(after.session.snapshot().state, state, "{version}");
    }
}

#[test]
fn a_team_that_changed_drivers_gives_its_metre_lap_when_the_heat_is_ended_early() {
    let mut setup = metre_format(rotation(), &[1, 2]);
    let mut first = entrant(1);
    first.team = team(0).team;
    first.drivers = vec![
        DriverRef::named(1, "Driver 1", "DRV"),
        DriverRef::named(11, "Driver 11", "DRV"),
    ];
    setup.session.set_entrants(vec![first, entrant(2)]).unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    end_heat_from(&mut setup, 0);
    setup.command_at(20_000, Command::Start).unwrap();
    let lane = seats(&setup, 1)
        .iter()
        .position(|seat| seat.0 == 1)
        .unwrap();
    setup.pass(lane, 22_000);
    setup.at(23_000);
    setup.session.change_driver(lane, 11).unwrap();
    setup.command_at(25_000, Command::EndRun).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);
    // No change while the marks are entered.
    assert!(setup.session.change_driver(lane, 1).is_err());
    setup.at(30_000);
    setup.session.enter_metre_laps(&[Some(5), Some(5)]).unwrap();
    assert!(overall(&setup).contains(&(1, 2, Some(5))));
}

/// The race of `to_time_up` paused at 8 s, before its time is up.
fn paused_race() -> Setup {
    let mut setup = marked_race(Some(100));
    pause_with_two_laps_each(&mut setup);
    setup
}

fn pause_with_two_laps_each(setup: &mut Setup) {
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    setup.pass(0, 6_000);
    setup.pass(1, 6_500);
    setup.command_at(8_000, Command::Pause).unwrap();
}

fn open_lanes(setup: &Setup) -> Vec<usize> {
    setup.session.snapshot().open_metre_lap_lanes
}

#[test]
fn a_race_of_one_run_ended_early_counts_the_metre_laps_given() {
    let mut setup = paused_race();
    assert_eq!(open_lanes(&setup), [0, 1]);
    setup.at(9_000);
    for (given, why) in [
        (on_lane(1, 100), SessionError::MarkTooLarge),
        (on_lane(2, 1), SessionError::Invalid),
        // Lanes, not drivers, though both have one.
        (marks(1, 1), SessionError::Invalid),
        (
            DriverMetreLapDto {
                driver: Some(1),
                ..on_lane(0, 1)
            },
            SessionError::Invalid,
        ),
        (
            DriverMetreLapDto {
                lane: None,
                ..on_lane(0, 1)
            },
            SessionError::Invalid,
        ),
    ] {
        assert_eq!(setup.session.end_with_metre_laps(&[given]), Err(why));
    }
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    setup.session.take_announcements();
    setup
        .session
        .end_with_metre_laps(&[on_lane(1, 40)])
        .unwrap();
    // The longer metre lap wins on the same laps; an empty field is 0.
    assert_eq!(standings(&setup), [(1, 2, Some(40)), (0, 2, Some(0))]);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::RaceOver { winner: Some(1) }]
    );
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    assert!(!snapshot.track_power);
    assert_eq!(snapshot.podium.unwrap().entries[0].metre_lap, Some(40));
    assert!(open_lanes(&setup).is_empty());
    let shown = |result: &RaceResult| {
        let entries = result.entries.iter();
        let entries: Vec<_> = entries.map(|e| (e.lane, e.laps, e.metre_lap)).collect();
        (entries, result.marks_per_lap)
    };
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    let expected = (
        vec![(Some(2), 2, Some(40)), (Some(1), 2, Some(0))],
        Some(100),
    );
    assert_eq!(shown(&saved[0]), expected);
    // Once only.
    assert_eq!(
        setup.session.end_with_metre_laps(&[on_lane(1, 40)]),
        Err(SessionError::NotAllowed)
    );

    // Should the service have stopped before the result was saved, it is
    // rebuilt with them.
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let text = serde_json::to_string(&journal).unwrap();
    assert!(text.contains(r#""metre_laps":[{"lane":1,"marks":40}]"#));
    let mut after = marked_race(Some(100));
    after
        .session
        .offer_recovery(serde_json::from_str(&text).unwrap(), Some(9_000));
    let changes = after.session.take_result_changes();
    let [ResultChange::SaveIfMissing { result, .. }] = &changes[..] else {
        panic!("{changes:?}");
    };
    assert_eq!(shown(result), expected);
}

#[test]
fn a_race_of_one_run_ended_early_without_metre_laps_gives_nobody_one() {
    // As an older client ends it, and as its journal has it.
    let mut setup = paused_race();
    setup.command_at(9_000, Command::End).unwrap();
    assert_eq!(standings(&setup), [(0, 2, None), (1, 2, None)]);
    let (saved, _) = results(&mut setup);
    assert!(saved[0].entries.iter().all(|e| e.metre_lap.is_none()));
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let mut after = marked_race(Some(100));
    after.session.offer_recovery(journal, Some(9_000));
    let changes = after.session.take_result_changes();
    let [ResultChange::SaveIfMissing { result, .. }] = &changes[..] else {
        panic!("{changes:?}");
    };
    assert!(result.entries.iter().all(|e| e.metre_lap.is_none()));
}

#[test]
fn a_crash_before_the_early_end_changes_nothing_of_it() {
    let mut setup = paused_race();
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let mut after = recovered(marked_race(Some(100)), &journal, 8_000);
    assert_eq!(open_lanes(&after), [0, 1]);
    after
        .session
        .end_with_metre_laps(&[on_lane(0, 7), on_lane(1, 40)])
        .unwrap();
    assert_eq!(standings(&after), [(1, 2, Some(40)), (0, 2, Some(7))]);
}

#[test]
fn an_early_end_during_the_race_or_after_its_time_takes_the_metre_laps_too() {
    // While it runs, ended where it stood then.
    let mut setup = marked_race(Some(100));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_500);
    setup.at(5_000);
    setup
        .session
        .end_with_metre_laps(&[on_lane(0, 3), on_lane(1, 4)])
        .unwrap();
    assert_eq!(setup.session.snapshot().elapsed_ms, 5_000);
    assert_eq!(standings(&setup), [(1, 1, Some(4)), (0, 0, Some(3))]);

    // The time ran out while race control typed.
    let mut setup = marked_race(Some(100));
    to_time_up(&mut setup);
    assert_eq!(open_lanes(&setup), [0, 1]);
    setup.at(12_000);
    setup
        .session
        .end_with_metre_laps(&[on_lane(0, 3), on_lane(1, 4)])
        .unwrap();
    assert_eq!(setup.session.snapshot().elapsed_ms, 10_000);
    assert_eq!(standings(&setup), [(1, 2, Some(4)), (0, 2, Some(3))]);
    assert!(results(&mut setup).0[0].metre_lap_end);
}

#[test]
fn a_lane_without_a_driver_has_a_metre_lap_only_where_nobody_has_one() {
    let mut setup = marked_race(Some(100));
    setup
        .session
        .set_lane_entries(vec![LaneEntry::default(), driver(1)]);
    pause_with_two_laps_each(&mut setup);
    assert_eq!(open_lanes(&setup), [1]);
    setup
        .session
        .end_with_metre_laps(&[on_lane(0, 90), on_lane(1, 4)])
        .unwrap();
    assert_eq!(standings(&setup), [(1, 2, Some(4)), (0, 2, None)]);

    let mut setup = marked_race(Some(100));
    setup.session.set_lane_entries(Vec::new());
    pause_with_two_laps_each(&mut setup);
    assert_eq!(open_lanes(&setup), [0, 1]);
    setup
        .session
        .end_with_metre_laps(&[on_lane(0, 90), on_lane(1, 4)])
        .unwrap();
    assert_eq!(standings(&setup), [(0, 2, Some(90)), (1, 2, Some(4))]);
}

#[test]
fn no_other_run_takes_metre_laps_at_its_end() {
    for kind in [
        SessionKind::Practice,
        SessionKind::Qualifying,
        SessionKind::Mini,
    ] {
        let mut setup = marked_race(Some(100));
        setup.session.select_kind(kind).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        assert!(open_lanes(&setup).is_empty());
        assert_eq!(
            setup.session.end_with_metre_laps(&[]),
            Err(SessionError::NotAllowed)
        );
    }
    // Nor a race that finishes the lap.
    let mut setup = Setup::new(RaceMode::Time(Duration::from_secs(10)));
    setup.command_at(0, Command::Start).unwrap();
    assert!(open_lanes(&setup).is_empty());
    assert_eq!(
        setup.session.end_with_metre_laps(&[]),
        Err(SessionError::NotAllowed)
    );
}
