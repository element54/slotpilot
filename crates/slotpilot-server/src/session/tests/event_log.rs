//! Tests of the event log of a run.

use super::*;

#[test]
fn a_lap_on_an_empty_tank_is_logged_as_not_counted_or_penalised() {
    let mut uncounted = fuel_profile();
    uncounted.id = "uncounted".into();
    let mut penalised = fuel_profile();
    penalised.id = "penalised".into();
    penalised.rules.fuel.as_mut().unwrap().empty_tank =
        slotpilot_core::EmptyTank::Penalty(Duration::from_secs(5));
    for (profile, fourth) in [
        (uncounted, PassStatus::EmptyTank),
        (penalised, PassStatus::Penalty),
    ] {
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        setup.command_at(0, Command::Start).unwrap();
        for at in [4_000, 8_000, 12_000, 16_000] {
            setup.pass(0, at);
            setup.leave(0, at + 10);
        }
        let statuses: Vec<_> = passes_of(&setup).iter().map(|p| p.2).collect();
        let lap = Some(PassStatus::Lap);
        assert_eq!(statuses, [lap, lap, lap, Some(fourth)]);
    }
}

#[test]
fn race_control_commands_and_the_track_power_are_logged() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(5_000, Command::Pause).unwrap();
    setup.command_at(7_000, Command::Resume).unwrap();
    setup.command_at(9_000, Command::End).unwrap();
    use ResultEventKind as K;
    assert_eq!(
        log_of(&setup),
        [
            (K::Start, 0.0, None, None),
            (K::Pause, 5.0, None, None),
            (K::PowerOff, 5.0, None, None),
            (K::Resume, 7.0, None, None),
            (K::PowerOn, 7.0, None, None),
            (K::End, 9.0, None, None),
            (K::PowerOff, 9.0, None, None),
        ]
    );
}

#[test]
fn the_start_lights_are_logged_before_the_start() {
    let mut setup = with_late_power(FalseStart::Report);
    setup.command_at(1_000, Command::Start).unwrap();
    setup.pass(1, 3_000);
    tick_at(&mut setup, 5_200);
    use ResultEventKind as K;
    assert_eq!(
        log_of(&setup),
        [
            (K::Countdown, -4.2, None, None),
            (K::PowerOff, -4.2, None, None),
            (K::FalseStart, -2.2, Some(2), None),
            (K::LightsOut, 0.0, None, None),
            (K::Start, 0.0, None, None),
            (K::PowerOn, 0.0, None, None),
        ]
    );
}

#[test]
fn a_countdown_called_off_and_a_run_thrown_away_come_before_the_next_start() {
    let mut setup = with_late_power(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.command_at(5_000, Command::Discard).unwrap();
    setup.command_at(10_000, Command::Start).unwrap();
    chaos(&mut setup, None, 11_000);
    setup.command_at(20_000, Command::Start).unwrap();
    tick_at(&mut setup, 24_200);
    use ResultEventKind as K;
    assert_eq!(
        log_of(&setup),
        [
            (K::Discarded, -19.2, None, None),
            (K::Countdown, -14.2, None, None),
            (K::PowerOff, -14.2, None, None),
            (K::CountdownAborted, -13.2, None, None),
            (K::PowerOn, -13.2, None, None),
            (K::Chaos, -13.2, None, None),
            (K::Countdown, -4.2, None, None),
            (K::PowerOff, -4.2, None, None),
            (K::LightsOut, 0.0, None, None),
            (K::Start, 0.0, None, None),
            (K::PowerOn, 0.0, None, None),
        ]
    );
}

#[test]
fn what_waited_for_a_start_is_forgotten_when_the_choices_change() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(1_000, Command::Discard).unwrap();
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(2_000, Command::Start).unwrap();
    assert_eq!(log_of(&setup), [(ResultEventKind::Start, 0.0, None, None)]);
}

#[test]
fn a_heat_thrown_away_leaves_only_a_note_before_it_is_driven_again() {
    let mut setup = meeting(2, 2, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    setup.command_at(5_000, Command::DiscardHeat).unwrap();
    // Driving back to the grid between heats is no part of any.
    setup.pass(1, 7_000);
    setup.command_at(8_000, Command::Start).unwrap();
    use ResultEventKind as K;
    assert_eq!(
        log_of(&setup),
        [
            (K::HeatDiscarded, -3.0, None, None),
            (K::Start, 0.0, None, None),
        ]
    );
}

/// A race in two heats on two lanes whose race clock does `clock` in a
/// pause.
fn heats_with_clock(clock: RaceClockOnPause) -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(1));
    profile.meeting = Some(rotation());
    profile.rules.pause.race_clock = clock;
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    setup
        .session
        .set_entrants([1, 2].map(entrant).into())
        .unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    setup
}

/// The log of heat `heat`, from its saved result.
fn heat_log(saved: &[RaceResult], heat: usize) -> Vec<(ResultEventKind, f64, Option<usize>)> {
    saved
        .iter()
        .filter(|result| result.kind == ResultKind::Heat)
        .nth(heat)
        .unwrap()
        .events
        .iter()
        .map(|e| (e.kind, e.at_s, e.lane))
        .collect()
}

#[test]
fn the_pass_that_ends_a_heat_is_logged_at_the_time_of_its_race_clock() {
    use ResultEventKind as K;
    for (clock, end) in [
        (RaceClockOnPause::Runs, 9.0),
        (RaceClockOnPause::Stops, 6.0),
    ] {
        let mut setup = heats_with_clock(clock);
        let mut journal = Vec::new();
        setup.command_at(1_000, Command::Start).unwrap();
        setup.command_at(3_000, Command::Pause).unwrap();
        setup.command_at(6_000, Command::Resume).unwrap();
        setup.pass(1, 9_000);
        setup.pass(0, 10_000);
        // The browsers see no race clock between heats.
        assert_eq!(setup.session.snapshot().elapsed_ms, 0);
        let (saved, _) = results(&mut setup);
        let log = heat_log(&saved, 0);
        for kind in [K::Pass, K::Finished] {
            let times: Vec<_> = log.iter().filter(|e| e.0 == kind).collect();
            assert_eq!(times.last(), Some(&&(kind, end, Some(1))), "{log:?}");
            assert_eq!(times[0], &(kind, end - 1.0, Some(2)), "{log:?}");
        }

        let log = log_of(&setup);
        journal_of(&mut setup, &mut journal);
        let mut after = heats_with_clock(clock);
        after.session.offer_recovery(journal, Some(10_000));
        after.session.recover().unwrap();
        assert_eq!(log_of(&after), log);

        // The last heat ends the race.
        setup.command_at(20_000, Command::Start).unwrap();
        setup.pass(0, 23_000);
        setup.pass(1, 24_500);
        let log = log_of(&setup);
        assert!(log.contains(&(K::Finished, 4.5, Some(2), None)), "{log:?}");
    }
}

#[test]
fn the_pass_that_ends_a_qualifying_run_is_logged_at_the_time_of_its_race_clock() {
    for (clock, end) in [
        (RaceClockOnPause::Runs, 9.0),
        (RaceClockOnPause::Stops, 6.0),
    ] {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.rules.pause.race_clock = clock;
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(1),
            style: QualifyingStyle::OneAtATime { lane: 0 },
        };
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(1_000, Command::Start).unwrap();
        setup.command_at(3_000, Command::Pause).unwrap();
        setup.command_at(6_000, Command::Resume).unwrap();
        setup.pass(0, 10_000);
        assert_eq!(setup.session.snapshot().elapsed_ms, 0);
        setup.command_at(20_000, Command::Start).unwrap();
        setup.pass(0, 24_500);
        // As they happened, each on the race clock of its run.
        let times: Vec<_> = passes_of(&setup).iter().map(|pass| pass.0).collect();
        assert_eq!(times, [end, 4.5]);
    }
}

/// A qualifying one at a time on lane 0 is logged by the laps of who
/// drives there, not of the driver the lane is assigned to.
#[test]
fn the_laps_logged_in_a_qualifying_one_at_a_time_are_of_who_drives() {
    use ResultEventKind as K;
    let mut setup = qualifying(
        QualifyingLength::Laps(3),
        QualifyingStyle::OneAtATime { lane: 0 },
    );
    let mut journal = Vec::new();
    setup.command_at(0, Command::Start).unwrap();
    for at in [4_000, 8_000, 12_000] {
        setup.pass(0, at);
    }
    // The run is over; the second one's times are apart from the first's.
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 34_000);
    setup.pass(1, 34_500);
    setup.command_at(35_000, Command::Pause).unwrap();
    setup.command_at(36_000, Command::Resume).unwrap();
    // To the driver who has driven, and to the one driving.
    give(&mut setup, 37_000, 0, PenaltyDto::Laps { laps: 1 });
    give(&mut setup, 38_000, 1, PenaltyDto::Laps { laps: 1 });
    correct(&mut setup, 39_000, 0, CorrectionDto::AdjustLaps { laps: 1 });
    setup.pass(0, 40_000);
    let laps = |session: &Session| -> Vec<_> {
        let events = session.log.events(None);
        let wanted = events
            .iter()
            .filter(|e| !matches!(e.kind, K::PowerOn | K::PowerOff | K::FastestLap));
        wanted.map(|e| (e.kind, e.at_s, e.lap)).collect()
    };
    let expected = [
        (K::Start, 0.0, 1),
        (K::Pass, 4.0, 1),
        (K::Pass, 8.0, 2),
        (K::Pass, 12.0, 3),
        // Given later, but of this run, whose clock stands.
        (K::Penalty, 12.0, 4),
        (K::Correction, 12.0, 4),
        (K::Start, 0.0, 1),
        (K::Pass, 14.0, 1),
        // On a lane nobody drives on.
        (K::Pass, 14.5, 0),
        (K::Pause, 15.0, 2),
        (K::Resume, 16.0, 2),
        (K::Penalty, 18.0, 2),
        (K::Pass, 20.0, 2),
    ];
    assert_eq!(laps(&setup.session), expected);

    // The same again from the journal.
    journal_of(&mut setup, &mut journal);
    let mut again = qualifying(
        QualifyingLength::Laps(3),
        QualifyingStyle::OneAtATime { lane: 0 },
    );
    again.session.offer_recovery(journal, Some(40_000));
    again.session.recover().unwrap();
    assert_eq!(laps(&again.session)[..expected.len()], expected);
}

#[test]
fn penalties_and_corrections_after_a_heat_are_logged_at_its_end() {
    let mut setup = heats_with_clock(RaceClockOnPause::Runs);
    setup.command_at(1_000, Command::Start).unwrap();
    setup.pass(1, 4_000);
    setup.pass(0, 5_000);
    give(&mut setup, 8_000, 0, PenaltyDto::Time { time_ms: 1_000 });
    correct(&mut setup, 9_000, 1, CorrectionDto::AdjustLaps { laps: 1 });
    // Also once the next heat is under way.
    setup.command_at(10_000, Command::Start).unwrap();
    setup.at(11_000);
    setup
        .session
        .give_penalty(1, Some(0), PenaltyDto::Time { time_ms: 1_000 }, None)
        .unwrap();
    setup.at(12_000);
    setup.session.revoke_penalty(Some(0), 0).unwrap();
    let (saved, _) = results(&mut setup);
    let heat = saved
        .iter()
        .rfind(|result| result.kind == ResultKind::Heat)
        .unwrap();
    use ResultEventKind as K;
    let late: Vec<_> = heat
        .events
        .iter()
        .filter(|e| matches!(e.kind, K::Penalty | K::PenaltyRevoked | K::Correction))
        .map(|e| (e.kind, e.at_s))
        .collect();
    assert_eq!(
        late,
        [
            (K::Penalty, 4.0),
            (K::Correction, 4.0),
            (K::Penalty, 4.0),
            (K::PenaltyRevoked, 4.0),
        ]
    );
    let given: Vec<_> = heat.penalties.iter().map(|p| p.at_s).collect();
    assert_eq!(given, [Some(4.0), Some(4.0)]);
    assert_eq!(heat.corrections[0].at_s, Some(4.0));
}

#[test]
fn a_recovered_run_has_the_same_event_log_again() {
    let mut before = with_lights(FalseStart::Report);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    chaos(&mut before, 1, 1_000);
    before.command_at(2_000, Command::Start).unwrap();
    before.pass(0, 3_000);
    tick_at(&mut before, 6_200);
    before.pass(0, 10_000);
    before.pass(0, 10_200);
    before.command_at(11_000, Command::Pause).unwrap();
    before.command_at(12_000, Command::Resume).unwrap();
    tick_at(&mut before, 16_200);
    before.pass(1, 17_000);
    journal_of(&mut before, &mut journal);
    let expected = log_of(&before);

    let mut after = with_lights(FalseStart::Report);
    after.session.offer_recovery(journal, Some(17_000));
    after.session.recover().unwrap();
    let log = log_of(&after);
    assert_eq!(log[..expected.len()], expected[..]);
    use ResultEventKind as K;
    // The crash paused it.
    assert_eq!(
        log[expected.len()..],
        [
            (K::Pause, 10.8, None, None),
            (K::PowerOff, 10.8, None, None)
        ]
    );
}

#[test]
fn an_empty_tank_is_announced_every_lap_but_logged_once_also_after_a_crash() {
    let mut penalised = fuel_profile();
    penalised.rules.fuel.as_mut().unwrap().empty_tank =
        slotpilot_core::EmptyTank::Penalty(Duration::from_secs(5));
    for (profile, kind) in [
        (fuel_profile(), SessionKind::Race),
        (penalised, SessionKind::Race),
        (fuel_profile(), SessionKind::Practice),
    ] {
        let setup = || {
            let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile.clone()]);
            setup.session.select_kind(kind).unwrap();
            setup
        };
        let mut before = setup();
        before.command_at(0, Command::Start).unwrap();
        let warnings = |setup: &mut Setup| {
            setup
                .session
                .take_announcements()
                .iter()
                .filter(|e| matches!(e, AnnouncementDto::FuelEmpty { lane: 0 }))
                .count()
        };
        let lap = |setup: &mut Setup, at: u64, stood: u64| {
            setup.pass(0, at);
            setup.leave(0, at + stood);
            warnings(setup)
        };
        let heard: Vec<_> = [4_000, 8_000, 12_000, 16_000, 16_050, 20_000]
            .map(|at| lap(&mut before, at, 10))
            .into();
        assert_eq!(heard, [0, 0, 1, 1, 0, 1]);
        // Refuels to 20 %, and the next lap empties the tank again.
        assert_eq!(lap(&mut before, 24_000, 3_000), 1);
        assert_eq!(lap(&mut before, 30_000, 10), 1);
        assert_eq!(lap(&mut before, 34_000, 10), 1);
        let empty = |setup: &Setup| -> Vec<f64> {
            log_of(setup)
                .into_iter()
                .filter(|e| e.0 == ResultEventKind::FuelEmpty)
                .map(|e| e.1)
                .collect()
        };
        assert_eq!(empty(&before), [12.0, 30.0]);

        let mut journal = Vec::new();
        journal_of(&mut before, &mut journal);
        let expected = log_of(&before);
        let mut after = setup();
        after.session.offer_recovery(journal, Some(34_010));
        after.session.recover().unwrap();
        assert_eq!(log_of(&after)[..expected.len()], expected[..]);
        assert_eq!(empty(&after), [12.0, 30.0]);
    }
}
