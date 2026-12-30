//! Tests of running practice, qualifying, races and mini races to their
//! end.

use super::*;

fn best_laps(snapshot: &Snapshot) -> Vec<(usize, Option<u64>)> {
    snapshot
        .standings
        .iter()
        .map(|s| (s.lane, s.best_lap_ms))
        .collect()
}

#[test]
fn the_kind_is_chosen_before_the_start() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    assert_eq!(setup.session.snapshot().kind, SessionKind::Race);
    setup.session.select_kind(SessionKind::Practice).unwrap();
    assert_eq!(setup.session.snapshot().kind, SessionKind::Practice);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.select_kind(SessionKind::Race),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn practice_ranks_by_best_lap_and_runs_until_race_control_ends_it() {
    let mut setup = with_profile(race_profile("r", RaceMode::Laps(2)));
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 5_000);
    setup.pass(1, 4_000);
    setup.pass(0, 8_000);
    // More laps than the race profile's goal: practice goes on.
    setup.pass(0, 11_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.kind, SessionKind::Practice);
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(best_laps(&snapshot), [(0, Some(3_000)), (1, Some(4_000))]);
    assert_eq!(
        snapshot.practice,
        PracticeDto {
            ranking: RankingDto::BestLap,
            time_limit_ms: None,
            standings: Vec::new(),
        }
    );
    setup.command_at(12_000, Command::End).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    // The start, best laps and the end, but no lap times: the very
    // first lap only sets the mark.
    assert_eq!(
        setup.session.take_announcements(),
        [
            AnnouncementDto::RaceStarted,
            AnnouncementDto::FastestLap {
                lane: 1,
                time_ms: 4_000
            },
            AnnouncementDto::PersonalBest {
                lane: 0,
                time_ms: 3_000
            },
            AnnouncementDto::FastestLap {
                lane: 0,
                time_ms: 3_000
            },
            AnnouncementDto::RaceOver { winner: Some(0) },
        ]
    );
}

#[test]
fn practice_and_qualifying_announce_pauses_and_discarding() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(1_000, Command::Pause).unwrap();
    setup.command_at(2_000, Command::Resume).unwrap();
    setup.command_at(3_000, Command::Discard).unwrap();
    assert_eq!(
        setup.session.take_announcements(),
        [
            AnnouncementDto::RaceStarted,
            AnnouncementDto::RacePaused,
            AnnouncementDto::RaceResumed,
            AnnouncementDto::RaceDiscarded,
        ]
    );

    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(4_000, Command::Start).unwrap();
    setup.command_at(5_000, Command::Restart).unwrap();
    setup.command_at(6_000, Command::Start).unwrap();
    setup.command_at(7_000, Command::Pause).unwrap();
    assert_eq!(
        setup.session.take_announcements(),
        [
            AnnouncementDto::RaceStarted,
            AnnouncementDto::RaceRestarted,
            AnnouncementDto::RacePaused,
        ]
    );
}

#[test]
fn practice_announces_its_time_running_out() {
    let mut profile = race_profile("r", RaceMode::Laps(2));
    profile.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(10));
    let mut setup = with_profile(profile);
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    tick_at(&mut setup, 9_999);
    assert_eq!(setup.session.take_announcements(), []);
    tick_at(&mut setup, 10_000);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::TimeUp]
    );
}

/// Each lane's recent laps and best lap before the last, by lane.
fn recent_laps(snapshot: &Snapshot) -> Vec<(usize, Vec<u64>, Option<u64>)> {
    let mut laps: Vec<_> = snapshot
        .standings
        .iter()
        .map(|s| (s.lane, s.recent_laps_ms.clone(), s.previous_best_lap_ms))
        .collect();
    laps.sort_by_key(|(lane, _, _)| *lane);
    laps
}

#[test]
fn standings_carry_the_recent_laps_and_the_best_before_the_last() {
    let mut setup = Setup::new(RaceMode::Laps(20));
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        recent_laps(&setup.session.snapshot()),
        [(0, vec![], None), (1, vec![], None)]
    );
    // Lane 0 laps 3.0, 2.5, 2.8; lane 1 one lap of 4.0.
    setup.pass(0, 3_000);
    setup.pass(1, 4_000);
    setup.pass(0, 5_500);
    setup.pass(0, 8_300);
    assert_eq!(
        recent_laps(&setup.session.snapshot()),
        [
            (0, vec![3_000, 2_500, 2_800], Some(2_500)),
            (1, vec![4_000], None)
        ]
    );
}

/// Each lane's best lap and its number, by lane.
fn best_numbers(snapshot: &Snapshot) -> Vec<(usize, Option<u64>, Option<usize>)> {
    let mut laps: Vec<_> = snapshot
        .standings
        .iter()
        .map(|s| (s.lane, s.best_lap_ms, s.best_lap_number))
        .collect();
    laps.sort_by_key(|(lane, _, _)| *lane);
    laps
}

#[test]
fn standings_carry_the_number_of_the_best_lap() {
    for kind in [
        SessionKind::Practice,
        SessionKind::Qualifying,
        SessionKind::Race,
    ] {
        let mut setup = Setup::new(RaceMode::Laps(20));
        setup.session.select_kind(kind).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        // In qualifying the first pass only starts the clock.
        assert_eq!(
            best_numbers(&setup.session.snapshot()),
            [(0, None, None), (1, None, None)]
        );
        let mut at = 0;
        // Of equal laps the first is the best; more than six follow it.
        for time in [3_000, 2_500, 2_800, 2_500, 2_900, 2_900, 2_900, 2_900] {
            at += time;
            setup.pass(0, at);
        }
        let best = best_numbers(&setup.session.snapshot());
        assert_eq!(best[0], (0, Some(2_500), Some(2)), "{kind:?}");
        assert_eq!(best[1], (1, None, None));
    }
}

#[test]
fn a_correction_and_a_recovery_keep_the_number_of_the_best_lap_right() {
    let mut setup = Setup::new(RaceMode::Laps(20));
    setup.command_at(0, Command::Start).unwrap();
    for at in [3_000, 5_000, 7_900, 10_700] {
        setup.pass(0, at);
    }
    let best = |setup: &Setup| best_numbers(&setup.session.snapshot())[0];
    assert_eq!(best(&setup), (0, Some(2_000), Some(2)));
    // The short lap was no lap: it goes into the one after it.
    correct(&mut setup, 11_000, 0, CorrectionDto::RemoveLap { lap: 2 });
    assert_eq!(best(&setup), (0, Some(2_800), Some(3)));
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let mut after = Setup::new(RaceMode::Laps(20));
    after.session.offer_recovery(journal, Some(11_100));
    after.session.recover().unwrap();
    assert_eq!(best(&after), (0, Some(2_800), Some(3)));
}

#[test]
fn only_the_last_six_laps_are_sent() {
    let mut setup = Setup::new(RaceMode::Laps(20));
    setup.command_at(0, Command::Start).unwrap();
    // Laps of 2.0, 2.1, 2.2, … 2.7 s on lane 0.
    let mut at = 0;
    for lap in 0..8 {
        at += 2_000 + lap * 100;
        setup.pass(0, at);
    }
    let laps = recent_laps(&setup.session.snapshot());
    assert_eq!(
        laps[0],
        (
            0,
            vec![2_200, 2_300, 2_400, 2_500, 2_600, 2_700],
            Some(2_000)
        )
    );
}

#[test]
fn qualifying_standings_carry_the_recent_laps() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    setup.pass(1, 7_500);
    assert_eq!(
        recent_laps(&setup.session.snapshot()),
        [(0, vec![], None), (1, vec![4_000, 3_500], Some(4_000))]
    );
}

#[test]
fn heats_carry_the_recent_laps_by_track_lane() {
    let mut setup = meeting(2, 2, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_000);
    setup.pass(0, 3_500);
    assert_eq!(
        recent_laps(&setup.session.snapshot()),
        [(0, vec![3_500], None), (1, vec![3_000], None)]
    );
    setup.pass(1, 5_000);
    setup.pass(0, 7_500);
    // Between heats, the result of the last heat.
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    assert_eq!(
        recent_laps(&snapshot),
        [
            (0, vec![3_500, 4_000], Some(3_500)),
            (1, vec![3_000, 2_000], Some(3_000))
        ]
    );
}

#[test]
fn simultaneous_qualifying_ranks_everyone_by_best_lap() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.qualifying.run, [0, 1]);
    assert_eq!(snapshot.qualifying.lane, None);
    setup.pass(0, 5_000);
    setup.pass(1, 4_500);
    setup.at(6_000);
    assert_eq!(setup.session.snapshot().elapsed_ms, 6_000);
    setup.command_at(6_000, Command::EndRun).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    assert_eq!(best_laps(&snapshot), [(1, Some(4_500)), (0, Some(5_000))]);
}

#[test]
fn qualifying_one_at_a_time_runs_the_drivers_after_another_on_one_lane() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    assert_eq!(setup.session.snapshot().qualifying.lane, Some(0));

    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().qualifying.run, [0]);
    setup.session.take_announcements();
    setup.pass(0, 4_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    assert_eq!(snapshot.qualifying.run, [1]);
    assert_eq!(snapshot.elapsed_ms, 0);
    // Drivers are named by the lane whose driver they are.
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::QualifyingRunOver {
            lane: 0,
            position: 1
        }]
    );

    // The second driver also drives on lane 0.
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(1, 13_000);
    setup.pass(0, 13_500);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    assert_eq!(best_laps(&snapshot), [(1, Some(3_500)), (0, Some(4_000))]);
    assert_eq!(
        setup.session.take_announcements(),
        [
            AnnouncementDto::RaceStarted,
            AnnouncementDto::FastestLap {
                lane: 1,
                time_ms: 3_500
            },
            AnnouncementDto::QualifyingRunOver {
                lane: 1,
                position: 1
            },
            AnnouncementDto::RaceOver { winner: Some(1) },
        ]
    );
}

/// The lanes whose drivers the snapshot says have finished.
fn finished(setup: &Setup) -> Vec<usize> {
    let snapshot = setup.session.snapshot();
    let mut lanes: Vec<_> = snapshot
        .standings
        .iter()
        .filter(|s| s.finished)
        .map(|s| s.lane)
        .collect();
    lanes.sort();
    lanes
}

#[test]
fn simultaneous_qualifying_says_who_has_finished_and_announces_no_finish() {
    for length in [
        QualifyingLength::Laps(2),
        QualifyingLength::Time(Duration::from_secs(7)),
    ] {
        let mut setup = qualifying(length, QualifyingStyle::Simultaneous);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 5_000);
        assert!(finished(&setup).is_empty());
        setup.pass(0, 8_000);
        assert_eq!(finished(&setup), [0]);
        // Race control ends the run: the other driver had not finished.
        setup.command_at(9_000, Command::EndRun).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        assert_eq!(finished(&setup), [0]);
        let announced = setup.session.take_announcements();
        assert!(
            !announced
                .iter()
                .any(|a| matches!(a, AnnouncementDto::Finished { .. })),
            "{announced:?}"
        );
        let (saved, _) = results(&mut setup);
        let saved: Vec<_> = saved[0].entries.iter().map(|e| e.finished).collect();
        assert_eq!(saved, [true, false]);
    }
}

#[test]
fn one_at_a_time_drivers_stay_finished_also_after_a_crash() {
    let start = || {
        let style = QualifyingStyle::OneAtATime { lane: 0 };
        qualifying(QualifyingLength::Laps(1), style)
    };
    let mut before = start();
    before.command_at(0, Command::Start).unwrap();
    assert!(finished(&before).is_empty());
    before.pass(0, 4_000);
    assert_eq!(finished(&before), [0], "the next driver is still to come");
    before.command_at(10_000, Command::Start).unwrap();
    before.at(11_000);
    assert_eq!(finished(&before), [0]);

    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);
    let mut after = start();
    after.session.offer_recovery(journal, Some(11_000));
    after.session.recover().unwrap();
    assert_eq!(finished(&after), [0]);
    after.command_at(500, Command::Resume).unwrap();
    after.pass(0, 4_500);
    assert_eq!(after.session.snapshot().state, RaceStatus::Over);
    assert_eq!(finished(&after), [0, 1]);
}

/// The pit stops on the one lane go by who drives on it, not by the
/// driver assigned to it, who has finished.
#[test]
fn a_later_driver_still_makes_pit_stops_on_the_qualifying_lane() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    let mut setup = Setup::with(vec![refuel_track()], vec![profile]);
    setup
        .session
        .set_lane_entries(vec![driver(0), driver(1), LaneEntry::default()]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.refuel_enter(0, 11_000);
    setup.refuel_exit(0, 14_000);
    let snapshot = setup.session.snapshot();
    let stops = |lane| {
        let standing = snapshot.standings.iter().find(|s| s.lane == lane);
        standing.map(|s| s.pit_stops)
    };
    assert_eq!((stops(0), stops(1)), (Some(0), Some(1)));
}

/// Whatever happens to the driver on the one lane is announced by the lane
/// whose driver they are, as the standings have them.
#[test]
fn events_of_a_qualifying_one_at_a_time_name_who_drives() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_lights = Some(lights(FalseStart::Report));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    let mut setup = Setup::with(vec![refuel_track()], vec![profile]);
    setup.session.hold = || 0.0;
    // Lane 1 has no driver, so lane 2's is the first.
    setup
        .session
        .set_lane_entries(vec![LaneEntry::default(), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    let named = |setup: &mut Setup| -> Vec<_> {
        let events = setup.session.take_announcements();
        let lane = |event| match event {
            AnnouncementDto::FalseStart { lane, .. } => Some(("false start", lane)),
            AnnouncementDto::PitStop { lane, .. } => Some(("pit stop", lane)),
            AnnouncementDto::Penalty { lane, .. } => Some(("penalty", lane)),
            _ => None,
        };
        events.into_iter().filter_map(lane).collect()
    };
    // Before the first run, and in its countdown to resume.
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 2_000);
    assert_eq!(named(&mut setup), [("false start", 1)]);
    tick_at(&mut setup, 4_200);
    setup.refuel_enter(0, 5_000);
    setup.refuel_exit(0, 9_000);
    assert_eq!(named(&mut setup), [("pit stop", 1)]);
    give(&mut setup, 10_000, 1, PenaltyDto::Laps { laps: 1 });
    assert_eq!(named(&mut setup), [("penalty", 1)]);
    // Also of a driver who has driven, between the runs and after them.
    setup.pass(0, 12_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    give(&mut setup, 13_000, 1, PenaltyDto::Disqualified);
    assert_eq!(named(&mut setup), [("penalty", 1)]);
}

/// A false start before a later run is of who drives in it.
#[test]
fn a_false_start_before_a_later_qualifying_run_names_the_next_driver() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_lights = Some(lights(FalseStart::Abort));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    profile.penalties.false_start = Some(Penalty::Laps(1));
    let mut setup = with_profile(profile);
    setup.session.hold = || 0.0;
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.pass(0, 8_000);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.pass(0, 11_000);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::FalseStart {
            lane: 1,
            aborted: true
        }]
    );
    // And so is its penalty, once the run starts.
    setup.command_at(20_000, Command::Start).unwrap();
    tick_at(&mut setup, 24_200);
    let snapshot = setup.session.snapshot();
    let penalized: Vec<_> = snapshot.penalties.iter().map(|p| p.lane).collect();
    assert_eq!(penalized, [1]);
    let announced = setup.session.take_announcements();
    let penalty = announced.iter().find_map(|event| match event {
        AnnouncementDto::Penalty { lane, .. } => Some(*lane),
        _ => None,
    });
    assert_eq!(penalty, Some(1));
}

#[test]
fn qualifying_one_at_a_time_without_drivers_runs_every_lane() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying.style = QualifyingStyle::OneAtATime { lane: 1 };
    let mut setup = with_profile(profile);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().qualifying.run, [0]);
}

#[test]
fn qualifying_on_a_lane_the_track_does_not_have_is_refused() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying.style = QualifyingStyle::OneAtATime { lane: 5 };
    let mut setup = with_profile(profile);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    assert_eq!(
        setup.command_at(0, Command::Start),
        Err(SessionError::UnknownLane)
    );
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
}

#[test]
fn ending_a_run_is_only_for_qualifying() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.command_at(1, Command::EndRun),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn races_collect_announcements_until_they_are_taken() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    assert_eq!(
        setup.session.take_announcements(),
        [
            AnnouncementDto::RaceStarted,
            AnnouncementDto::LapCompleted {
                lane: 0,
                lap: 1,
                time_ms: 4_000
            }
        ]
    );
    assert_eq!(setup.session.take_announcements(), []);
    setup.command_at(5_000, Command::Discard).unwrap();
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::RaceDiscarded]
    );
}

#[test]
fn race_control_sets_up_the_next_race_once_one_is_over() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    assert_eq!(
        setup.session.command(Command::BackToSetup),
        Err(SessionError::NotAllowed),
        "nothing to leave in setup"
    );
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.command_at(1_000, Command::BackToSetup),
        Err(SessionError::NotAllowed),
        "a running race is ended or discarded first"
    );
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    setup.session.take_announcements();

    setup.command_at(5_000, Command::BackToSetup).unwrap();
    assert!(setup.session.in_setup());
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    assert_eq!(
        setup.session.take_announcements(),
        [],
        "the race was not abandoned"
    );
}

#[test]
fn practice_and_qualifying_also_go_back_to_setup_once_over() {
    for kind in [SessionKind::Practice, SessionKind::Qualifying] {
        let mut setup = Setup::new(RaceMode::Laps(1));
        setup.session.select_kind(kind).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(1_000, Command::End).unwrap();
        setup.command_at(2_000, Command::BackToSetup).unwrap();
        assert!(setup.session.in_setup(), "{kind:?}");
    }
}

#[test]
fn a_race_in_heats_goes_back_to_setup_once_over() {
    let mut setup = meeting(2, 5, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.command_at(1_000, Command::BackToSetup),
        Err(SessionError::NotAllowed)
    );
    setup.command_at(2_000, Command::End).unwrap();
    setup.command_at(3_000, Command::BackToSetup).unwrap();
    assert!(setup.session.in_setup());
}

#[test]
fn the_end_of_a_time_race_is_announced_as_time_passes() {
    let mut setup = Setup::new(RaceMode::Time(Duration::from_secs(60)));
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.at(60_100);
    setup.session.tick();
    assert_eq!(
        setup.session.take_announcements().first(),
        Some(&AnnouncementDto::TimeUp)
    );
}

#[test]
fn passes_before_the_start_are_ignored() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.pass(0, 4_000);
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
}

#[test]
fn passes_on_lanes_the_track_does_not_have_are_ignored() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(5, 4_000);
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
}

#[test]
fn the_race_starts_at_the_controller_time() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    assert_eq!(setup.command_at(10_000, Command::Start), Ok(()));
    setup.pass(0, 14_000);
    setup.at(15_500);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.elapsed_ms, 5_500);
    let leader = &snapshot.standings[0];
    assert_eq!((leader.lane, leader.laps), (0, 1));
    assert_eq!(leader.last_lap_ms, Some(4_000));
    assert_eq!(leader.best_lap_ms, Some(4_000));
    assert_eq!(snapshot.standings[1].gap, Some(GapDto::Laps { laps: 1 }));
}

#[test]
fn gaps_on_the_same_lap_are_times() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 4_700);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.standings[1].gap, Some(GapDto::Time { ms: 700 }));
}

#[test]
fn finished_drivers_are_marked() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    let snapshot = setup.session.snapshot();
    assert!(snapshot.standings[0].finished);
    assert_eq!(snapshot.state, RaceStatus::Running);
}

/// A race of 2 laps on four lanes, drivers on lanes 0 and 1 only.
fn two_of_four_driven(kind: SessionKind) -> Setup {
    let mut setup = Setup::with(
        vec![track_profile("a", 4)],
        vec![race_profile("r", RaceMode::Laps(2))],
    );
    setup.session.select_kind(kind).unwrap();
    if kind == SessionKind::Mini {
        setup.session.set_mini(mini(2, None, false)).unwrap();
    }
    let empty = LaneEntry::default();
    setup
        .session
        .set_lane_entries(vec![driver(0), driver(1), empty.clone(), empty]);
    setup.command_at(0, Command::Start).unwrap();
    // A car without a driver drives along on lane 2.
    for (lane, at) in [(0, 4_000), (1, 4_500), (2, 4_700), (0, 8_000), (1, 8_500)] {
        setup.pass(lane, at);
    }
    setup
}

#[test]
fn a_race_ends_once_every_lane_with_a_driver_has_finished() {
    for kind in [SessionKind::Race, SessionKind::Mini] {
        let setup = two_of_four_driven(kind);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over, "{kind:?}");
    }
}

#[test]
fn a_car_on_a_lane_without_a_driver_never_leads() {
    let new = || {
        let mut profile = race_profile("r", RaceMode::Laps(3));
        profile.rules.finish_rule = FinishRule::AfterLeader;
        let mut setup = Setup::with(vec![track_profile("a", 3)], vec![profile]);
        setup
            .session
            .set_lane_entries(vec![driver(0), driver(1), LaneEntry::default()]);
        setup
    };
    let standings = |setup: &Setup| -> Vec<(usize, bool)> {
        let snapshot = setup.session.snapshot();
        snapshot
            .standings
            .iter()
            .map(|s| (s.lane, s.finished))
            .collect()
    };
    let mut setup = new();
    setup.command_at(0, Command::Start).unwrap();
    // A car without a driver drives ahead on lane 2, 3 laps by 6 s.
    for (lane, at) in [(2, 2_000), (2, 4_000), (0, 4_500), (1, 5_000), (2, 6_000)] {
        setup.pass(lane, at);
    }
    setup.pass(0, 9_000);
    assert_eq!(standings(&setup), [(0, false), (1, false), (2, false)]);
    // Begun by a version that let it lead, it is replayed so: its
    // finish made everyone finish at their next pass.
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let mut after = new();
    after
        .session
        .offer_recovery(raced_by(&journal, 5), Some(9_000));
    after.session.recover().unwrap();
    assert_eq!(standings(&after), [(2, true), (0, true), (1, false)]);
}

/// A simultaneous qualifying of 2 laps on four lanes, drivers on lanes
/// 0 and 1 only, both done.
fn two_of_four_qualify() -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(2),
        style: QualifyingStyle::Simultaneous,
    };
    let mut setup = Setup::with(vec![track_profile("a", 4)], vec![profile]);
    let empty = LaneEntry::default();
    setup
        .session
        .set_lane_entries(vec![driver(0), driver(1), empty.clone(), empty]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    // A car without a driver drives along on lane 2.
    for (lane, at) in [(0, 4_000), (1, 4_500), (2, 4_700), (0, 8_000), (1, 8_500)] {
        setup.pass(lane, at);
    }
    setup
}

#[test]
fn a_simultaneous_qualifying_ends_once_every_lane_with_a_driver_has_finished() {
    let mut setup = two_of_four_qualify();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    let lanes: Vec<usize> = snapshot.standings.iter().map(|s| s.lane).collect();
    assert_eq!(lanes, [0, 1]);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved[0].entries.len(), 2);
    // With no driver on any lane, every lane qualifies.
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::Simultaneous,
    };
    let mut nobody = with_profile(profile);
    nobody.session.select_kind(SessionKind::Qualifying).unwrap();
    nobody.command_at(0, Command::Start).unwrap();
    nobody.pass(0, 4_000);
    assert_eq!(nobody.session.snapshot().state, RaceStatus::Running);
    nobody.pass(1, 4_500);
    assert_eq!(nobody.session.snapshot().state, RaceStatus::Over);
}

#[test]
fn a_mini_race_runs_on_its_own_settings_and_is_saved_as_one() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_mini(mini(2, Some(5.0), false)).unwrap();
    setup.session.select_kind(SessionKind::Mini).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.kind, SessionKind::Mini);
    assert_eq!(snapshot.mode, Mode::Laps { laps: 2 });
    assert!(snapshot.fuel);
    assert_eq!(setup.session.status_now().mini, mini(2, Some(5.0), false));
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().kind, SessionKind::Mini);
    setup.pass(0, 4_000);
    setup.pass(1, 4_500);
    setup.pass(0, 8_000);
    setup.pass(1, 9_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].kind, slotpilot_store::ResultKind::Race);
    assert!(saved[0].mini);
    assert_eq!(saved[0].race_profile.id, "");
    assert_eq!(saved[0].length, Some(ResultLength::Laps { laps: 2 }));
    // The race profile is still chosen for the next race.
    setup.session.command(Command::BackToSetup).unwrap();
    setup.session.select_kind(SessionKind::Race).unwrap();
    assert_eq!(setup.session.snapshot().mode, Mode::Laps { laps: 10 });
    assert_eq!(setup.session.snapshot().race_profile.id, "r");
}

#[test]
fn a_mini_race_counts_down_only_with_its_start_lights() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.select_kind(SessionKind::Mini).unwrap();
    setup.session.set_mini(mini(3, None, true)).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert!(setup.session.counting_down());
}

#[test]
fn mini_settings_change_only_in_setup_and_must_make_a_race() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    assert_eq!(
        setup.session.set_mini(mini(0, None, false)),
        Err(SessionError::Invalid)
    );
    setup.session.select_kind(SessionKind::Mini).unwrap();
    setup.session.set_mini(mini(3, None, false)).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.set_mini(mini(5, None, false)),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn mini_settings_are_kept_with_the_setup_choices() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.select_kind(SessionKind::Mini).unwrap();
    setup.session.set_mini(mini(4, Some(3.0), true)).unwrap();
    let choices = setup.session.setup_choices();
    let mut other = Setup::new(RaceMode::Laps(10));
    other.session.restore_choices(&choices, Vec::new()).unwrap();
    assert_eq!(other.session.snapshot().kind, SessionKind::Mini);
    assert_eq!(other.session.status_now().mini, mini(4, Some(3.0), true));
}

#[test]
fn a_recovered_mini_race_goes_on_with_its_settings() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.session.select_kind(SessionKind::Mini).unwrap();
    before.session.set_mini(mini(3, None, false)).unwrap();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    journal_of(&mut before, &mut journal);

    let mut after = Setup::new(RaceMode::Laps(10));
    after.session.offer_recovery(journal, Some(5_000));
    assert_eq!(
        after.session.status_now().recovery.map(|r| r.kind),
        Some(SessionKind::Mini)
    );
    after.session.recover().unwrap();
    let snapshot = after.session.snapshot();
    assert_eq!(snapshot.kind, SessionKind::Mini);
    assert_eq!(snapshot.mode, Mode::Laps { laps: 3 });
    let (_, result) = after.session.run_result().unwrap();
    assert!(result.mini);
}
