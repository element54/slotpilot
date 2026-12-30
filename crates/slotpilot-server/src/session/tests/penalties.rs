//! Tests of penalties and lap corrections.

use super::*;

fn penalty_log(setup: &Setup) -> Vec<(ResultEventKind, Option<usize>, Option<usize>)> {
    let (_, result) = setup.session.run_result().unwrap();
    result
        .events
        .iter()
        .filter(|e| e.penalty.is_some())
        .map(|e| (e.kind, e.lane, e.penalty))
        .collect()
}

#[test]
fn penalties_are_given_only_while_a_run_exists() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    assert_eq!(
        setup
            .session
            .give_penalty(0, None, PenaltyDto::Laps { laps: 1 }, None),
        Err(SessionError::NotAllowed)
    );
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup
            .session
            .give_penalty(0, None, PenaltyDto::Time { time_ms: 0 }, None),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn race_control_gives_and_takes_back_penalties() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_200);
    setup.pass(0, 6_000);
    setup.take_result_changes_and_announcements();
    setup.at(6_500);
    setup
        .session
        .give_penalty(
            0,
            None,
            PenaltyDto::Laps { laps: 2 },
            Some("  Cutting ".into()),
        )
        .unwrap();
    give(&mut setup, 6_600, 1, PenaltyDto::Time { time_ms: 5_000 });
    let snapshot = setup.session.snapshot();
    let row = |lane: usize| snapshot.standings.iter().find(|s| s.lane == lane).unwrap();
    assert_eq!(row(0).laps_deducted, 2);
    assert_eq!(row(1).penalty_ms, 5_000);
    // Two laps less put lane 1 ahead.
    assert_eq!(snapshot.standings[0].lane, 1);
    assert_eq!(snapshot.penalties.len(), 2);
    assert_eq!(snapshot.penalties[0].name.as_deref(), Some("Cutting"));
    assert_eq!(snapshot.penalties[0].lap, 2);
    assert_eq!(
        setup.session.take_announcements(),
        [
            AnnouncementDto::Penalty {
                lane: 0,
                penalty: PenaltyDto::Laps { laps: 2 }
            },
            AnnouncementDto::LeadChange { lane: 1 },
            AnnouncementDto::Penalty {
                lane: 1,
                penalty: PenaltyDto::Time { time_ms: 5_000 }
            },
        ]
    );

    setup.at(7_000);
    setup.session.revoke_penalty(None, 0).unwrap();
    assert_eq!(
        setup.session.revoke_penalty(None, 0),
        Err(SessionError::NotAllowed)
    );
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.standings[0].lane, 0);
    assert_eq!(snapshot.penalties[0].status, ResultPenaltyStatus::Revoked);
    use ResultEventKind as K;
    assert_eq!(
        penalty_log(&setup),
        [
            (K::Penalty, Some(1), Some(0)),
            (K::Penalty, Some(2), Some(1)),
            (K::PenaltyRevoked, Some(1), Some(0)),
        ]
    );
}

#[test]
fn a_stop_and_go_is_served_standing_at_start_finish() {
    let mut setup = Setup::new(RaceMode::Laps(20));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.leave(0, 3_100);
    give(&mut setup, 4_000, 0, PenaltyDto::StopAndGo);
    setup.take_result_changes_and_announcements();
    let due = setup.session.snapshot().standings[0].stop_and_go;
    assert_eq!(
        due,
        Some(StopAndGoDto {
            laps_left: 3,
            stand_ms: None
        })
    );
    setup.pass(0, 7_000);
    setup.at(9_000);
    assert_eq!(
        setup.session.snapshot().standings[0]
            .stop_and_go
            .unwrap()
            .stand_ms,
        Some(2_000)
    );
    setup.leave(0, 12_500);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.standings[0].stop_and_go, None);
    assert_eq!(snapshot.penalties[0].status, ResultPenaltyStatus::Served);
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::StopAndGoServed { lane: 0 })
    );
    use ResultEventKind as K;
    assert_eq!(
        penalty_log(&setup),
        [
            (K::Penalty, Some(1), Some(0)),
            (K::StopAndGoServed, Some(1), Some(0)),
        ]
    );
}

#[test]
fn a_stop_and_go_not_served_in_time_is_replaced() {
    let mut setup = Setup::new(RaceMode::Laps(20));
    setup.command_at(0, Command::Start).unwrap();
    give(&mut setup, 1_000, 0, PenaltyDto::StopAndGo);
    for lap in 1..=4 {
        setup.pass(0, lap * 3_000);
        setup.leave(0, lap * 3_000 + 100);
    }
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.penalties[0].status, ResultPenaltyStatus::Replaced);
    assert_eq!(snapshot.standings[0].penalty_ms, 20_000);
    use ResultEventKind as K;
    assert_eq!(
        penalty_log(&setup),
        [
            (K::Penalty, Some(1), Some(0)),
            (K::StopAndGoReplaced, Some(1), Some(0)),
        ]
    );
}

#[test]
fn a_disqualified_driver_counts_no_more_laps() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    give(&mut setup, 4_000, 0, PenaltyDto::Disqualified);
    setup.pass(0, 6_000);
    let snapshot = setup.session.snapshot();
    let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
    assert!(row.disqualified);
    assert_eq!(row.laps, 1);
    assert_eq!(snapshot.standings.last().unwrap().lane, 0);
    let passes = passes_of(&setup);
    assert_eq!(passes.last().unwrap().2, Some(PassStatus::Disqualified));
}

#[test]
fn a_penalty_after_the_end_saves_the_result_again() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].entries[0].lane, Some(1));
    give(&mut setup, 5_000, 0, PenaltyDto::Time { time_ms: 1_000 });
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].entries[0].lane, Some(2));
    assert_eq!(saved[0].penalties.len(), 1);
    assert_eq!(saved[0].penalties[0].lane, Some(1));
    assert_eq!(
        saved[0].penalties[0].driver, None,
        "nobody was put on the lane"
    );
    assert!(
        saved[0]
            .events
            .iter()
            .any(|e| e.kind == ResultEventKind::Penalty)
    );
}

#[test]
fn a_lane_whose_laps_are_all_taken_off_stays_in_the_result() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 2_000);
    setup.pass(0, 5_000);
    give(&mut setup, 6_000, 0, PenaltyDto::Laps { laps: 2 });
    give(&mut setup, 6_100, 1, PenaltyDto::Disqualified);
    setup.command_at(7_000, Command::End).unwrap();
    let (saved, _) = results(&mut setup);
    let lanes: Vec<_> = saved[0]
        .entries
        .iter()
        .map(|e| (e.lane, e.laps, e.laps_deducted, e.disqualified))
        .collect();
    assert_eq!(lanes, [(Some(1), 0, 2, false), (Some(2), 0, 0, true)]);
}

#[test]
fn qualifying_takes_laps_and_disqualification_only() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 2_000);
    setup.pass(0, 5_000);
    setup.pass(0, 9_000);
    setup.at(9_500);
    assert_eq!(
        setup
            .session
            .give_penalty(0, None, PenaltyDto::StopAndGo, None),
        Err(SessionError::NotAllowed)
    );
    give(&mut setup, 9_600, 0, PenaltyDto::Laps { laps: 1 });
    let snapshot = setup.session.snapshot();
    let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
    assert_eq!(row.laps_deducted, 1);
    // The 2 s lap is struck; the 3 s lap is the best left.
    assert_eq!(row.best_lap_ms, Some(3_000));
}

#[test]
fn penalties_are_replayed_after_a_crash() {
    let mut before = Setup::new(RaceMode::Laps(20));
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 3_000);
    before.at(3_500);
    before
        .session
        .give_penalty(
            1,
            None,
            PenaltyDto::Time { time_ms: 2_000 },
            Some("Push".into()),
        )
        .unwrap();
    give(&mut before, 3_600, 0, PenaltyDto::Laps { laps: 1 });
    before.at(4_000);
    before.session.revoke_penalty(None, 1).unwrap();
    journal_of(&mut before, &mut journal);
    let expected = before.session.snapshot().penalties;

    let mut after = Setup::new(RaceMode::Laps(20));
    after.session.offer_recovery(journal, Some(4_000));
    after.session.recover().unwrap();
    let snapshot = after.session.snapshot();
    assert_eq!(snapshot.penalties, expected);
    let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
    assert_eq!((row.laps, row.laps_deducted), (1, 0));
    let row = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
    assert_eq!(row.penalty_ms, 2_000);
    // Only the pause the recovery makes; the penalties were announced
    // before the crash.
    assert_eq!(
        after.session.take_announcements(),
        [AnnouncementDto::RacePaused]
    );
}

#[test]
fn a_false_start_can_cost_a_penalty_at_the_start() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_lights = Some(lights(FalseStart::Report));
    profile.penalties.false_start = Some(Penalty::Time(Duration::from_secs(10)));
    let mut setup = with_profile(profile);
    setup.session.hold = || 0.0;
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 1_000);
    setup.pass(1, 2_000);
    tick_at(&mut setup, 4_200);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.penalties.len(), 1, "once per lane");
    assert_eq!(snapshot.penalties[0].lane, 1);
    assert_eq!(snapshot.penalties[0].source, PenaltySource::FalseStart);
    let row = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
    assert_eq!(row.penalty_ms, 10_000);
}

#[test]
fn false_starts_cost_nothing_by_default() {
    let mut setup = with_lights(FalseStart::Report);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 1_000);
    tick_at(&mut setup, 4_200);
    assert!(setup.session.snapshot().penalties.is_empty());
}

#[test]
fn a_lanes_chaos_button_can_cost_a_penalty() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.penalties.chaos = Some(Penalty::StopAndGo);
    let mut setup = with_profile(profile);
    setup.command_at(0, Command::Start).unwrap();
    chaos(&mut setup, 1, 2_000);
    chaos(&mut setup, None, 2_500);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Paused);
    assert_eq!(snapshot.penalties.len(), 1);
    assert_eq!(snapshot.penalties[0].lane, 1);
    assert_eq!(snapshot.penalties[0].source, PenaltySource::Chaos);
    assert_eq!(snapshot.penalties[0].penalty, PenaltyDto::StopAndGo);
}

#[test]
fn the_snapshot_lists_the_penalty_catalog() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.penalties.catalog = vec![slotpilot_store::NamedPenalty {
        name: "Pushing".into(),
        penalty: Penalty::Time(Duration::from_secs(5)),
    }];
    let setup = with_profile(profile);
    let rules = setup.session.status_now().penalty_rules;
    assert_eq!(rules.catalog[0].name, "Pushing");
    assert_eq!(
        rules.catalog[0].penalty,
        PenaltyDto::Time { time_ms: 5_000 }
    );
    assert_eq!(rules.stop_and_go.stand_ms, 5_000);
}

#[test]
fn penalties_in_heats_are_by_track_lane_and_heat() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    setup.take_result_changes_and_announcements();
    // After the heat, its penalty counts for that heat.
    give(&mut setup, 4_000, 0, PenaltyDto::Disqualified);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.penalties[0].heat, Some(0));
    assert_eq!(snapshot.penalties[0].lane, 0);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].kind, ResultKind::Heat);
    assert!(saved[0].entries.last().unwrap().disqualified);
    setup.at(4_500);
    assert!(setup.session.revoke_penalty(None, 0).is_err());
    setup.session.revoke_penalty(Some(0), 0).unwrap();
}

fn correction_log(setup: &Setup) -> Vec<(ResultEventKind, Option<usize>, Option<usize>)> {
    setup
        .session
        .run_result()
        .unwrap()
        .1
        .events
        .iter()
        .filter(|e| e.correction.is_some())
        .map(|e| (e.kind, e.lane, e.correction))
        .collect()
}

#[test]
fn corrections_are_made_only_while_a_run_exists() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    let split = CorrectionDto::SplitLap { lap: 1 };
    assert_eq!(
        setup.session.correct(0, None, split),
        Err(SessionError::NotAllowed)
    );
    setup.command_at(0, Command::Start).unwrap();
    // No lap to split yet.
    assert_eq!(
        setup.session.correct(0, None, split),
        Err(SessionError::NotAllowed)
    );
    // Practice is not corrected.
    let mut practice = Setup::new(RaceMode::Laps(10));
    practice.session.select_kind(SessionKind::Practice).unwrap();
    practice.command_at(0, Command::Start).unwrap();
    practice.pass(0, 3_000);
    assert_eq!(
        practice
            .session
            .correct(0, None, CorrectionDto::AdjustLaps { laps: 1 }),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn laps_added_or_taken_off_by_hand_are_bounded() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    for laps in [10_001, -10_001, i64::MAX, i64::MIN] {
        assert_eq!(
            setup
                .session
                .correct(0, None, CorrectionDto::AdjustLaps { laps }),
            Err(SessionError::Invalid),
            "{laps}"
        );
    }
    setup
        .session
        .correct(0, None, CorrectionDto::AdjustLaps { laps: 10_000 })
        .unwrap();
}

#[test]
fn laps_taken_off_by_a_penalty_are_bounded() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    for laps in [10_001, usize::MAX] {
        assert_eq!(
            setup
                .session
                .give_penalty(0, None, PenaltyDto::Laps { laps }, None),
            Err(SessionError::Invalid),
            "{laps}"
        );
    }
    for _ in 0..2 {
        setup
            .session
            .give_penalty(0, None, PenaltyDto::Laps { laps: 10_000 }, None)
            .unwrap();
    }
    let snapshot = setup.session.snapshot();
    let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
    assert_eq!(row.laps_deducted, 20_000);
}

#[test]
fn a_penalty_name_is_bounded_unless_the_catalog_has_it() {
    // A catalog name longer than the limit, from a file written before it.
    let old = "o".repeat(MAX_PENALTY_NAME_CHARS + 5);
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.penalties.catalog = vec![slotpilot_store::NamedPenalty {
        name: old.clone(),
        penalty: Penalty::Time(Duration::from_secs(5)),
    }];
    let mut setup = with_profile(profile);
    setup.command_at(0, Command::Start).unwrap();
    let time = PenaltyDto::Time { time_ms: 1_000 };
    let too_long = "ü".repeat(MAX_PENALTY_NAME_CHARS + 1);
    assert_eq!(
        setup.session.give_penalty(0, None, time, Some(too_long)),
        Err(SessionError::Invalid)
    );
    let fits = format!("  {}  ", "ü".repeat(MAX_PENALTY_NAME_CHARS));
    setup
        .session
        .give_penalty(0, None, time, Some(fits))
        .unwrap();
    setup
        .session
        .give_penalty(0, None, time, Some(old.clone()))
        .unwrap();
    let names: Vec<_> = setup
        .session
        .snapshot()
        .penalties
        .iter()
        .map(|entry| entry.name.clone().unwrap())
        .collect();
    assert_eq!(names, ["ü".repeat(MAX_PENALTY_NAME_CHARS), old]);
}

#[test]
fn a_standing_counts_its_timed_laps_apart_from_penalties_and_laps_added() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(0, 6_000);
    setup.pass(0, 9_500);
    give(&mut setup, 9_600, 0, PenaltyDto::Laps { laps: 1 });
    correct(&mut setup, 9_700, 0, CorrectionDto::AdjustLaps { laps: 3 });
    let snapshot = setup.session.snapshot();
    let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
    assert_eq!(row.laps, 5);
    assert_eq!(row.timed_laps, 3);
    assert_eq!(row.recent_laps_ms, [3_000, 3_000, 3_500]);
    let other = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
    assert_eq!((other.laps, other.timed_laps), (0, 0));
}

#[test]
fn race_control_corrects_laps_and_takes_corrections_back() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(0, 9_000);
    setup.pass(1, 3_200);
    setup.pass(1, 6_200);
    setup.pass(1, 9_200);
    setup.take_result_changes_and_announcements();
    correct(&mut setup, 9_500, 0, CorrectionDto::SplitLap { lap: 2 });
    let snapshot = setup.session.snapshot();
    let row = |lane: usize| snapshot.standings.iter().find(|s| s.lane == lane).unwrap();
    assert_eq!(row(0).laps, 3);
    assert_eq!(row(0).recent_laps_ms, [3_000, 3_000, 3_000]);
    assert_eq!(snapshot.standings[0].lane, 0);
    assert_eq!(
        snapshot.corrections,
        [CorrectionEntryDto {
            id: 0,
            heat: None,
            lane: 0,
            correction: CorrectionDto::SplitLap { lap: 2 },
            revoked: false,
        }]
    );
    correct(&mut setup, 9_600, 1, CorrectionDto::AdjustLaps { laps: -1 });
    setup.at(9_700);
    assert_eq!(
        setup.session.revoke_correction(None, 5),
        Err(SessionError::NotAllowed)
    );
    setup.session.revoke_correction(None, 1).unwrap();
    let snapshot = setup.session.snapshot();
    assert!(snapshot.corrections[1].revoked);
    assert_eq!(
        snapshot
            .standings
            .iter()
            .find(|s| s.lane == 1)
            .unwrap()
            .laps,
        3
    );
    use ResultEventKind as K;
    assert_eq!(
        correction_log(&setup),
        [
            (K::Correction, Some(1), Some(0)),
            (K::Correction, Some(2), Some(1)),
            (K::CorrectionRevoked, Some(2), Some(1)),
        ]
    );
}

#[test]
fn a_correction_after_the_end_saves_the_result_again() {
    let mut setup = Setup::new(RaceMode::Laps(2));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(0, 6_000);
    setup.pass(1, 3_500);
    setup.pass(1, 7_000);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    correct(
        &mut setup,
        8_000,
        1,
        CorrectionDto::SetLapTime {
            lap: 2,
            time_ms: 2_000,
        },
    );
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    let first = &saved[0].entries[0];
    assert_eq!(first.lane, Some(2));
    assert_eq!(first.lap_times_s, [3.5, 2.0]);
    assert_eq!(saved[0].corrections.len(), 1);
    let correction = &saved[0].corrections[0];
    assert_eq!(correction.lane, Some(2));
    assert_eq!(
        correction.correction,
        ResultCorrectionKind::SetLapTime {
            lap: 2,
            time_ms: 2_000
        }
    );
    // The race clock stopped at the end.
    assert_eq!(correction.at_s, Some(7.0));
    assert!(
        saved[0]
            .events
            .iter()
            .any(|e| e.kind == ResultEventKind::Correction)
    );
}

#[test]
fn corrections_are_replayed_after_a_crash() {
    let mut before = Setup::new(RaceMode::Laps(20));
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 3_000);
    before.pass(0, 6_000);
    correct(&mut before, 6_500, 0, CorrectionDto::RemoveLap { lap: 2 });
    correct(&mut before, 6_600, 1, CorrectionDto::AdjustLaps { laps: 3 });
    before.at(6_700);
    before.session.revoke_correction(None, 1).unwrap();
    journal_of(&mut before, &mut journal);
    let expected = before.session.snapshot();

    let mut after = Setup::new(RaceMode::Laps(20));
    after.session.offer_recovery(journal, Some(6_700));
    after.session.recover().unwrap();
    let snapshot = after.session.snapshot();
    assert_eq!(snapshot.corrections, expected.corrections);
    // Recovered, the race waits paused: no lap is under way.
    let paused: Vec<_> = expected
        .standings
        .into_iter()
        .map(|standing| StandingDto {
            lap_clock: standing.lap_clock.map(|clock| LapClockDto {
                running_ms: None,
                ..clock
            }),
            ..standing
        })
        .collect();
    assert_eq!(snapshot.standings, paused);
    assert_eq!(correction_log(&after).len(), 3);
}

#[test]
fn corrections_in_heats_and_qualifying() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    setup.take_result_changes_and_announcements();
    correct(&mut setup, 4_000, 1, CorrectionDto::AdjustLaps { laps: 1 });
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.corrections[0].heat, Some(0));
    let (saved, _) = results(&mut setup);
    assert_eq!(saved[0].entries[0].lane, Some(2));
    assert_eq!(saved[0].corrections.len(), 1);

    let mut qualifying = Setup::new(RaceMode::Laps(10));
    qualifying
        .session
        .set_lane_entries(vec![driver(0), driver(1)]);
    qualifying
        .session
        .select_kind(SessionKind::Qualifying)
        .unwrap();
    qualifying.command_at(0, Command::Start).unwrap();
    qualifying.pass(0, 2_000);
    qualifying.pass(0, 8_000);
    correct(
        &mut qualifying,
        9_000,
        0,
        CorrectionDto::SplitLap { lap: 2 },
    );
    let snapshot = qualifying.session.snapshot();
    let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
    assert_eq!(row.laps, 3);
    assert_eq!(row.recent_laps_ms, [2_000, 3_000, 3_000]);
}

/// The penalty and laps of `driver` in the standings after heat `heat`
/// (counting from 1), as saved last in `saved`.
fn saved_after(saved: &[RaceResult], heat: usize, driver: i64) -> Option<(f64, usize)> {
    let number = |r: &&RaceResult| r.heat.as_ref().map(|heat| heat.number) == Some(heat);
    let result = saved.iter().rev().find(number)?;
    let of = |e: &&slotpilot_store::ResultEntry| {
        e.driver.as_ref().map(|driver| driver.id) == Some(driver)
    };
    let entry = result.standings_after.iter().find(of)?;
    Some((entry.penalty_s, entry.laps))
}

#[test]
fn the_standings_after_the_heats_keep_a_finalists_penalties() {
    let format = MeetingFormat::HeatsAndFinal {
        seeding: GroupSeeding::Consecutive,
        heat_rotation: None,
        finalists: Some(2),
        final_rotation: None,
    };
    let mut setup = meeting(2, 1, format, &[1, 2, 3, 4]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 4_000);
    setup.command_at(10_000, Command::Start).unwrap();
    let penalty = PenaltyDto::Time { time_ms: 500 };
    setup.at(11_000);
    setup.session.give_penalty(1, None, penalty, None).unwrap();
    setup.pass(1, 12_500);
    setup.pass(0, 13_500);
    // Driver 4 is in the final now, with the penalty of heat 2.
    let snapshot = setup.session.snapshot();
    assert!(
        snapshot.meeting.unwrap().standings[..2]
            .iter()
            .any(|s| s.driver == 4)
    );
    let (saved, _) = results(&mut setup);
    assert_eq!(saved_after(&saved, 2, 4), Some((0.5, 1)));
}

#[test]
fn a_change_to_an_earlier_heat_shows_in_the_standings_after_later_ones() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2]);
    for at in [0, 10_000] {
        setup.command_at(at, Command::Start).unwrap();
        setup.pass(0, at + 3_000);
        setup.pass(1, at + 4_000);
    }
    let driver = plan(&setup.session.snapshot())[0][0].1;
    results(&mut setup);
    setup.at(20_000);
    let penalty = PenaltyDto::Time { time_ms: 500 };
    setup
        .session
        .give_penalty(0, Some(0), penalty, None)
        .unwrap();
    let (saved, _) = results(&mut setup);
    assert_eq!(saved_after(&saved, 1, driver), Some((0.5, 1)));
    assert_eq!(saved_after(&saved, 2, driver), Some((0.5, 2)));
    setup
        .session
        .correct(0, Some(0), CorrectionDto::AdjustLaps { laps: 1 })
        .unwrap();
    let (saved, _) = results(&mut setup);
    assert_eq!(saved_after(&saved, 2, driver), Some((0.5, 3)));
}
