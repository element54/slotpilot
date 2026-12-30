//! Tests of races in heats.

use super::*;

#[test]
fn without_a_meeting_the_snapshot_has_none() {
    let setup = Setup::new(RaceMode::Laps(10));
    assert_eq!(setup.session.snapshot().meeting, None);
}

#[test]
fn a_race_in_heats_shows_its_plan_before_the_start() {
    let setup = meeting(2, 2, rotation(), &[1, 2, 3]);
    let snapshot = setup.session.snapshot();
    let meeting = snapshot.meeting.as_ref().unwrap();
    assert_eq!(
        meeting.format,
        MeetingFormatFile::Rotation {
            rotation: LaneRotationFile::Sequential
        }
    );
    assert_eq!(meeting.order, StartOrder::Manual);
    assert_eq!(meeting.current_heat, None);
    assert_eq!(start_order(&setup), [1, 2, 3]);
    assert_eq!(
        plan(&snapshot),
        [
            vec![(0, 1), (1, 2)],
            vec![(0, 3), (1, 1)],
            vec![(0, 2), (1, 3)]
        ]
    );
    // The lanes show who drives first.
    assert_eq!(lane_drivers(&snapshot), [Some(1), Some(2)]);
    assert_eq!(snapshot.track.lanes[0].car.as_ref().unwrap().id, 10);
}

#[test]
fn a_race_in_heats_needs_drivers() {
    let mut setup = meeting(2, 2, rotation(), &[]);
    setup.session.name_next_run(Some("Club race".to_owned()));
    assert_eq!(
        setup.command_at(0, Command::Start),
        Err(SessionError::NoEntrants)
    );
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    // No run is left behind that a race evening or the log would take
    // for one under way, nor a name for it.
    assert_eq!(setup.session.run_id(), None);
    assert!(setup.session.take_journal_changes().is_empty());
    assert!(setup.session.take_result_changes().is_empty());
    // The name waits for the run that begins.
    assert_eq!(
        setup.session.snapshot().next_run_name.as_deref(),
        Some("Club race")
    );
}

#[test]
fn drivers_are_chosen_once_and_only_in_setup() {
    let mut setup = meeting(2, 2, rotation(), &[1, 2]);
    assert_eq!(
        setup.session.set_entrants(vec![entrant(1), entrant(1)]),
        Err(SessionError::DriverTwice)
    );
    assert_eq!(start_order(&setup), [1, 2]);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.set_entrants(vec![entrant(3)]),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(
        setup.session.set_start_order(StartOrder::Random),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(
        setup.session.draw_start_order(),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn a_random_start_order_stays_until_drawn_again() {
    let mut setup = meeting(2, 2, rotation(), &[1, 2, 3, 4, 5, 6]);
    setup.session.set_start_order(StartOrder::Random).unwrap();
    let drawn = start_order(&setup);
    let mut sorted = drawn.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, [1, 2, 3, 4, 5, 6]);
    assert_eq!(start_order(&setup), drawn, "the draw stays");
    // A new driver joins the draw; everyone is still there.
    let mut entrants: Vec<_> = drawn.iter().copied().map(entrant).collect();
    entrants.push(entrant(7));
    setup.session.set_entrants(entrants).unwrap();
    let mut sorted = start_order(&setup);
    sorted.sort_unstable();
    assert_eq!(sorted, [1, 2, 3, 4, 5, 6, 7]);
    setup.session.draw_start_order().unwrap();
    assert_eq!(start_order(&setup).len(), 7);
    assert_eq!(
        setup.session.snapshot().meeting.unwrap().order,
        StartOrder::Random
    );
}

#[test]
fn the_start_order_can_come_from_the_last_qualifying() {
    let mut setup = meeting(2, 2, rotation(), &[3, 1, 2]);
    setup
        .session
        .set_start_order(StartOrder::Qualifying)
        .unwrap();
    // No qualifying yet: the chosen order.
    assert!(!setup.session.snapshot().meeting.unwrap().qualifying_result);
    assert_eq!(start_order(&setup), [3, 1, 2]);

    // Drivers 1 and 2 qualify; driver 3 comes later.
    setup
        .session
        .set_entrants(vec![entrant(1), entrant(2)])
        .unwrap();
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 5_000);
    setup.command_at(6_000, Command::End).unwrap();
    setup.command_at(7_000, Command::BackToSetup).unwrap();
    setup.session.select_kind(SessionKind::Race).unwrap();
    setup
        .session
        .set_entrants(vec![entrant(3), entrant(1), entrant(2)])
        .unwrap();

    // Driver 2 moved up to lane 0 and was faster than driver 1, who kept
    // lane 1; driver 3 did not qualify and goes last.
    assert!(setup.session.snapshot().meeting.unwrap().qualifying_result);
    assert_eq!(start_order(&setup), [2, 1, 3]);

    // Thrown away, the next one leaves no order, nor the one before.
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.session.place_entrant(3, None).unwrap();
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 14_000);
    setup.command_at(16_000, Command::End).unwrap();
    setup.command_at(17_000, Command::Discard).unwrap();
    setup.session.select_kind(SessionKind::Race).unwrap();
    let meeting = setup.session.snapshot().meeting.unwrap();
    assert!(!meeting.qualifying_result);
    assert_eq!(meeting.order, StartOrder::Qualifying);
    assert_eq!(start_order(&setup), [3, 1, 2]);
}

#[test]
fn a_race_in_heats_runs_heat_by_heat() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.kind, SessionKind::Race);
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.meeting.as_ref().unwrap().current_heat, Some(0));
    assert_eq!(lane_drivers(&snapshot), [Some(1), Some(2)]);

    setup.pass(1, 3_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.standings[0].lane, 1);
    assert!(snapshot.standings[0].finished);
    setup.pass(0, 3_500);

    // Between heats: the last heat stays on show until the next starts
    // (or the start lights count down to it).
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    assert_eq!(snapshot.elapsed_ms, 0);
    let meeting = snapshot.meeting.as_ref().unwrap();
    assert_eq!(meeting.current_heat, Some(1));
    assert!(meeting.heats[0].driven);
    assert_eq!(lane_drivers(&snapshot), [Some(1), Some(2)]);
    assert_eq!(laps_by_lane(&snapshot), [(1, 1), (0, 1)]);
    assert!(snapshot.standings.iter().all(|s| s.finished));
    let overall: Vec<_> = meeting
        .standings
        .iter()
        .map(|s| (s.driver, s.laps))
        .collect();
    assert_eq!(overall, [(2, 1), (1, 1), (3, 0)]);

    setup.command_at(10_000, Command::Start).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(lane_drivers(&snapshot), [Some(3), Some(1)]);
    assert_eq!(laps_by_lane(&snapshot), [(0, 0), (1, 0)]);
    setup.pass(0, 13_000);
    setup.pass(1, 14_000);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 23_000);
    setup.pass(1, 24_000);

    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    let meeting = snapshot.meeting.unwrap();
    assert_eq!(meeting.current_heat, None);
    let overall: Vec<_> = meeting
        .standings
        .iter()
        .map(|s| (s.driver, s.laps, s.time_ms, s.heats))
        .collect();
    assert_eq!(
        overall,
        [(2, 2, 6_000, 2), (3, 2, 7_000, 2), (1, 2, 7_500, 2)]
    );
    assert_eq!(meeting.rounds.len(), 1);
    assert_eq!(meeting.rounds[0].round, RoundDto::Heats);
}

#[test]
fn the_end_of_the_last_heat_names_the_overall_winner() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_000);
    setup.pass(0, 3_500);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 13_000);
    setup.pass(1, 14_000);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.pass(0, 23_000);
    setup.pass(1, 24_000);

    let events = setup.session.take_announcements();
    // Same heats as in `a_race_in_heats_runs_heat_by_heat`: driver 2
    // wins overall, while driver 3 wins the last heat.
    let winner = events.iter().find_map(|e| match e {
        AnnouncementDto::MeetingOver { winner } => Some(winner.as_ref().map(|d| d.id)),
        _ => None,
    });
    assert_eq!(winner, Some(Some(2)), "{events:?}");
    assert!(!events.iter().any(|e| matches!(
        e,
        AnnouncementDto::RaceOver { .. } | AnnouncementDto::HeatOver { .. }
    )));
}

#[test]
fn passes_between_heats_and_after_the_last_announce_nothing() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2]);
    let mut journal = Vec::new();
    let ends = |setup: &mut Setup| -> Vec<AnnouncementDto> {
        let mut events = setup.session.take_announcements();
        events.retain(|e| {
            matches!(
                e,
                AnnouncementDto::HeatOver { .. } | AnnouncementDto::MeetingOver { .. }
            )
        });
        events
    };
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_000);
    setup.pass(0, 3_500);
    assert_eq!(ends(&mut setup), [AnnouncementDto::HeatOver { heat: 1 }]);
    let log = log_of(&setup);
    // The cars roll on over the line.
    for (lane, at) in [(0, 6_000), (1, 6_500), (0, 9_000)] {
        setup.pass(lane, at);
        assert_eq!(setup.session.take_announcements(), []);
    }
    assert_eq!(log_of(&setup), log);

    // Replayed, the passes leave the same race.
    journal_of(&mut setup, &mut journal);
    let mut after = meeting(2, 1, rotation(), &[1, 2]);
    after.session.offer_recovery(journal, Some(9_000));
    after.session.recover().unwrap();
    assert_eq!(after.session.snapshot(), setup.session.snapshot());
    assert_eq!(log_of(&after), log);
    assert_eq!(after.session.take_announcements(), []);

    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 13_000);
    assert_eq!(ends(&mut setup), []);
    setup.pass(1, 14_000);
    let end = ends(&mut setup);
    assert!(
        matches!(end[..], [AnnouncementDto::MeetingOver { .. }]),
        "{end:?}"
    );
    for (lane, at) in [(0, 16_000), (1, 17_000)] {
        setup.pass(lane, at);
        assert_eq!(setup.session.take_announcements(), []);
    }
}

#[test]
fn a_penalty_or_correction_that_ends_a_heat_announces_its_end_once() {
    let ends = |setup: &mut Setup| -> Vec<AnnouncementDto> {
        let mut events = setup.session.take_announcements();
        events.retain(|e| {
            matches!(
                e,
                AnnouncementDto::HeatOver { .. } | AnnouncementDto::MeetingOver { .. }
            )
        });
        events
    };
    let mut setup = meeting(2, 2, rotation(), &[1, 2]);
    let mut journal = Vec::new();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 1_500);
    setup.pass(1, 3_000);
    give(&mut setup, 3_200, 1, PenaltyDto::Time { time_ms: 1_000 });
    assert_eq!(ends(&mut setup), [], "driver 1 still races");
    // The last driver still racing is disqualified.
    give(&mut setup, 3_500, 0, PenaltyDto::Disqualified);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    assert_eq!(ends(&mut setup), [AnnouncementDto::HeatOver { heat: 1 }]);
    // Another penalty for the heat driven ends nothing.
    give(&mut setup, 4_000, 1, PenaltyDto::Disqualified);
    assert_eq!(ends(&mut setup), []);

    // Replayed, the log is the same.
    journal_of(&mut setup, &mut journal);
    let mut after = meeting(2, 2, rotation(), &[1, 2]);
    after.session.offer_recovery(journal, Some(4_000));
    after.session.recover().unwrap();
    assert_eq!(after.session.snapshot(), setup.session.snapshot());
    assert_eq!(log_of(&after), log_of(&setup));

    // The last heat, over by a correction that finds a missed lap: the
    // end of the whole race.
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 11_500);
    setup.pass(1, 12_800);
    setup.pass(0, 13_000);
    assert_eq!(ends(&mut setup), []);
    correct(&mut setup, 14_000, 1, CorrectionDto::SplitLap { lap: 1 });
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    let end = ends(&mut setup);
    assert!(
        matches!(end[..], [AnnouncementDto::MeetingOver { .. }]),
        "{end:?}"
    );
}

#[test]
fn passes_after_any_other_run_announce_nothing() {
    // One lap each; qualifying one at a time has two runs.
    let mut profile = race_profile("r", RaceMode::Laps(1));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    profile.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(5));
    for kind in [
        SessionKind::Practice,
        SessionKind::Qualifying,
        SessionKind::Race,
    ] {
        let mut setup = with_profile(profile.clone());
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(kind).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        if kind == SessionKind::Qualifying {
            assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
            assert!(!setup.session.take_announcements().is_empty());
            setup.pass(0, 6_000);
            assert_eq!(setup.session.take_announcements(), []);
            setup.command_at(7_000, Command::Start).unwrap();
            setup.pass(0, 10_000);
        } else {
            setup.pass(1, 10_000);
        }
        // Practice ends with the first pass after its time.
        setup.pass(0, 11_000);
        setup.pass(1, 11_500);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over, "{kind:?}");
        setup.session.take_announcements();
        setup.pass(0, 14_000);
        setup.pass(1, 14_500);
        assert_eq!(setup.session.take_announcements(), [], "{kind:?}");
    }
}

#[test]
fn ending_a_race_in_heats_early_names_the_overall_winner() {
    let mut setup = meeting(2, 5, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_000);
    setup.session.take_announcements();
    setup.command_at(4_000, Command::End).unwrap();
    let events = setup.session.take_announcements();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AnnouncementDto::MeetingOver { winner: Some(d) } if d.id == 2)),
        "{events:?}"
    );
}

#[test]
fn race_control_ends_or_discards_a_heat_and_ends_the_race() {
    let mut setup = meeting(2, 5, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.command_at(4_000, Command::Pause).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    setup.command_at(5_000, Command::Resume).unwrap();
    setup.command_at(6_000, Command::EndRun).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    assert_eq!(snapshot.meeting.as_ref().unwrap().current_heat, Some(1));
    assert_eq!(
        setup.command_at(6_000, Command::DiscardHeat),
        Err(SessionError::NotAllowed)
    );

    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 13_000);
    setup.command_at(14_000, Command::DiscardHeat).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    let meeting = snapshot.meeting.as_ref().unwrap();
    assert_eq!(meeting.current_heat, Some(1), "the heat is driven again");
    assert!(!meeting.heats[1].driven);
    let laps: Vec<_> = meeting
        .standings
        .iter()
        .map(|s| (s.driver, s.laps))
        .collect();
    assert_eq!(laps, [(1, 1), (2, 0), (3, 0)]);

    setup.command_at(20_000, Command::End).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert_eq!(
        setup.command_at(21_000, Command::Start),
        Err(SessionError::NotAllowed)
    );
    setup.command_at(22_000, Command::Discard).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
}

#[test]
fn restarting_a_race_in_heats_begins_with_the_first_heat() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_000);
    setup.command_at(5_000, Command::Restart).unwrap();
    // Back to setup with the same drivers; race control starts again.
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    assert_eq!(start_order(&setup), [1, 2, 3]);
    setup.session.take_announcements();
    setup.command_at(6_000, Command::Start).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.meeting.unwrap().current_heat, Some(0));
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::RaceRestarted)
    );
}

#[test]
fn the_best_of_the_heats_drive_the_final() {
    let format = MeetingFormat::HeatsAndFinal {
        seeding: GroupSeeding::Consecutive,
        heat_rotation: None,
        finalists: None,
        final_rotation: None,
    };
    let mut setup = meeting(2, 1, format, &[1, 2, 3, 4]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 4_000);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(1, 12_500);
    setup.pass(0, 13_500);
    let snapshot = setup.session.snapshot();
    let meeting = snapshot.meeting.as_ref().unwrap();
    assert_eq!(meeting.heats.len(), 3);
    assert_eq!(meeting.heats[2].round, RoundDto::Final);
    // Driver 4 (2.5 s) and driver 1 (3 s) reach the final.
    assert_eq!(plan(&snapshot)[2], [(0, 4), (1, 1)]);
    assert_eq!(meeting.rounds.len(), 2);
    assert_eq!(meeting.rounds[1].round, RoundDto::Final);
    let finalists: Vec<_> = meeting
        .standings
        .iter()
        .map(|s| (s.driver, s.finalist))
        .collect();
    assert_eq!(finalists, [(4, true), (1, true), (3, false), (2, false)]);
}

#[test]
fn heat_announcements_name_track_lanes() {
    let mut setup = meeting(3, 1, rotation(), &[1, 2]);
    let snapshot = setup.session.snapshot();
    // In the second heat, the drivers sit on other lanes than the
    // first lanes of the track.
    let second = plan(&snapshot)[1].clone();
    let last_lane = second.last().unwrap().0;
    assert_eq!(second.len(), 2);
    assert_ne!(last_lane, 1);

    setup.command_at(0, Command::Start).unwrap();
    for (lane, _) in plan(&snapshot)[0].clone() {
        setup.pass(lane, 3_000);
    }
    let events = setup.session.take_announcements();
    assert!(events.contains(&AnnouncementDto::HeatOver { heat: 1 }));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AnnouncementDto::RaceOver { .. })),
        "a heat is not the end of the race: {events:?}"
    );
    setup.command_at(10_000, Command::Start).unwrap();
    // One lap per heat: everybody is on the final lap from the start.
    assert_eq!(
        setup.session.take_announcements(),
        [
            AnnouncementDto::RaceStarted,
            AnnouncementDto::FinalLap { lane: 1 },
            AnnouncementDto::FinalLap { lane: last_lane },
        ]
    );
    setup.pass(last_lane, 13_000);
    assert_eq!(
        setup.session.take_announcements(),
        [
            AnnouncementDto::LapCompleted {
                lane: last_lane,
                lap: 1,
                time_ms: 3_000
            },
            AnnouncementDto::Finished {
                lane: last_lane,
                position: 1
            },
        ]
    );
    setup.command_at(14_000, Command::DiscardHeat).unwrap();
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::HeatDiscarded { heat: 2 }]
    );
}
