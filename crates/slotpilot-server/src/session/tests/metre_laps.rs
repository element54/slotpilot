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
    setup.session.enter_metre_laps(&[5, 40]).unwrap();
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
    assert!(setup.session.enter_metre_laps(&[50, 0]).is_err());
}

#[test]
fn metre_laps_wait_for_the_time_of_a_race_ending_with_them() {
    let mut setup = metre_race(10);
    setup.command_at(0, Command::Start).unwrap();
    setup.at(5_000);
    assert_eq!(
        setup.session.enter_metre_laps(&[1, 1]),
        Err(SessionError::NotAllowed)
    );
    // More lanes than the track has.
    tick_at(&mut setup, 10_001);
    assert_eq!(
        setup.session.enter_metre_laps(&[1, 1, 1]),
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
        setup.session.enter_metre_laps(&[1, 1]),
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
            session.enter_metre_laps(&[5, 40])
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

#[test]
fn each_heat_ending_with_the_metre_lap_waits_for_them_and_the_race_adds_them_up() {
    let mut setup = metre_heats();
    // Heat 1: driver 1 on lane 0, driver 2 on lane 1.
    to_time_up(&mut setup);
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);
    assert!(!power(&setup));
    setup.take_result_changes_and_announcements();
    setup.at(11_000);
    setup.session.enter_metre_laps(&[30, 10]).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    // The power is back on between the heats.
    assert!(snapshot.track_power);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::HeatOver { heat: 1 }]
    );
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(
        saved[0]
            .entries
            .iter()
            .map(|e| (e.lane, e.metre_lap))
            .collect::<Vec<_>>(),
        [(Some(1), Some(30)), (Some(2), Some(10))]
    );
    // Heat 2: driver 2 on lane 0, driver 1 on lane 1, again two laps each.
    to_time_up_from(&mut setup, 20_000);
    setup.at(31_000);
    setup.session.enter_metre_laps(&[25, 4]).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    let overall: Vec<_> = snapshot
        .meeting
        .unwrap()
        .standings
        .iter()
        .map(|s| (s.driver, s.laps, s.metre_laps))
        .collect();
    // Driver 1: 30 + 4, driver 2: 10 + 25.
    assert_eq!(overall, [(2, 4, Some(35)), (1, 4, Some(34))]);
    let (saved, _) = results(&mut setup);
    let total = saved
        .iter()
        .find(|result| result.kind == ResultKind::Meeting)
        .unwrap();
    assert_eq!(
        total
            .entries
            .iter()
            .map(|e| (e.driver.as_ref().map(|d| d.id), e.metre_lap))
            .collect::<Vec<_>>(),
        [(Some(2), Some(35)), (Some(1), Some(34))]
    );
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
    after.session.enter_metre_laps(&[5, 40]).unwrap();
    assert_eq!(standings(&after), [(1, 2, Some(40)), (0, 2, Some(5))]);
}

#[test]
fn metre_laps_entered_before_a_crash_are_entered_again() {
    let mut setup = metre_heats();
    let mut journal = Vec::new();
    to_time_up(&mut setup);
    setup.at(11_000);
    setup.session.enter_metre_laps(&[30, 10]).unwrap();
    let (saved, _) = results(&mut setup);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 23_000);
    journal_of(&mut setup, &mut journal);
    assert!(journal.iter().any(|entry| matches!(
        entry,
        JournalEntry::MetreLaps { marks, at_ms: 11_000, .. } if marks == &[30, 10]
    )));

    let mut after = metre_heats();
    after.session.offer_recovery(journal, Some(23_500));
    after.session.recover().unwrap();
    // Nothing to save again: the heat was saved before the crash, as it is
    // rebuilt.
    assert!(results(&mut after).0.is_empty());
    let standings: Vec<_> = after
        .session
        .snapshot()
        .meeting
        .unwrap()
        .standings
        .iter()
        .map(|s| (s.driver, s.metre_laps))
        .collect();
    // Driver 2 is a lap ahead in heat 2.
    assert_eq!(standings, [(2, Some(10)), (1, Some(30))]);
    assert_eq!(saved[0].entries[0].metre_lap, Some(30));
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
        setup.session.enter_metre_laps(&[5, 40]).unwrap();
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
    setup.session.enter_metre_laps(&[30, 10]).unwrap();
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
    setup.session.enter_metre_laps(&[7, 7]).unwrap();
    let (saved, _) = results(&mut setup);
    let entry = saved[0].entries.iter().find(|e| e.lane == Some(1)).unwrap();
    assert_eq!((entry.laps, entry.metre_lap), (2, Some(7)));
    assert_eq!(entry.best_lap_s, Some(4.0));
    assert_eq!(entry.time_s, Some(10.9));
    assert_eq!(entry.lap_times_s, [4.0, 6.9]);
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
