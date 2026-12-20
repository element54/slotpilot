//! Tests of track power and of lanes switched off at the finish.

use super::*;

/// A race of `laps` laps that switches a lane off `delay_ms` after its
/// driver finished, on a three-lane track.
fn off_at_finish(laps: usize, delay_ms: u64) -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(laps));
    profile.lane_off_at_finish = Some(Duration::from_millis(delay_ms));
    profile.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(5));
    profile.qualifying.length = QualifyingLength::Laps(1);
    Setup::with(vec![track_profile("a", 3)], vec![profile])
}

#[test]
fn a_finished_lane_keeps_its_power_unless_the_profile_says_otherwise() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    setup.at(100_000);
    assert!(cut(&setup).is_empty());
}

#[test]
fn a_lane_is_switched_off_a_while_after_its_driver_finished() {
    let mut setup = off_at_finish(1, 2_000);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    setup.at(5_900);
    assert!(cut(&setup).is_empty());
    setup.at(6_000);
    assert_eq!(cut(&setup), [1]);
    assert!(power(&setup), "the other lanes drive on");
    setup.pass(0, 7_000);
    setup.at(9_000);
    assert_eq!(cut(&setup), [0, 1]);
    // The last one ends the race: power is off as after any race.
    setup.pass(2, 10_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert!(cut(&setup).is_empty());
    assert!(!power(&setup));
    setup.command_at(11_000, Command::BackToSetup).unwrap();
    assert!(cut(&setup).is_empty() && power(&setup));
}

#[test]
fn a_relay_lanes_share_stays_on_while_one_of_them_drives() {
    let mut profile = race_profile("r", RaceMode::Laps(1));
    profile.lane_off_at_finish = Some(Duration::ZERO);
    let mut setup = Setup::with(vec![sharing_a_relay(4)], vec![profile]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    assert!(cut(&setup).is_empty(), "lane 0 still drives");
    setup.pass(2, 4_500);
    assert_eq!(cut(&setup), [2]);
    setup.pass(0, 5_000);
    assert_eq!(cut(&setup), [0, 1, 2]);
    assert!(power(&setup), "lane 3 drives on");
}

#[test]
fn a_lane_switched_off_at_the_line_still_counts_the_finishing_lap() {
    let mut setup = off_at_finish(1, 0);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    assert_eq!(cut(&setup), [1]);
    // The contact bounces, and the car rolls off the sensor.
    setup.pass(1, 4_010);
    setup.leave(1, 4_020);
    setup.pass(0, 4_100);
    assert_eq!(setup.laps(), [(1, 1), (0, 1), (2, 0)]);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

#[test]
fn a_finished_lane_stays_off_through_a_pause_and_the_lights() {
    let mut setup = off_at_finish(1, 2_000);
    setup.session.races[0].start_lights = Some(lights(FalseStart::Report));
    setup.session.select_race("r").unwrap();
    setup.session.hold = || 0.0;
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.pass(1, 10_000);
    // Paused during the delay: it passes meanwhile.
    chaos(&mut setup, 0, 11_000);
    assert!(!power(&setup));
    setup.command_at(20_000, Command::Resume).unwrap();
    assert!(setup.session.counting_down() && power(&setup));
    assert_eq!(cut(&setup), [1]);
    tick_at(&mut setup, 24_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert!(power(&setup));
    assert_eq!(cut(&setup), [1]);
}

#[test]
fn a_correction_that_finishes_a_driver_switches_the_lane_off_for_good() {
    let mut setup = off_at_finish(2, 2_000);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    setup.at(5_000);
    assert!(cut(&setup).is_empty());
    let correction = CorrectionDto::AdjustLaps { laps: 1 };
    setup.session.correct(1, None, correction).unwrap();
    assert!(cut(&setup).is_empty());
    setup.at(6_000);
    assert_eq!(cut(&setup), [1]);
    // Taken back, the driver stays finished, and so the lane off.
    setup.session.revoke_correction(None, 0).unwrap();
    let standings = setup.session.snapshot().standings;
    assert!(standings.iter().any(|s| s.lane == 1 && s.finished));
    assert_eq!(cut(&setup), [1]);
}

#[test]
fn a_disqualified_driver_keeps_the_power() {
    let mut setup = off_at_finish(5, 0);
    setup.command_at(0, Command::Start).unwrap();
    setup
        .session
        .give_penalty(1, None, PenaltyDto::Disqualified, None)
        .unwrap();
    setup.at(60_000);
    assert!(cut(&setup).is_empty());
}

#[test]
fn a_heat_switches_off_the_lane_of_the_finished_driver() {
    // Two drivers on three lanes: in the second heat, seat and lane
    // differ.
    let mut setup = meeting(3, 1, rotation(), &[1, 2]);
    setup.session.races[0].lane_off_at_finish = Some(Duration::ZERO);
    setup.session.select_race("r").unwrap();
    let heats = plan(&setup.session.snapshot());
    let mut seat_is_not_lane = false;
    let mut at = 0;
    for heat in &heats {
        setup.command_at(at, Command::Start).unwrap();
        let (first, last) = (heat[0].0, heat[1].0);
        seat_is_not_lane |= first != 0;
        setup.pass(first, at + 4_000);
        assert_eq!(cut(&setup), [first]);
        setup.pass(last, at + 5_000);
        assert!(cut(&setup).is_empty(), "between heats and after the last");
        at += 10_000;
    }
    assert!(seat_is_not_lane, "{heats:?}");
}

#[test]
fn qualifying_and_practice_with_an_end_switch_finished_lanes_off() {
    let mut setup = off_at_finish(5, 1_000);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(2, 4_000);
    assert!(cut(&setup).is_empty());
    setup.at(5_000);
    assert_eq!(cut(&setup), [2]);

    let mut setup = off_at_finish(5, 1_000);
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 4_500);
    setup.pass(1, 8_000);
    setup.at(9_000);
    assert_eq!(cut(&setup), [1]);
}

#[test]
fn a_recovered_race_leaves_the_finished_lane_off() {
    let mut before = off_at_finish(1, 2_000);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(1, 4_000);
    before.at(8_000);
    assert_eq!(cut(&before), [1]);
    journal_of(&mut before, &mut journal);

    let mut after = off_at_finish(1, 2_000);
    after.session.offer_recovery(journal, Some(8_000));
    after.session.recover().unwrap();
    after.command_at(500, Command::Resume).unwrap();
    assert_eq!(cut(&after), [1]);
    assert!(power(&after));
}

#[test]
fn a_lane_off_at_the_finish_is_not_logged_as_track_power() {
    let mut setup = off_at_finish(1, 0);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    tick_at(&mut setup, 5_000);
    let events = setup.session.run_result().unwrap().1.events;
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, ResultEventKind::PowerOff | ResultEventKind::PowerOn)),
        "{events:?}"
    );
}

#[test]
fn without_a_relay_per_lane_no_lane_is_off_at_the_finish() {
    // A controller that only halts every car at once.
    let mut setup = off_at_finish(1, 0);
    setup.sim.configure(slotpilot_cc_sim::SimOptions {
        halts: true,
        ..Default::default()
    });
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    assert!(cut(&setup).is_empty());
    assert!(power(&setup));

    // Hardware with a relay on lane 0 only.
    let mut track = track_profile("a", 3);
    track.devices[0].connection = slotpilot_store::ControllerChoice::RpiGpio;
    track.lanes[0].power = Some(slotpilot_store::OutputPin {
        device: track.devices[0].id,
        output: 1,
        on: slotpilot_store::Level::High,
    });
    let mut profile = race_profile("r", RaceMode::Laps(1));
    profile.lane_off_at_finish = Some(Duration::ZERO);
    let mut setup = Setup::with(vec![track], vec![profile]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    assert!(cut(&setup).is_empty());
    setup.pass(0, 5_000);
    assert_eq!(cut(&setup), [0]);
}

#[test]
fn track_power_is_on_to_drive_and_off_when_stopped() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    // In setup: cars can drive to the grid.
    assert!(power(&setup));
    setup.command_at(0, Command::Start).unwrap();
    assert!(power(&setup));
    setup.command_at(1_000, Command::Pause).unwrap();
    assert!(!power(&setup));
    setup.command_at(2_000, Command::Resume).unwrap();
    assert!(power(&setup));
    setup.pass(0, 5_000);
    setup.pass(1, 6_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert!(!power(&setup));
    setup.command_at(7_000, Command::BackToSetup).unwrap();
    assert!(power(&setup));
}

#[test]
fn track_power_is_on_between_heats() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 5_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    assert!(power(&setup));
}

#[test]
fn track_power_stays_on_while_the_start_lights_count_down() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    assert!(power(&setup));
    // Called off, before a start: cars can drive to the grid again.
    setup.command_at(1_000, Command::Pause).unwrap();
    assert!(power(&setup));
    setup.command_at(2_000, Command::Start).unwrap();
    tick_at(&mut setup, 6_200);
    setup.command_at(7_000, Command::Pause).unwrap();
    assert!(!power(&setup));
    setup.command_at(10_000, Command::Resume).unwrap();
    assert!(power(&setup));
    // A false start calls the resume off: still paused, so no power.
    setup.pass(0, 11_000);
    assert!(!setup.session.counting_down());
    assert!(!power(&setup));
}

#[test]
fn track_power_can_wait_for_the_start_lights_to_go_out() {
    let mut setup = with_late_power(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    assert!(!power(&setup));
    tick_at(&mut setup, 4_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert!(power(&setup));
    setup.command_at(5_000, Command::Pause).unwrap();
    setup.command_at(6_000, Command::Resume).unwrap();
    assert!(!power(&setup));
    tick_at(&mut setup, 10_200);
    assert!(power(&setup));
}

#[test]
fn track_power_is_off_while_an_interrupted_run_is_offered() {
    let mut before = Setup::new(RaceMode::Laps(5));
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    journal_of(&mut before, &mut journal);
    let mut after = Setup::new(RaceMode::Laps(5));
    after.session.offer_recovery(journal, Some(1_000));
    assert!(after.session.status_now().recovery.is_some());
    assert!(!power(&after));
    after.session.discard_recovery().unwrap();
    assert!(power(&after));
}
