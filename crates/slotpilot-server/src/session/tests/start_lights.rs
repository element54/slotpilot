//! Tests of the start lights, their countdown and false starts.

use super::*;
use slotpilot_store::StartLight;

/// The green of `mode` after the start.
fn green_of(mode: StartModeDto) -> Option<StartLightsDto> {
    Some(StartLightsDto {
        green: true,
        ..dark(mode)
    })
}

/// The yellow of a pause, the run started in `mode`.
fn yellow_of(mode: StartModeDto) -> Option<StartLightsDto> {
    Some(StartLightsDto {
        yellow: true,
        ..dark(mode)
    })
}

#[test]
fn without_start_lights_a_race_starts_at_once() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(shown_lights(&setup), None);
}

#[test]
fn a_race_starts_when_the_lights_go_out() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(1_000, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    assert!(setup.session.counting_down());
    assert_eq!(shown_lights(&setup), red(1));
    tick_at(&mut setup, 5_000);
    assert_eq!(shown_lights(&setup), red(5));
    tick_at(&mut setup, 5_199);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    assert_eq!(setup.session.take_announcements(), []);

    tick_at(&mut setup, 6_200);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert!(!setup.session.counting_down());
    // The race began when the lights went out, at 5.2 s.
    assert_eq!(snapshot.elapsed_ms, 1_000);
    assert_eq!(snapshot.start_lights, green_of(StartModeDto::F1));
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::RaceStarted]
    );
    tick_at(&mut setup, 8_200);
    assert_eq!(shown_lights(&setup), None);
}

#[test]
fn a_pass_after_the_lights_went_out_counts_even_before_the_next_tick() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 6_000);
    assert_eq!(setup.laps(), [(0, 1), (1, 0)]);
    let best = setup.session.snapshot().standings[0].best_lap_ms;
    assert_eq!(best, Some(1_800));
}

#[test]
fn nothing_changes_in_setup_while_the_lights_count_down() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    assert!(!setup.session.in_setup());
    assert_eq!(
        setup.session.select_kind(SessionKind::Practice),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(
        setup.command_at(1_000, Command::Start),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(
        setup.command_at(1_000, Command::Resume),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn a_pause_calls_the_countdown_off() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(2_000, Command::Pause).unwrap();
    assert!(setup.session.in_setup());
    assert_eq!(shown_lights(&setup), None);
    tick_at(&mut setup, 10_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    // Race control starts again.
    setup.command_at(10_000, Command::Start).unwrap();
    tick_at(&mut setup, 14_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

#[test]
fn a_false_start_can_stop_the_countdown() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 2_500);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::FalseStart {
            lane: 1,
            aborted: true
        }]
    );
    assert!(setup.session.in_setup());
    tick_at(&mut setup, 6_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    assert!(journal.is_empty());
}

#[test]
fn a_car_rolling_out_after_the_pause_makes_no_false_start() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.command_at(10_000, Command::Pause).unwrap();
    setup.command_at(10_100, Command::Resume).unwrap();
    setup.session.take_announcements();
    setup.pass(1, 11_999);
    assert!(setup.session.counting_down());
    assert_eq!(setup.session.take_announcements(), []);
    // From 2 s after the pause on, a car that moves is early.
    setup.pass(0, 12_000);
    assert!(!setup.session.counting_down());
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::FalseStart {
            lane: 0,
            aborted: true
        }]
    );
}

#[test]
fn the_race_profile_says_how_long_cars_may_roll_out() {
    for (roll_out, counting) in [(0, false), (1_900, false), (1_901, true)] {
        let mut setup = with_light_settings(StartLightSettings {
            roll_out: Duration::from_millis(roll_out),
            ..lights(FalseStart::Abort)
        });
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.command_at(10_000, Command::Pause).unwrap();
        setup.command_at(10_100, Command::Resume).unwrap();
        setup.pass(1, 11_900);
        assert_eq!(setup.session.counting_down(), counting, "{roll_out} ms");
    }
}

#[test]
fn a_false_start_can_be_announced_while_the_start_goes_ahead() {
    let mut setup = with_lights(FalseStart::Report);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 2_500);
    setup.pass(1, 3_000);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::FalseStart {
            lane: 1,
            aborted: false
        }]
    );
    tick_at(&mut setup, 4_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    // Passes before the start do not count.
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
}

/// `with_lights`, on a controller with start lights of its own.
fn with_own_lights(false_start: FalseStart) -> Setup {
    let setup = with_lights(false_start);
    setup.sim.configure(slotpilot_cc_sim::SimOptions {
        own_start_lights: true,
        ..Default::default()
    });
    setup
}

/// The controller reports `event` at `millis`.
fn report(setup: &mut Setup, millis: u64, event: impl FnOnce(Timestamp) -> TrackEvent) {
    setup.at(millis);
    setup
        .session
        .track_event(event(Timestamp::from_millis(millis)));
}

#[test]
fn a_controller_with_start_lights_of_its_own_says_when_they_go_out() {
    let mut setup = with_own_lights(FalseStart::Abort);
    setup.command_at(1_000, Command::Start).unwrap();
    assert!(setup.session.counting_down());
    assert_eq!(shown_lights(&setup), red(0));
    report(&mut setup, 1_000, |at| TrackEvent::StartLights {
        red: 1,
        at,
    });
    assert_eq!(shown_lights(&setup), red(1));
    report(&mut setup, 5_000, |at| TrackEvent::StartLights {
        red: 5,
        at,
    });
    // The service's own timing no longer counts.
    tick_at(&mut setup, 9_000);
    assert!(setup.session.counting_down());
    assert_eq!(shown_lights(&setup), red(5));
    // Lights out as the controller timed them, reported a bit later.
    setup.at(9_600);
    setup.session.track_event(TrackEvent::LightsOut {
        at: Timestamp::from_millis(9_500),
    });
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.elapsed_ms, 100);
    assert_eq!(snapshot.start_lights, green_of(StartModeDto::F1));
    tick_at(&mut setup, 12_500);
    assert_eq!(shown_lights(&setup), None);
}

#[test]
fn a_controller_with_start_lights_of_its_own_judges_false_starts() {
    let mut setup = with_own_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    // A pass alone is no false start: the controller says.
    setup.pass(1, 2_500);
    assert!(setup.session.counting_down());
    assert_eq!(setup.session.take_announcements(), []);
    report(&mut setup, 2_500, |at| TrackEvent::FalseStart {
        lane: Some(1),
        at,
    });
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::FalseStart {
            lane: 1,
            aborted: true
        }]
    );
    assert!(setup.session.in_setup());
    // Lights out of a countdown called off change nothing.
    report(&mut setup, 4_500, |at| TrackEvent::LightsOut { at });
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
}

#[test]
fn a_false_start_without_its_car_counts_down_again() {
    let mut setup = with_own_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    report(&mut setup, 2_500, |at| TrackEvent::FalseStart {
        lane: None,
        at,
    });
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::FalseStartRestart]
    );
    assert!(setup.session.counting_down());
    assert!(setup.session.pending_penalties.is_empty());
}

#[test]
fn off_a_control_unit_a_controllers_own_keys_and_fuel_change_nothing() {
    let mut setup = with_own_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    report(&mut setup, 1_000, |at| TrackEvent::Key {
        key: slotpilot_cc::Key::Start,
        at,
    });
    report(&mut setup, 1_100, |at| TrackEvent::FuelMode {
        mode: slotpilot_cc::FuelMode::Real,
        pit_lane: true,
        at,
    });
    report(&mut setup, 1_200, |at| TrackEvent::Fuel {
        lane: 0,
        level: 3,
        at,
    });
    report(&mut setup, 1_300, |at| TrackEvent::PitLane {
        lane: 1,
        in_pit: true,
        at,
    });
    assert_eq!(setup.session.take_announcements(), []);
    assert!(setup.session.counting_down());
    report(&mut setup, 4_500, |at| TrackEvent::LightsOut { at });
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

#[test]
fn the_journal_records_the_start_when_the_lights_go_out() {
    let mut setup = with_lights(FalseStart::Abort);
    let mut journal = Vec::new();
    setup.command_at(0, Command::Start).unwrap();
    journal_of(&mut setup, &mut journal);
    assert!(journal.is_empty());
    tick_at(&mut setup, 4_500);
    journal_of(&mut setup, &mut journal);
    assert!(matches!(journal[0], JournalEntry::Begin { .. }));
    assert!(journal.iter().any(|entry| matches!(
        entry,
        JournalEntry::Command {
            command: Command::Start,
            at_ms: 4_200,
            ..
        }
    )));
}

#[test]
fn a_pause_shows_yellow_and_the_lights_count_down_to_resume() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.command_at(10_000, Command::Pause).unwrap();
    assert_eq!(shown_lights(&setup), yellow_of(StartModeDto::F1));
    setup.command_at(20_000, Command::Resume).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    assert_eq!(shown_lights(&setup), red(1));
    tick_at(&mut setup, 24_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

fn lamps(red: u8, green: bool, yellow: bool) -> Lights {
    Lights::f1(red, green, yellow)
}

/// `with_lights` with start lights on the controller; yellow flashes
/// if `yellow_blinks`.
fn with_wired_lights(yellow_blinks: bool) -> Setup {
    let mut setup = with_lights(FalseStart::Abort);
    setup.session.track.main_device_mut().start_lights = vec![f1_light(yellow_blinks)];
    setup
}

/// A five-light start light on the controller's outputs with one red and
/// a yellow that flashes if `yellow_blinks`.
fn f1_light(yellow_blinks: bool) -> StartLight {
    let out = |output| LampOutput {
        output,
        on: slotpilot_store::Level::High,
    };
    StartLight::Outputs {
        light_type: LightType::F1,
        red: vec![out(1)],
        green: None,
        yellow: Some(out(2)),
        ambers: Vec::new(),
        yellow_blinks,
    }
}

#[test]
fn the_controller_lamps_follow_the_start_lights() {
    let mut setup = with_wired_lights(true);
    assert_eq!(setup.session.lamps(), Lights::default());
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.lamps(), lamps(1, false, false));
    setup.at(4_199);
    assert_eq!(setup.session.lamps(), lamps(5, false, false));
    // Green shows the moment the lights go out, even before the tick
    // that starts the race.
    setup.at(4_200);
    assert_eq!(setup.session.lamps(), lamps(0, true, false));
    tick_at(&mut setup, 4_300);
    assert_eq!(setup.session.lamps(), lamps(0, true, false));
    tick_at(&mut setup, 7_200);
    assert_eq!(setup.session.lamps(), Lights::default());
}

#[test]
fn the_yellow_lamp_flashes_during_a_pause_unless_it_is_steady() {
    let mut setup = with_wired_lights(true);
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.command_at(10_000, Command::Pause).unwrap();
    let yellow = |setup: &mut Setup, millis| {
        setup.at(millis);
        setup.session.lamps().f1.yellow
    };
    assert!(yellow(&mut setup, 10_000));
    // A traffic light shows its yellow too, a drag tree its ambers.
    let paused = setup.session.lamps();
    assert!(paused.traffic_light.yellow);
    assert_eq!(paused.drag_tree.ambers, 0b111);
    assert!(yellow(&mut setup, 10_499));
    assert!(!yellow(&mut setup, 10_500));
    assert_eq!(setup.session.lamps(), Lights::default());
    assert!(!yellow(&mut setup, 10_999));
    assert!(yellow(&mut setup, 11_000));

    let mut steady = with_wired_lights(false);
    steady.command_at(0, Command::Start).unwrap();
    tick_at(&mut steady, 4_200);
    steady.command_at(10_000, Command::Pause).unwrap();
    assert!(yellow(&mut steady, 10_500));
    steady.command_at(11_000, Command::Resume).unwrap();
    assert_eq!(steady.session.lamps(), lamps(1, false, false));
}

#[test]
fn a_pause_during_the_countdown_to_resume_stays_paused() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.command_at(10_000, Command::Pause).unwrap();
    setup.command_at(20_000, Command::Resume).unwrap();
    setup.command_at(21_000, Command::Pause).unwrap();
    tick_at(&mut setup, 30_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    assert!(shown_lights(&setup).unwrap().yellow);
    // Ending the race works during the countdown as well.
    setup.command_at(31_000, Command::Resume).unwrap();
    setup.command_at(32_000, Command::End).unwrap();
    assert!(!setup.session.counting_down());
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
}

#[test]
fn each_occasion_for_the_lights_is_chosen_on_its_own() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_lights = Some(StartLightSettings {
        race: Some(StartMode::F1),
        qualifying: None,
        resume: None,
        power: true,
        false_start: FalseStart::Abort,
        roll_out: Duration::from_secs(2),
    });
    let mut setup = with_profile(profile);
    setup.session.hold = || 0.0;
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    setup.command_at(1_000, Command::Discard).unwrap();

    setup.session.select_kind(SessionKind::Race).unwrap();
    setup.command_at(2_000, Command::Start).unwrap();
    assert!(setup.session.counting_down());
    tick_at(&mut setup, 6_200);
    setup.command_at(7_000, Command::Pause).unwrap();
    setup.command_at(8_000, Command::Resume).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

/// `with_lights` whose race starts in `mode`.
fn with_race_mode(mode: StartMode, false_start: FalseStart) -> Setup {
    with_light_settings(StartLightSettings {
        race: Some(mode),
        ..lights(false_start)
    })
}

/// The lights of `mode` counting down at `step` with `red` reds and
/// the `ambers` on.
fn counting(mode: StartModeDto, step: u8, red: u8, ambers: u8) -> Option<StartLightsDto> {
    Some(StartLightsDto {
        counting: true,
        step,
        red,
        ambers,
        ..dark(mode)
    })
}

#[test]
fn the_f1_lights_show_their_mode_and_step() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(shown_lights(&setup), counting(StartModeDto::F1, 1, 1, 0));
    tick_at(&mut setup, 3_000);
    assert_eq!(shown_lights(&setup), counting(StartModeDto::F1, 4, 4, 0));
    tick_at(&mut setup, 4_199);
    assert_eq!(shown_lights(&setup), counting(StartModeDto::F1, 5, 5, 0));
    tick_at(&mut setup, 4_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(shown_lights(&setup), green_of(StartModeDto::F1));
}

#[test]
fn the_traffic_light_counts_three_steps_without_a_hold() {
    let mut setup = with_race_mode(StartMode::TrafficLight, FalseStart::Abort);
    setup.session.hold = || 1.0;
    let mode = StartModeDto::TrafficLight;
    setup.command_at(0, Command::Start).unwrap();
    assert!(setup.session.counting_down());
    // Red, then red and yellow (amber bit 0) twice.
    assert_eq!(shown_lights(&setup), counting(mode, 1, 1, 0));
    tick_at(&mut setup, 999);
    assert_eq!(shown_lights(&setup), counting(mode, 1, 1, 0));
    tick_at(&mut setup, 1_000);
    assert_eq!(shown_lights(&setup), counting(mode, 2, 1, 1));
    tick_at(&mut setup, 2_999);
    assert_eq!(shown_lights(&setup), counting(mode, 3, 1, 1));
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    tick_at(&mut setup, 3_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.start_lights, green_of(mode));
    tick_at(&mut setup, 6_000);
    assert_eq!(shown_lights(&setup), None);
}

#[test]
fn the_drag_sportsman_lights_its_ambers_one_after_the_other() {
    let mut setup = with_race_mode(StartMode::DragSportsman, FalseStart::Abort);
    let mode = StartModeDto::DragSportsman;
    setup.command_at(0, Command::Start).unwrap();
    // Dark during the hold, 0.2 s here.
    assert_eq!(shown_lights(&setup), counting(mode, 0, 0, 0));
    tick_at(&mut setup, 200);
    assert_eq!(shown_lights(&setup), counting(mode, 1, 0, 0b001));
    tick_at(&mut setup, 700);
    assert_eq!(shown_lights(&setup), counting(mode, 2, 0, 0b010));
    tick_at(&mut setup, 1_699);
    assert_eq!(shown_lights(&setup), counting(mode, 3, 0, 0b100));
    tick_at(&mut setup, 1_700);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(shown_lights(&setup), green_of(mode));
}

#[test]
fn the_drag_pro_lights_all_ambers_then_green() {
    let mut setup = with_race_mode(StartMode::DragPro, FalseStart::Abort);
    // The hold comes from the same random source as the five-light start's.
    setup.session.hold = || 1.0;
    let mode = StartModeDto::DragPro;
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 2_999);
    assert_eq!(shown_lights(&setup), counting(mode, 0, 0, 0));
    tick_at(&mut setup, 3_000);
    assert_eq!(shown_lights(&setup), counting(mode, 1, 0, 0b111));
    tick_at(&mut setup, 3_399);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    tick_at(&mut setup, 3_400);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(shown_lights(&setup), green_of(mode));
}

#[test]
fn race_control_starts_at_once_with_green() {
    let mut setup = with_race_mode(StartMode::RaceControl, FalseStart::Abort);
    setup.command_at(1_000, Command::Start).unwrap();
    assert!(!setup.session.counting_down());
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.elapsed_ms, 0);
    assert_eq!(snapshot.start_lights, green_of(StartModeDto::RaceControl));
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::RaceStarted]
    );
    // No countdown, so no false start: the first pass is a lap.
    setup.pass(1, 3_000);
    assert_eq!(setup.laps(), [(1, 1), (0, 0)]);
    use ResultEventKind as K;
    assert_eq!(
        log_of(&setup)[..2],
        [(K::LightsOut, 0.0, None, None), (K::Start, 0.0, None, None)]
    );
    tick_at(&mut setup, 4_000);
    assert_eq!(shown_lights(&setup), None);
}

#[test]
fn race_control_starts_at_once_on_a_controller_with_start_lights_of_its_own() {
    let mut setup = with_own_lights(FalseStart::Abort);
    setup.session.race_profile.start_lights = Some(StartLightSettings {
        race: Some(StartMode::RaceControl),
        ..lights(FalseStart::Abort)
    });
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

#[test]
fn a_controller_with_start_lights_of_its_own_counts_down_any_other_mode() {
    let mut setup = with_own_lights(FalseStart::Abort);
    setup.session.race_profile.start_lights = Some(StartLightSettings {
        race: Some(StartMode::TrafficLight),
        ..lights(FalseStart::Abort)
    });
    setup.command_at(0, Command::Start).unwrap();
    report(&mut setup, 1_000, |at| TrackEvent::StartLights {
        red: 2,
        at,
    });
    tick_at(&mut setup, 5_000);
    assert!(setup.session.counting_down());
    // Its reds show, as five-light start lights.
    assert_eq!(shown_lights(&setup), red(2));
    report(&mut setup, 6_000, |at| TrackEvent::LightsOut { at });
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

#[test]
fn a_le_mans_start_sends_the_drivers_off_and_cuts_the_power_until_green() {
    let mut setup = with_race_mode(StartMode::LeMans, FalseStart::Abort);
    let mode = StartModeDto::LeMans;
    assert!(power(&setup));
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::ToStartPositions]
    );
    // Dark and without power while the drivers get ready, although
    // the race profile keeps the power on during countdowns.
    assert_eq!(shown_lights(&setup), counting(mode, 0, 0, 0));
    assert!(!power(&setup));
    tick_at(&mut setup, 2_999);
    assert!(!power(&setup));
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    tick_at(&mut setup, 3_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.start_lights, green_of(mode));
    assert!(snapshot.track_power);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::RaceStarted]
    );
}

#[test]
fn a_le_mans_start_waits_a_random_three_to_eight_seconds() {
    let mut setup = with_race_mode(StartMode::LeMans, FalseStart::Abort);
    setup.session.hold = || 1.0;
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 7_999);
    assert!(setup.session.counting_down());
    tick_at(&mut setup, 8_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

#[test]
fn a_false_start_called_off_stays_red_for_three_seconds() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 2_500);
    assert!(!setup.session.counting_down());
    let shown = Some(StartLightsDto {
        false_starts: vec![1],
        ..dark(StartModeDto::F1)
    });
    assert_eq!(shown_lights(&setup), shown);
    tick_at(&mut setup, 5_499);
    assert_eq!(shown_lights(&setup), shown);
    tick_at(&mut setup, 5_500);
    assert_eq!(shown_lights(&setup), None);
}

#[test]
fn a_false_start_on_a_drag_tree_lights_its_red() {
    let mut setup = with_race_mode(StartMode::DragPro, FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 100);
    assert_eq!(
        shown_lights(&setup),
        Some(StartLightsDto {
            red: 1,
            false_starts: vec![0],
            ..dark(StartModeDto::DragPro)
        })
    );
    // A new countdown begins without it.
    setup.command_at(1_000, Command::Start).unwrap();
    assert_eq!(
        shown_lights(&setup),
        counting(StartModeDto::DragPro, 0, 0, 0)
    );
}

#[test]
fn a_reported_false_start_stays_red_until_three_seconds_after_the_start() {
    let mut setup = with_race_mode(StartMode::DragSportsman, FalseStart::Report);
    let mode = StartModeDto::DragSportsman;
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 100);
    assert_eq!(
        shown_lights(&setup),
        Some(StartLightsDto {
            red: 1,
            false_starts: vec![1],
            ..counting(mode, 0, 0, 0).unwrap()
        })
    );
    setup.pass(0, 600);
    assert_eq!(shown_lights(&setup).unwrap().false_starts, [1, 0]);
    tick_at(&mut setup, 1_700);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    let after = Some(StartLightsDto {
        red: 1,
        green: true,
        false_starts: vec![1, 0],
        ..dark(mode)
    });
    assert_eq!(shown_lights(&setup), after);
    tick_at(&mut setup, 4_699);
    assert_eq!(shown_lights(&setup), after);
    tick_at(&mut setup, 4_700);
    assert_eq!(shown_lights(&setup), None);
}

#[test]
fn a_resume_counts_down_in_its_own_mode_and_the_pause_shows_the_start_mode() {
    let mut setup = with_light_settings(StartLightSettings {
        resume: Some(StartMode::TrafficLight),
        ..lights(FalseStart::Abort)
    });
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.command_at(10_000, Command::Pause).unwrap();
    assert_eq!(shown_lights(&setup), yellow_of(StartModeDto::F1));
    setup.command_at(20_000, Command::Resume).unwrap();
    assert_eq!(
        shown_lights(&setup),
        counting(StartModeDto::TrafficLight, 1, 1, 0)
    );
    tick_at(&mut setup, 23_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(shown_lights(&setup), green_of(StartModeDto::TrafficLight));
    // A pause shows the mode the run was started with again.
    setup.command_at(30_000, Command::Pause).unwrap();
    assert_eq!(shown_lights(&setup), yellow_of(StartModeDto::F1));
}

#[test]
fn a_resume_by_race_control_goes_on_at_once() {
    let mut setup = with_light_settings(StartLightSettings {
        resume: Some(StartMode::RaceControl),
        ..lights(FalseStart::Abort)
    });
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.command_at(10_000, Command::Pause).unwrap();
    setup.command_at(20_000, Command::Resume).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(shown_lights(&setup), green_of(StartModeDto::RaceControl));
}

/// `with_wired_lights` (yellow steady) whose races start in `mode`.
fn with_wired_mode(mode: StartMode, false_start: FalseStart) -> Setup {
    let mut setup = with_wired_lights(false);
    setup.session.race_profile.start_lights = Some(StartLightSettings {
        race: Some(mode),
        ..lights(false_start)
    });
    setup
}

/// A light's lamps: the `red` bits, the `yellow`, the `ambers` bits
/// and the `green`.
fn lit(red: u8, yellow: bool, ambers: u8, green: bool) -> Lamps {
    Lamps {
        red,
        yellow,
        ambers,
        green,
    }
}

const DARK: Lamps = Lamps {
    red: 0,
    yellow: false,
    ambers: 0,
    green: false,
};

/// The lamps of the five-light start lights, the traffic lights and the
/// drag trees.
fn by_type(setup: &Setup) -> (Lamps, Lamps, Lamps) {
    let lights = setup.session.lamps();
    (lights.f1, lights.traffic_light, lights.drag_tree)
}

#[test]
fn a_light_of_another_type_stays_dark_in_a_countdown_but_shows_the_pause() {
    let mut setup = with_wired_lights(false);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(by_type(&setup), (lit(0b1, false, 0, false), DARK, DARK));
    tick_at(&mut setup, 1_000);
    assert_eq!(by_type(&setup), (lit(0b11, false, 0, false), DARK, DARK));
    tick_at(&mut setup, 4_200);
    assert_eq!(by_type(&setup), (lit(0, false, 0, true), DARK, DARK));
    setup.command_at(10_000, Command::Pause).unwrap();
    assert_eq!(
        by_type(&setup),
        (
            lit(0, true, 0, false),
            lit(0, true, 0, false),
            lit(0, false, 0b111, false)
        )
    );
}

#[test]
fn a_traffic_light_at_the_track_counts_down_a_traffic_light_start() {
    let mut setup = with_wired_mode(StartMode::TrafficLight, FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(by_type(&setup), (DARK, lit(1, false, 0, false), DARK));
    tick_at(&mut setup, 1_000);
    assert_eq!(by_type(&setup), (DARK, lit(1, true, 0, false), DARK));
    tick_at(&mut setup, 2_999);
    assert_eq!(by_type(&setup), (DARK, lit(1, true, 0, false), DARK));
    tick_at(&mut setup, 3_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(by_type(&setup), (DARK, lit(0, false, 0, true), DARK));
    tick_at(&mut setup, 6_000);
    assert_eq!(by_type(&setup), (DARK, DARK, DARK));
    // A pause shows on every light, the drag tree with its ambers.
    setup.command_at(10_000, Command::Pause).unwrap();
    assert_eq!(
        by_type(&setup),
        (
            lit(0, true, 0, false),
            lit(0, true, 0, false),
            lit(0, false, 0b111, false)
        )
    );
}

#[test]
fn a_drag_tree_at_the_track_counts_down_a_drag_start() {
    let mut setup = with_wired_mode(StartMode::DragSportsman, FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    // Dark during the hold, 0.2 s here.
    assert_eq!(by_type(&setup), (DARK, DARK, DARK));
    tick_at(&mut setup, 200);
    assert_eq!(by_type(&setup), (DARK, DARK, lit(0, false, 0b001, false)));
    tick_at(&mut setup, 700);
    assert_eq!(by_type(&setup), (DARK, DARK, lit(0, false, 0b010, false)));
    tick_at(&mut setup, 1_200);
    assert_eq!(by_type(&setup), (DARK, DARK, lit(0, false, 0b100, false)));
    tick_at(&mut setup, 1_700);
    assert_eq!(by_type(&setup), (DARK, DARK, lit(0, false, 0, true)));
}

#[test]
fn a_false_start_called_off_lights_the_drag_trees_red_for_three_seconds() {
    let mut setup = with_wired_mode(StartMode::DragPro, FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 100);
    assert!(!setup.session.counting_down());
    assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, false)));
    tick_at(&mut setup, 3_099);
    assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, false)));
    tick_at(&mut setup, 3_100);
    assert_eq!(by_type(&setup), (DARK, DARK, DARK));
}

#[test]
fn a_reported_false_start_lights_the_drag_trees_red_until_after_the_start() {
    let mut setup = with_wired_mode(StartMode::DragSportsman, FalseStart::Report);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 100);
    assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, false)));
    tick_at(&mut setup, 200);
    assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0b001, false)));
    tick_at(&mut setup, 1_700);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, true)));
    tick_at(&mut setup, 4_699);
    assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, true)));
    tick_at(&mut setup, 4_700);
    assert_eq!(by_type(&setup), (DARK, DARK, DARK));
}

#[test]
fn race_control_and_le_mans_show_green_on_every_light() {
    let green = lit(0, false, 0, true);
    let mut race_control = with_wired_mode(StartMode::RaceControl, FalseStart::Abort);
    race_control.command_at(1_000, Command::Start).unwrap();
    assert_eq!(by_type(&race_control), (green, green, green));
    tick_at(&mut race_control, 4_000);
    assert_eq!(by_type(&race_control), (DARK, DARK, DARK));

    let mut le_mans = with_wired_mode(StartMode::LeMans, FalseStart::Abort);
    le_mans.command_at(0, Command::Start).unwrap();
    // Dark while the drivers get ready.
    assert_eq!(by_type(&le_mans), (DARK, DARK, DARK));
    tick_at(&mut le_mans, 3_000);
    assert_eq!(le_mans.session.snapshot().state, RaceStatus::Running);
    assert_eq!(by_type(&le_mans), (green, green, green));
}

#[test]
fn a_controller_with_start_lights_of_its_own_shows_its_reds_on_f1_lights() {
    let mut setup = with_own_lights(FalseStart::Abort);
    setup.session.track.main_device_mut().start_lights = vec![f1_light(false)];
    setup.session.race_profile.start_lights = Some(StartLightSettings {
        race: Some(StartMode::TrafficLight),
        ..lights(FalseStart::Abort)
    });
    setup.command_at(0, Command::Start).unwrap();
    report(&mut setup, 1_000, |at| TrackEvent::StartLights {
        red: 2,
        at,
    });
    assert_eq!(by_type(&setup), (lit(0b11, false, 0, false), DARK, DARK));
    report(&mut setup, 2_000, |at| TrackEvent::LightsOut { at });
    assert_eq!(by_type(&setup), (lit(0, false, 0, true), DARK, DARK));
}

#[test]
fn a_journal_with_start_lights_on_or_off_per_occasion_restores_them() {
    let mut before = with_lights(FalseStart::Abort);
    before.command_at(0, Command::Start).unwrap();
    tick_at(&mut before, 4_200);
    before.pass(1, 6_000);
    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);
    let Some(JournalEntry::Begin { race, .. }) = journal.first_mut() else {
        panic!("the journal begins the run");
    };
    // Journaled now, the occasions name their start mode; before start
    // modes, they were on or off.
    let mut file: serde_json::Value = serde_json::from_str(race).unwrap();
    assert_eq!(file["start_lights"]["race"], "f1");
    file["start_lights"]["race"] = true.into();
    file["start_lights"]["qualifying"] = false.into();
    file["start_lights"]["resume"] = true.into();
    *race = file.to_string();
    let mut after = with_profile(race_profile("r", RaceMode::Laps(10)));
    after.session.offer_recovery(journal, Some(7_000));
    after.session.recover().unwrap();
    let lights = after.session.profile().start_lights.unwrap();
    assert_eq!(
        (lights.race, lights.qualifying, lights.resume),
        (Some(StartMode::F1), None, Some(StartMode::F1))
    );
    assert_eq!(after.session.snapshot().standings[0].lane, 1);
}

#[test]
fn practice_starts_without_lights() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    setup.command_at(1_000, Command::Pause).unwrap();
    assert_eq!(shown_lights(&setup), None);
    setup.command_at(2_000, Command::Resume).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

#[test]
fn qualifying_runs_wait_for_the_lights() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert!(setup.session.counting_down());
    tick_at(&mut setup, 4_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(setup.session.snapshot().kind, SessionKind::Qualifying);
}

#[test]
fn every_heat_waits_for_the_lights() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2]);
    let mut profile = setup.session.race_profile.clone();
    profile.start_lights = Some(lights(FalseStart::Abort));
    setup
        .session
        .set_profiles(vec![track_profile("a", 2)], vec![profile])
        .unwrap();
    setup.session.hold = || 0.0;
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.pass(0, 6_000);
    setup.pass(1, 6_100);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    setup.command_at(10_000, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    assert!(setup.session.counting_down());
    tick_at(&mut setup, 14_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

/// `heats_with_lights` at 10 s, the first heat driven.
fn between_heats_with_lights() -> Setup {
    let mut setup = heats_with_lights();
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    setup.pass(0, 6_000);
    setup.pass(1, 6_100);
    setup.at(10_000);
    setup
}

#[test]
fn the_countdown_to_a_heat_shows_its_drivers() {
    let mut setup = heats_with_lights();
    // The first heat's drivers show before the start.
    let first = [Some(1), Some(2)];
    assert_eq!(lane_drivers(&setup.session.snapshot()), first);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(lane_drivers(&setup.session.snapshot()), first);

    // After a heat its result stays to be read.
    let mut setup = between_heats_with_lights();
    let snapshot = setup.session.snapshot();
    assert_eq!(lane_drivers(&snapshot), first);
    assert_eq!(laps_by_lane(&snapshot), [(0, 1), (1, 1)]);
    assert_eq!(snapshot.meeting.unwrap().shown_heat, Some(0));

    setup.command_at(10_000, Command::Start).unwrap();
    assert_second_heat_up(&setup);
    tick_at(&mut setup, 14_200);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(lane_drivers(&snapshot), [Some(3), Some(1)]);
    assert_eq!(snapshot.meeting.unwrap().shown_heat, Some(1));
    setup.pass(0, 17_000);
    setup.pass(1, 18_000);
    // Its result stays in turn.
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    assert_eq!(lane_drivers(&snapshot), [Some(3), Some(1)]);
    assert_eq!(laps_by_lane(&snapshot), [(0, 1), (1, 1)]);
}

#[test]
fn a_countdown_called_off_leaves_the_next_heat_on_show() {
    // By a pause, a false start and a chaos button.
    let aborts: [fn(&mut Setup); 3] = [
        |setup| setup.command_at(11_000, Command::Pause).unwrap(),
        |setup| setup.pass(0, 11_000),
        |setup| chaos(setup, 0, 11_000),
    ];
    for abort in aborts {
        let mut setup = between_heats_with_lights();
        setup.command_at(10_000, Command::Start).unwrap();
        abort(&mut setup);
        assert!(!setup.session.counting_down());
        assert_second_heat_up(&setup);

        // Also after a crash.
        let mut journal = Vec::new();
        journal_of(&mut setup, &mut journal);
        let mut after = heats_with_lights();
        after.session.offer_recovery(journal, Some(12_000));
        after.session.recover().unwrap();
        assert_second_heat_up(&after);

        setup.command_at(20_000, Command::Start).unwrap();
        assert_second_heat_up(&setup);
        tick_at(&mut setup, 24_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    // The race ended instead shows the last heat driven.
    let mut setup = between_heats_with_lights();
    setup.command_at(10_000, Command::Start).unwrap();
    setup.command_at(11_000, Command::End).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    assert_eq!(laps_by_lane(&snapshot), [(0, 1), (1, 1)]);
    assert_eq!(snapshot.meeting.unwrap().shown_heat, Some(0));
}

#[test]
fn a_penalty_waiting_for_the_next_heat_goes_with_the_race_left() {
    // A chaos button in the countdown to the second heat costs its driver
    // a penalty at that heat's start.
    let mut setup = between_heats_with_lights();
    setup.command_at(10_000, Command::Start).unwrap();
    chaos(&mut setup, 0, 11_000);
    setup.command_at(20_000, Command::Start).unwrap();
    tick_at(&mut setup, 24_200);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.penalties.len(), 1);
    assert_eq!(snapshot.penalties[0].lane, 0);

    // Thrown away, restarted or ended and left, the race takes it along:
    // the first heat of the next is not that heat.
    let leave: [fn(&mut Setup); 3] = [
        |setup| setup.command_at(12_000, Command::Discard).unwrap(),
        |setup| setup.command_at(12_000, Command::Restart).unwrap(),
        |setup| {
            setup.command_at(12_000, Command::End).unwrap();
            setup.command_at(13_000, Command::BackToSetup).unwrap();
        },
    ];
    for leave in leave {
        let mut setup = between_heats_with_lights();
        setup.command_at(10_000, Command::Start).unwrap();
        chaos(&mut setup, 0, 11_000);
        leave(&mut setup);
        setup.command_at(20_000, Command::Start).unwrap();
        tick_at(&mut setup, 24_200);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.meeting.unwrap().current_heat, Some(0));
        assert_eq!(snapshot.penalties, []);
    }
}

/// The race of `setup` in a service started again at `clock`.
fn after_a_crash(setup: &mut Setup, journal: &mut Vec<JournalEntry>, clock: u64) -> Setup {
    journal_of(setup, journal);
    let text = serde_json::to_string(journal).unwrap();
    let mut after = heats_with_lights();
    after.at(clock);
    after
        .session
        .offer_recovery(serde_json::from_str(&text).unwrap(), Some(clock));
    after.session.recover().unwrap();
    after
}

fn penalties_given(setup: &Setup) -> Vec<(Option<usize>, usize, PenaltySource)> {
    let penalties = setup.session.snapshot().penalties.into_iter();
    let given = penalties.map(|penalty| (penalty.heat, penalty.lane, penalty.source));
    given.collect()
}

#[test]
fn a_penalty_waiting_for_the_next_heat_survives_a_crash() {
    for source in [PenaltySource::FalseStart, PenaltySource::Chaos] {
        let mut setup = between_heats_with_lights();
        setup.session.race_profile.penalties.false_start = Some(Penalty::Laps(1));
        setup.command_at(10_000, Command::Start).unwrap();
        match source {
            PenaltySource::Chaos => chaos(&mut setup, 1, 11_000),
            _ => setup.pass(1, 11_000),
        }
        assert_eq!(penalties_given(&setup), []);

        let mut journal = Vec::new();
        let mut after = after_a_crash(&mut setup, &mut journal, 12_000);
        // And once more, before anything else happened.
        let mut after = after_a_crash(&mut after, &mut journal, 13_000);
        for setup in [&mut setup, &mut after] {
            setup.command_at(20_000, Command::Start).unwrap();
            tick_at(setup, 24_200);
            assert_eq!(lane_drivers(&setup.session.snapshot())[1], Some(1));
            assert_eq!(penalties_given(setup), [(Some(1), 1, source)]);
        }

        // Given, it waits no more: neither after another crash nor when
        // the heat is driven again.
        let mut again = after_a_crash(&mut after, &mut journal, 25_000);
        assert_eq!(penalties_given(&again), [(Some(1), 1, source)]);
        again.command_at(26_000, Command::DiscardHeat).unwrap();
        again.command_at(30_000, Command::Start).unwrap();
        tick_at(&mut again, 34_200);
        assert_eq!(again.session.snapshot().state, RaceStatus::Running);
        assert_eq!(penalties_given(&again), []);
    }
}

#[test]
fn a_penalty_waiting_goes_with_the_race_left_after_a_crash() {
    let leave: [fn(&mut Setup); 3] = [
        |setup| setup.command_at(14_000, Command::Discard).unwrap(),
        |setup| setup.command_at(14_000, Command::Restart).unwrap(),
        |setup| {
            setup.command_at(14_000, Command::End).unwrap();
            setup.command_at(15_000, Command::BackToSetup).unwrap();
        },
    ];
    for leave in leave {
        let mut setup = between_heats_with_lights();
        setup.command_at(10_000, Command::Start).unwrap();
        chaos(&mut setup, 0, 11_000);
        let mut after = after_a_crash(&mut setup, &mut Vec::new(), 12_000);
        leave(&mut after);
        after.command_at(20_000, Command::Start).unwrap();
        tick_at(&mut after, 24_200);
        assert_eq!(after.session.snapshot().state, RaceStatus::Running);
        assert_eq!(penalties_given(&after), []);
    }
}

#[test]
fn a_race_continued_after_a_crash_takes_no_penalty_meant_for_another_start() {
    // While the race interrupted is offered, someone starts too early in
    // setup: that costs the race then begun, not the one continued.
    let mut setup = between_heats_with_lights();
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let mut after = heats_with_lights();
    after.session.offer_recovery(journal, Some(10_000));
    after.command_at(11_000, Command::Start).unwrap();
    chaos(&mut after, 0, 12_000);
    after.session.recover().unwrap();
    after.command_at(20_000, Command::Start).unwrap();
    tick_at(&mut after, 24_300);
    assert_eq!(after.session.snapshot().state, RaceStatus::Running);
    assert_eq!(penalties_given(&after), []);
}

#[test]
fn a_heat_thrown_away_stays_on_show_with_nothing_driven() {
    let mut setup = between_heats_with_lights();
    setup.command_at(10_000, Command::Start).unwrap();
    tick_at(&mut setup, 14_200);
    setup.pass(0, 17_000);
    setup.command_at(18_000, Command::DiscardHeat).unwrap();
    assert_second_heat_up(&setup);
    // Started at once, without start lights, as well.
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_100);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 13_000);
    setup.command_at(14_000, Command::DiscardHeat).unwrap();
    assert_second_heat_up(&setup);
}

#[test]
fn during_the_countdown_to_a_heat_the_log_stays_with_the_one_before() {
    let time = PenaltyDto::Time { time_ms: 1_000 };
    let mut setup = between_heats_with_lights();
    results(&mut setup);
    // Nothing called up: for the heat just driven.
    give(&mut setup, 10_000, 0, time);
    setup.command_at(10_000, Command::Start).unwrap();
    // A lane names the driver on show, who has not started; the heat
    // before only if it is named.
    assert_eq!(
        setup.session.give_penalty(0, None, time, None),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(
        setup
            .session
            .correct(0, None, CorrectionDto::AdjustLaps { laps: 1 }),
        Err(SessionError::NotAllowed)
    );
    assert!(setup.session.give_penalty(0, Some(1), time, None).is_err());
    setup.session.give_penalty(1, Some(0), time, None).unwrap();
    let heats = |setup: &Setup| -> Vec<_> {
        let penalties = setup.session.snapshot().penalties;
        penalties.iter().map(|p| (p.heat, p.lane)).collect()
    };
    assert_eq!(heats(&setup), [(Some(0), 0), (Some(0), 1)]);
    // The run's result so far is still the first heat's.
    let (_, result) = setup.session.run_result().unwrap();
    assert_eq!(result.heat.unwrap().number, 1);
    let laps: Vec<_> = result.entries.iter().map(|e| e.laps).collect();
    assert_eq!(laps, [1, 1]);
    let given = |events: &[slotpilot_store::ResultEvent]| {
        let penalties = events.iter().filter(|e| e.penalty.is_some());
        penalties.map(|e| (e.at_s, e.lane)).collect::<Vec<_>>()
    };
    assert_eq!(given(&result.events), [(1.9, Some(1)), (1.9, Some(2))]);
    // With its own countdown, not the one to the second heat.
    let countdowns = result
        .events
        .iter()
        .filter(|e| e.kind == ResultEventKind::Countdown);
    assert_eq!(countdowns.count(), 1);

    // A chaos button that calls the start off costs the next heat's
    // driver time, not whoever drove there before.
    chaos(&mut setup, 0, 11_000);
    assert_eq!(heats(&setup).len(), 2);
    setup.command_at(20_000, Command::Start).unwrap();
    tick_at(&mut setup, 24_200);
    assert_eq!(heats(&setup)[2..], [(Some(1), 0)]);
    setup.pass(0, 27_000);
    setup.pass(1, 28_000);
    let (saved, _) = results(&mut setup);
    let last = saved
        .iter()
        .find(|r| r.heat.as_ref().is_some_and(|h| h.number == 2));
    let kinds: Vec<_> = last.unwrap().events.iter().map(|e| e.kind).collect();
    for kind in [
        ResultEventKind::Countdown,
        ResultEventKind::CountdownAborted,
    ] {
        assert!(kinds.contains(&kind), "{kinds:?}");
    }
}

#[test]
fn the_countdown_to_a_qualifying_run_names_its_driver() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_lights = Some(lights(FalseStart::Abort));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    let mut setup = with_profile(profile);
    setup.session.hold = || 0.0;
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    assert_eq!(setup.session.snapshot().qualifying.run, [0]);
    setup.pass(0, 8_000);
    // The next one from the end of the run on.
    assert_eq!(setup.session.snapshot().qualifying.run, [1]);
    setup.command_at(10_000, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().qualifying.run, [1]);
    assert_eq!(setup.session.snapshot().elapsed_ms, 0);
    setup.command_at(11_000, Command::Pause).unwrap();
    assert_eq!(setup.session.snapshot().qualifying.run, [1]);
}

#[test]
fn a_start_that_cannot_happen_is_refused_before_the_countdown() {
    let mut setup = meeting(2, 2, rotation(), &[]);
    let mut profile = setup.session.race_profile.clone();
    profile.start_lights = Some(lights(FalseStart::Abort));
    setup
        .session
        .set_profiles(vec![track_profile("a", 2)], vec![profile])
        .unwrap();
    assert_eq!(
        setup.command_at(0, Command::Start),
        Err(SessionError::NoEntrants)
    );
    assert!(!setup.session.counting_down());
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    assert_eq!(
        setup.command_at(5_000, Command::Resume),
        Err(SessionError::NotAllowed)
    );
}
