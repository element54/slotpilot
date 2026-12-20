//! Tests of a session on a Carrera Digital Control Unit as the main
//! device: its own start lights for every start and resume, false starts
//! without a car, and what it leaves out.

use super::*;

/// A two-lane track on a Control Unit on its cable.
fn control_unit_track() -> TrackProfile {
    let mut track = track_profile("cu", 2);
    track.devices[0].connection = slotpilot_store::ControllerChoice::CarreraCuSerial {
        port: "COM9".into(),
    };
    track
}

/// A session on a Control Unit racing under `profile`.
fn on_control_unit(profile: RaceProfile) -> Setup {
    let mut setup = Setup::with(vec![control_unit_track()], vec![profile]);
    setup.session.hold = || 0.0;
    setup
}

fn report(setup: &mut Setup, millis: u64, event: impl FnOnce(Timestamp) -> TrackEvent) {
    setup.at(millis);
    setup
        .session
        .track_event(event(Timestamp::from_millis(millis)));
}

/// Counts down on the Control Unit from `from` and lets its lights go out
/// 5 s later.
fn count_down(setup: &mut Setup, from: u64) {
    for red in 1..=5 {
        report(setup, from + u64::from(red) * 1_000, |at| {
            TrackEvent::StartLights { red, at }
        });
    }
    report(setup, from + 5_500, |at| TrackEvent::LightsOut { at });
}

#[test]
fn every_start_and_resume_counts_down_on_the_control_unit_whatever_the_race_profile_says() {
    // A race profile without start lights, and one with a Le Mans start
    // and starting at once after a pause.
    let without = race_profile("r", RaceMode::Laps(10));
    let mut le_mans = race_profile("r", RaceMode::Laps(10));
    le_mans.start_lights = Some(StartLightSettings {
        race: Some(StartMode::LeMans),
        resume: None,
        ..lights(FalseStart::Report)
    });
    for profile in [without, le_mans] {
        let mut setup = on_control_unit(profile);
        setup.command_at(0, Command::Start).unwrap();
        assert!(setup.session.counting_down());
        assert_eq!(setup.session.take_announcements(), []);
        let lights = shown_lights(&setup).unwrap();
        assert_eq!(lights.mode, crate::protocol::StartModeDto::F1);
        assert!(setup.session.snapshot().track_power);
        count_down(&mut setup, 0);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        setup.command_at(10_000, Command::Pause).unwrap();
        setup.command_at(11_000, Command::Resume).unwrap();
        assert!(setup.session.counting_down());
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        count_down(&mut setup, 11_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }
}

#[test]
fn practice_starts_at_once_and_resumes_with_the_countdown() {
    let mut setup = on_control_unit(race_profile("r", RaceMode::Laps(10)));
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    setup.command_at(1_000, Command::Pause).unwrap();
    setup.command_at(2_000, Command::Resume).unwrap();
    assert!(setup.session.counting_down());
}

#[test]
fn a_false_start_without_its_car_counts_down_again_without_a_penalty() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.penalties.false_start = Some(Penalty::Time(Duration::from_secs(5)));
    let mut setup = on_control_unit(profile);
    setup.command_at(0, Command::Start).unwrap();
    report(&mut setup, 1_000, |at| TrackEvent::StartLights {
        red: 1,
        at,
    });
    report(&mut setup, 2_000, |at| TrackEvent::StartLights {
        red: 2,
        at,
    });
    report(&mut setup, 2_300, |at| TrackEvent::FalseStart {
        lane: None,
        at,
    });
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::FalseStartRestart]
    );
    // Counting down again, from no red light.
    assert!(setup.session.counting_down());
    assert_eq!(shown_lights(&setup).unwrap().red, 0);
    count_down(&mut setup, 3_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert!(snapshot.penalties.is_empty());
    assert!(
        snapshot
            .standings
            .iter()
            .all(|standing| standing.penalty_ms == 0)
    );
}

#[test]
fn a_pursuit_race_starts_everyone_together_on_a_control_unit() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.pursuit = Some(slotpilot_core::PursuitRules {
        order: slotpilot_core::PursuitOrder::Pursuit,
        max_gap: Duration::from_secs(30),
    });
    let mut setup = on_control_unit(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.qualifying_best = [(1, 4_000), (2, 5_000)].into();
    assert!(setup.session.pursuit_gaps().is_empty());
    assert!(!setup.session.pursuit_without_qualifying());
}

#[test]
fn a_run_keeps_the_control_units_fuel_as_it_began_also_when_recovered() {
    let mut before = on_control_unit(race_profile("r", RaceMode::Laps(10)));
    report(&mut before, 0, |at| TrackEvent::FuelMode {
        mode: slotpilot_cc::FuelMode::On,
        pit_lane: true,
        at,
    });
    report(&mut before, 0, |at| TrackEvent::Fuel {
        lane: 0,
        level: 15,
        at,
    });
    let run = before.session.status_now().control_unit.unwrap();
    assert_eq!(run.fuel, FuelSourceDto::ControlUnit);
    before.command_at(0, Command::Start).unwrap();
    count_down(&mut before, 0);
    report(&mut before, 7_000, |at| TrackEvent::Fuel {
        lane: 0,
        level: 9,
        at,
    });
    // A stop in the pit lane counts; the race profile's fuel is off.
    report(&mut before, 8_000, |at| TrackEvent::PitLane {
        lane: 0,
        in_pit: true,
        at,
    });
    report(&mut before, 10_000, |at| TrackEvent::PitLane {
        lane: 0,
        in_pit: false,
        at,
    });
    let snapshot = before.session.snapshot();
    assert_eq!(snapshot.standings[0].pit_stops, 1);
    assert_eq!(snapshot.standings[0].fuel.as_ref().unwrap().percent, 60);
    assert_eq!(
        snapshot.track.lanes[0].refuel,
        crate::protocol::RefuelDto::Sensor
    );
    // The switch turned off during the run changes nothing of it.
    report(&mut before, 11_000, |at| TrackEvent::FuelMode {
        mode: slotpilot_cc::FuelMode::Off,
        pit_lane: true,
        at,
    });
    let run = before.session.status_now().control_unit.unwrap();
    assert_eq!((run.fuel, run.changed), (FuelSourceDto::ControlUnit, true));
    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);

    // After a crash the Control Unit's switch stands at OFF: the run
    // recovered keeps the fuel it began with, and its stops.
    let mut after = on_control_unit(race_profile("r", RaceMode::Laps(10)));
    report(&mut after, 0, |at| TrackEvent::FuelMode {
        mode: slotpilot_cc::FuelMode::Off,
        pit_lane: false,
        at,
    });
    after.session.offer_recovery(journal, Some(11_000));
    after.session.recover().unwrap();
    let run = after.session.status_now().control_unit.unwrap();
    assert_eq!(run.fuel, FuelSourceDto::ControlUnit);
    assert!(run.pit_lane && run.changed);
    assert_eq!(after.session.snapshot().standings[0].pit_stops, 1);
}
