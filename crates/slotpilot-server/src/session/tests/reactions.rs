//! Tests of reaction times and the best start.

use super::*;

fn logged_reactions(setup: &Setup) -> Vec<(Option<usize>, Option<f64>, f64)> {
    let (_, result) = setup.session.run_result().unwrap();
    result
        .events
        .iter()
        .filter(|e| e.kind == ResultEventKind::Reaction)
        .map(|e| (e.lane, e.time_s, e.at_s))
        .collect()
}

#[test]
fn the_reaction_runs_from_the_green_to_the_first_pass() {
    let mut setup = started_by_race_control(10);
    setup.command_at(1_000, Command::Start).unwrap();
    assert_eq!(
        reactions(&setup),
        [(0, None, false, None), (1, None, false, None)]
    );
    setup.pass(1, 1_300);
    setup.pass(1, 5_000);
    assert_eq!(
        reactions(&setup),
        [(0, None, false, None), (1, Some(300), true, Some(300))]
    );
    setup.pass(0, 1_450);
    assert_eq!(
        reactions(&setup),
        [
            (0, Some(450), false, Some(450)),
            (1, Some(300), true, Some(300))
        ]
    );
    assert_eq!(
        logged_reactions(&setup),
        [(Some(2), Some(0.3), 0.3), (Some(1), Some(0.45), 0.45)]
    );
}

#[test]
fn the_reaction_counts_from_the_lights_going_out() {
    let mut setup = with_lights(FalseStart::Report);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    // A false start before the lights go out at 4.2 s is no reaction.
    setup.pass(1, 2_500);
    tick_at(&mut setup, 4_200);
    setup.pass(1, 4_800);
    setup.pass(0, 4_550);
    assert_eq!(
        reactions(&setup),
        [
            (0, Some(350), true, Some(350)),
            (1, Some(600), false, Some(600))
        ]
    );
}

#[test]
fn a_timing_point_ends_the_reaction_too() {
    let profile = with_start_modes(
        race_profile("r", RaceMode::Laps(10)),
        Some(StartMode::RaceControl),
        None,
        None,
    );
    let mut setup = Setup::with(vec![timed_track()], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.sector(0, 1, 250);
    setup.pass(0, 2_000);
    assert_eq!(reactions(&setup)[0], (0, Some(250), true, Some(250)));
}

#[test]
fn the_best_start_is_announced_once_everyone_reacted() {
    let mut setup = started_by_race_control(10);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 400);
    assert_eq!(best_starts(&mut setup), []);
    setup.pass(0, 380);
    assert_eq!(
        best_starts(&mut setup),
        [AnnouncementDto::BestStart {
            lane: 0,
            reaction_ms: 380
        }]
    );
    tick_at(&mut setup, 20_000);
    assert_eq!(best_starts(&mut setup), []);
}

#[test]
fn the_best_start_is_announced_ten_seconds_after_the_green_at_the_latest() {
    let mut setup = started_by_race_control(10);
    setup.command_at(1_000, Command::Start).unwrap();
    setup.pass(1, 1_600);
    tick_at(&mut setup, 10_999);
    assert_eq!(best_starts(&mut setup), []);
    tick_at(&mut setup, 11_000);
    assert_eq!(
        best_starts(&mut setup),
        [AnnouncementDto::BestStart {
            lane: 1,
            reaction_ms: 600
        }]
    );
    setup.pass(0, 12_000);
    assert_eq!(best_starts(&mut setup), []);
}

#[test]
fn of_a_tie_the_first_lane_has_the_best_start_and_both_show_it() {
    let mut setup = started_by_race_control(10);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 300);
    setup.pass(0, 300);
    assert_eq!(
        best_starts(&mut setup),
        [AnnouncementDto::BestStart {
            lane: 0,
            reaction_ms: 300
        }]
    );
    assert!(reactions(&setup).iter().all(|row| row.2));
}

#[test]
fn nobody_reacts_without_a_start_mode_nor_on_a_resume() {
    let profile = with_start_modes(
        race_profile("r", RaceMode::Laps(10)),
        None,
        None,
        Some(StartMode::RaceControl),
    );
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 300);
    setup.command_at(5_000, Command::Pause).unwrap();
    setup.command_at(6_000, Command::Resume).unwrap();
    setup.pass(1, 6_300);
    tick_at(&mut setup, 20_000);
    assert!(reactions(&setup).iter().all(|row| row.1.is_none()));
    assert_eq!(best_starts(&mut setup), []);
    assert_eq!(logged_reactions(&setup), []);
}

#[test]
fn a_pause_ends_the_reactions_of_the_start_and_a_resume_begins_none() {
    let profile = with_start_modes(
        race_profile("r", RaceMode::Laps(10)),
        Some(StartMode::RaceControl),
        None,
        Some(StartMode::RaceControl),
    );
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 300);
    setup.command_at(5_000, Command::Pause).unwrap();
    setup.command_at(6_000, Command::Resume).unwrap();
    setup.pass(1, 6_300);
    assert_eq!(
        reactions(&setup),
        [(0, Some(300), true, Some(300)), (1, None, false, None)]
    );
}

#[test]
fn practice_has_no_reactions() {
    let profile = with_start_modes(
        race_profile("r", RaceMode::Laps(10)),
        Some(StartMode::RaceControl),
        Some(StartMode::RaceControl),
        Some(StartMode::RaceControl),
    );
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 300);
    setup.pass(1, 400);
    tick_at(&mut setup, 20_000);
    assert!(reactions(&setup).iter().all(|row| row.1.is_none()));
    assert_eq!(best_starts(&mut setup), []);
}

#[test]
fn each_run_of_a_qualifying_one_at_a_time_has_its_own_start() {
    let mut profile = with_start_modes(
        race_profile("r", RaceMode::Laps(10)),
        None,
        Some(StartMode::RaceControl),
        None,
    );
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();

    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    assert_eq!(
        best_starts(&mut setup),
        [AnnouncementDto::BestStart {
            lane: 0,
            reaction_ms: 4_000
        }]
    );
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 13_500);
    assert_eq!(
        best_starts(&mut setup),
        [AnnouncementDto::BestStart {
            lane: 1,
            reaction_ms: 3_500
        }]
    );
    // Each driver by the lane whose driver they are; only the run under
    // way says when.
    assert_eq!(
        reactions(&setup),
        [
            (0, Some(4_000), false, None),
            (1, Some(3_500), true, Some(3_500))
        ]
    );
    let (saved, _) = results(&mut setup);
    let entries: Vec<_> = saved[0]
        .entries
        .iter()
        .map(|e| (e.driver.as_ref().unwrap().id, e.reaction_s))
        .collect();
    assert_eq!(entries, [(2, Some(3.5)), (1, Some(4.0))]);
}

#[test]
fn a_race_in_heats_has_the_reactions_of_each_heat() {
    let mut profile = with_start_modes(
        race_profile("r", RaceMode::Laps(1)),
        Some(StartMode::RaceControl),
        None,
        None,
    );
    profile.meeting = Some(rotation());
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    setup
        .session
        .set_entrants([1, 2, 3].map(entrant).to_vec())
        .unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_000);
    setup.pass(0, 3_500);
    // The heat just driven stays on show with its reactions.
    assert_eq!(
        reactions(&setup),
        [
            (0, Some(3_500), false, Some(3_500)),
            (1, Some(3_000), true, Some(3_000))
        ]
    );
    setup.command_at(10_000, Command::Start).unwrap();
    assert_eq!(
        reactions(&setup),
        [(0, None, false, None), (1, None, false, None)]
    );
    setup.pass(0, 12_000);
    assert_eq!(reactions(&setup)[0], (0, Some(2_000), true, Some(2_000)));
    let (saved, _) = results(&mut setup);
    let first: Vec<_> = saved[0]
        .entries
        .iter()
        .map(|e| (e.lane, e.reaction_s))
        .collect();
    assert_eq!(first, [(Some(2), Some(3.0)), (Some(1), Some(3.5))]);
}

#[test]
fn the_result_keeps_the_reactions() {
    let mut setup = started_by_race_control(1);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_000);
    setup.pass(0, 3_200);
    let (saved, _) = results(&mut setup);
    let result = &saved[0];
    let entries: Vec<_> = result
        .entries
        .iter()
        .map(|e| (e.lane, e.reaction_s))
        .collect();
    assert_eq!(entries, [(Some(2), Some(3.0)), (Some(1), Some(3.2))]);
    let logged: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == ResultEventKind::Reaction)
        .map(|e| (e.lane, e.time_s))
        .collect();
    assert_eq!(logged, [(Some(2), Some(3.0)), (Some(1), Some(3.2))]);
    assert!(
        result
            .to_csv(&[])
            .lines()
            .next()
            .unwrap()
            .contains(",reaction_s,")
    );
    assert!(result.events_csv().contains(",reaction,2,"));
}

#[test]
fn a_replay_of_the_journal_gives_the_same_reactions() {
    let mut before = started_by_race_control(10);
    before.command_at(1_000, Command::Start).unwrap();
    before.pass(1, 1_400);
    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);
    let mut after = started_by_race_control(10);
    after.session.offer_recovery(journal, Some(1_500));
    after.session.recover().unwrap();
    assert_eq!(reactions(&after), reactions(&before));
    assert_eq!(logged_reactions(&after), logged_reactions(&before));
    // The best start, due before the crash, is not announced after it.
    tick_at(&mut after, 30_000);
    assert_eq!(best_starts(&mut after), []);
}
