//! Tests of chaos buttons and switches that several lanes share: one press
//! is one chaos of them all.

use super::*;

/// A race of 10 laps on `lanes` lanes, a driver on each of the first
/// `drivers`, whose chaos buttons cost `penalty`.
fn race(lanes: usize, drivers: usize, penalty: Penalty) -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.penalties.chaos = Some(penalty);
    let mut setup = Setup::with(vec![track_profile("a", lanes)], vec![profile]);
    let mut entries: Vec<LaneEntry> = (0..drivers).map(driver).collect();
    entries.resize_with(lanes, LaneEntry::default);
    setup.session.set_lane_entries(entries);
    setup
}

/// The track lanes of the penalties given, all for chaos.
fn penalized(setup: &Setup) -> Vec<usize> {
    let penalties = setup.session.snapshot().penalties;
    assert!(penalties.iter().all(|p| p.source == PenaltySource::Chaos));
    penalties.iter().map(|p| p.lane).collect()
}

/// The chaos events of the run's log: kind, lane and lanes.
fn chaos_log(setup: &Setup) -> Vec<(ResultEventKind, Option<usize>, Vec<usize>)> {
    let (_, result) = setup.session.run_result().unwrap();
    let chaos = [ResultEventKind::Chaos, ResultEventKind::ChaosOff];
    let events = result.events.into_iter();
    events
        .filter(|event| chaos.contains(&event.kind))
        .map(|event| (event.kind, event.lane, event.lanes))
        .collect()
}

/// The chaos announced since last asked, and how many pauses.
fn called(setup: &mut Setup) -> Vec<AnnouncementDto> {
    let events = setup.session.take_announcements().into_iter();
    events
        .filter(|event| matches!(event, AnnouncementDto::ChaosCalled { .. }))
        .collect()
}

#[test]
fn a_shared_button_is_one_chaos_that_costs_each_of_its_lanes() {
    for lanes in [vec![0, 1], vec![0, 1, 2]] {
        let mut setup = race(4, 4, Penalty::StopAndGo);
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        let shared: Lanes = lanes.iter().copied().collect();
        chaos(&mut setup, shared, 2_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        assert_eq!(
            called(&mut setup),
            [AnnouncementDto::ChaosCalled {
                rows: Vec::new(),
                lane: Some(0),
                lanes: lanes.clone()
            }]
        );
        assert_eq!(penalized(&setup), lanes);
        let numbers = lanes.iter().map(|lane| lane + 1).collect();
        assert_eq!(
            chaos_log(&setup),
            [(ResultEventKind::Chaos, Some(1), numbers)]
        );
        // One pause, the chaos itself.
        let log = log_of(&setup);
        assert!(log.iter().all(|event| event.0 != ResultEventKind::Pause));
    }
}

#[test]
fn a_lanes_own_button_beside_a_shared_one_is_its_own() {
    let mut setup = race(2, 2, Penalty::StopAndGo);
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    chaos(&mut setup, 1, 2_000);
    // The shared one, pressed next, finds the race paused.
    chaos(&mut setup, [0, 1], 2_000);
    assert_eq!(called(&mut setup), [AnnouncementDto::chaos_called(1)]);
    assert_eq!(penalized(&setup), [1]);
    assert_eq!(
        chaos_log(&setup),
        [(ResultEventKind::Chaos, Some(2), vec![])]
    );
}

#[test]
fn a_lane_the_track_lacks_does_not_drop_the_others() {
    let mut setup = race(2, 2, Penalty::StopAndGo);
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    chaos(&mut setup, [5, 6], 1_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    chaos(&mut setup, [1, 5], 2_000);
    assert_eq!(called(&mut setup), [AnnouncementDto::chaos_called(1)]);
    assert_eq!(penalized(&setup), [1]);
}

#[test]
fn a_shared_button_costs_no_lane_nobody_drives_on() {
    let mut setup = race(3, 2, Penalty::StopAndGo);
    setup.command_at(0, Command::Start).unwrap();
    chaos(&mut setup, [1, 2], 2_000);
    assert_eq!(penalized(&setup), [1]);
    // Without any driver every lane drives.
    let mut setup = race(3, 0, Penalty::StopAndGo);
    setup.command_at(0, Command::Start).unwrap();
    chaos(&mut setup, [1, 2], 2_000);
    assert_eq!(penalized(&setup), [1, 2]);
}

#[test]
fn during_the_countdown_the_penalties_wait_for_the_start() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_lights = Some(lights(FalseStart::Report));
    profile.penalties.chaos = Some(Penalty::StopAndGo);
    let mut setup = Setup::with(vec![track_profile("a", 3)], vec![profile]);
    setup.session.hold = || 0.0;
    setup
        .session
        .set_lane_entries(vec![driver(0), driver(1), LaneEntry::default()]);
    setup.command_at(0, Command::Start).unwrap();
    chaos(&mut setup, [0, 1, 2], 2_000);
    assert!(!setup.session.counting_down());
    assert_eq!(
        called(&mut setup),
        [AnnouncementDto::chaos_called([0, 1, 2])]
    );
    assert!(penalized(&setup).is_empty());
    setup.command_at(5_000, Command::Start).unwrap();
    tick_at(&mut setup, 9_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(penalized(&setup), [0, 1]);
    assert_eq!(
        chaos_log(&setup),
        [(ResultEventKind::Chaos, Some(1), vec![1, 2, 3])]
    );
}

#[test]
fn in_a_race_in_heats_the_drivers_of_the_heat_pay() {
    // Three drivers on three lanes, two in each heat at most.
    let mut profile = race_profile("r", RaceMode::Laps(3));
    profile.meeting = Some(rotation());
    profile.penalties.chaos = Some(Penalty::StopAndGo);
    profile.start_lights = Some(lights(FalseStart::Report));
    let mut setup = Setup::with(vec![track_profile("a", 3)], vec![profile]);
    setup.session.hold = || 0.0;
    setup
        .session
        .set_entrants([1, 2].map(entrant).to_vec())
        .unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    let seats = |setup: &Setup, heat: usize| -> Vec<usize> {
        let plan = plan(&setup.session.snapshot());
        plan[heat].iter().map(|seat| seat.0).collect()
    };
    let of_heat = |setup: &Setup, heat: usize| -> Vec<usize> {
        let penalties = setup.session.snapshot().penalties.into_iter();
        penalties
            .filter(|p| p.heat == Some(heat))
            .map(|p| p.lane)
            .collect()
    };
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    chaos(&mut setup, [0, 1, 2], 5_000);
    let first = seats(&setup, 0);
    assert_eq!(first.len(), 2);
    assert_eq!(of_heat(&setup, 0), first);
    // Called during the countdown to the second heat: at its start, to
    // its drivers.
    setup.command_at(6_000, Command::EndRun).unwrap();
    setup.command_at(7_000, Command::Start).unwrap();
    chaos(&mut setup, [0, 1, 2], 8_000);
    assert!(of_heat(&setup, 1).is_empty());
    setup.command_at(9_000, Command::Start).unwrap();
    tick_at(&mut setup, 13_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(of_heat(&setup, 1), seats(&setup, 1));
    assert_eq!(of_heat(&setup, 0), first);
}

#[test]
fn in_a_qualifying_one_at_a_time_only_who_drives_pays() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying.length = QualifyingLength::Laps(3);
    profile.qualifying.style = QualifyingStyle::Simultaneous;
    profile.penalties.chaos = Some(Penalty::Disqualified);
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile.clone()]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    chaos(&mut setup, [0, 1], 2_000);
    assert_eq!(penalized(&setup), [0, 1]);

    profile.qualifying.style = QualifyingStyle::OneAtATime { lane: 0 };
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    // The penalty ends the run; the next driver on the lane had no part.
    chaos(&mut setup, [0, 1], 2_000);
    assert_eq!(penalized(&setup).len(), 1);
    setup.command_at(3_000, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(penalized(&setup).len(), 1);
}

#[test]
fn a_shared_switch_is_one_switch() {
    let mut setup = race(3, 3, Penalty::Time(Duration::from_secs(5)));
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    let switch = |setup: &mut Setup, lanes: Lanes, on, millis| {
        setup.at(millis);
        setup.sim.chaos_switch(lanes, on).unwrap();
        let event = setup.events.try_recv().unwrap();
        setup.session.track_event(event);
    };
    switch(&mut setup, [0, 2].into(), true, 3_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Paused);
    assert_eq!(snapshot.chaos_switches, [Some(0), Some(2)]);
    assert_eq!(called(&mut setup), [AnnouncementDto::chaos_called([0, 2])]);
    assert_eq!(penalized(&setup), [0, 2]);
    // Lane 1's own switch beside it keeps the race paused on its own.
    switch(&mut setup, 0.into(), true, 4_000);
    switch(&mut setup, [0, 2].into(), false, 5_000);
    assert!(!setup.session.take_resume_due());
    assert_eq!(setup.session.snapshot().chaos_switches, [Some(0)]);
    switch(&mut setup, 0.into(), false, 6_000);
    assert!(setup.session.take_resume_due());
    assert_eq!(
        chaos_log(&setup),
        [
            (ResultEventKind::Chaos, Some(1), vec![1, 3]),
            (ResultEventKind::ChaosOff, Some(1), vec![1, 3]),
            (ResultEventKind::ChaosOff, Some(1), vec![]),
        ]
    );
    assert_eq!(penalized(&setup), [0, 2]);
}

#[test]
fn a_recovered_run_has_the_same_chaos_and_penalties() {
    let mut before = race(3, 3, Penalty::StopAndGo);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    chaos(&mut before, [0, 1], 2_000);
    before.command_at(3_000, Command::Resume).unwrap();
    before.at(4_000);
    before.sim.chaos_switch([1, 2], true).unwrap();
    let event = before.events.try_recv().unwrap();
    before.session.track_event(event);
    before.at(5_000);
    before.sim.chaos_switch([1, 2], false).unwrap();
    let event = before.events.try_recv().unwrap();
    before.session.track_event(event);
    journal_of(&mut before, &mut journal);
    // As the journal is written and read.
    let journal: Vec<JournalEntry> = journal
        .iter()
        .map(|entry| serde_json::from_str(&serde_json::to_string(entry).unwrap()).unwrap())
        .collect();

    let mut after = race(3, 3, Penalty::StopAndGo);
    after.session.offer_recovery(journal, Some(6_000));
    after.session.recover().unwrap();
    assert_eq!(chaos_log(&after), chaos_log(&before));
    assert_eq!(
        chaos_log(&after),
        [
            (ResultEventKind::Chaos, Some(1), vec![1, 2]),
            (ResultEventKind::Chaos, Some(2), vec![2, 3]),
            (ResultEventKind::ChaosOff, Some(2), vec![2, 3]),
        ]
    );
    assert_eq!(
        after.session.snapshot().penalties,
        before.session.snapshot().penalties
    );
    assert_eq!(penalized(&after), [0, 1, 1, 2]);
}

/// Of a version that knew no button of several lanes.
#[test]
fn a_journal_from_before_shared_buttons_gives_what_it_gave() {
    let mut before = race(2, 2, Penalty::StopAndGo);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    chaos(&mut before, 0, 2_000);
    journal_of(&mut before, &mut journal);
    let written: Vec<String> = journal
        .iter()
        .map(|entry| serde_json::to_string(entry).unwrap())
        .collect();
    let chaos_entry = written
        .iter()
        .find(|entry| entry.contains(r#""type":"chaos""#))
        .unwrap();
    // A button of one lane is written as it was then.
    assert!(
        chaos_entry.starts_with(r#"{"type":"chaos","lane":0,"at_ms":2000"#),
        "{chaos_entry}"
    );
    let read = written
        .iter()
        .map(|entry| serde_json::from_str(entry).unwrap())
        .collect();
    let mut after = race(2, 2, Penalty::StopAndGo);
    after.session.offer_recovery(read, Some(3_000));
    after.session.recover().unwrap();
    assert_eq!(
        chaos_log(&after),
        [(ResultEventKind::Chaos, Some(1), vec![])]
    );
    assert_eq!(penalized(&after), [0]);
}

#[test]
fn the_simulator_presses_an_input_for_every_lane_it_is_listed_for() {
    use slotpilot_store::{ButtonKind, Level, TrackButton};
    let mut track = track_profile("a", 3);
    let main = track.main_device().id;
    let button = |input, lane| TrackButton::chaos(main, input, Level::Low, lane);
    track.buttons = vec![
        button(5, Some(1)),
        button(5, Some(0)),
        button(6, Some(2)),
        TrackButton {
            kind: ButtonKind::Switch,
            ..button(7, None)
        },
    ];
    let profile = race_profile("r", RaceMode::Laps(10));
    let setup = Setup::with(vec![track], vec![profile]);
    let session = &setup.session;
    assert_eq!(session.simulated_chaos(Some(0)), ([0, 1].into(), None));
    assert_eq!(session.simulated_chaos(Some(2)), (2.into(), None));
    assert_eq!(session.simulated_chaos(None), (Lanes::NONE, Some(true)));
    // For the announcements prepared ahead.
    assert_eq!(session.snapshot().track.shared_chaos, [[0, 1]]);
}
