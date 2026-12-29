//! Tests of the snapshot the browsers get of a new session.

use super::*;

#[test]
fn a_new_session_waits_for_the_start_and_lists_every_lane() {
    let setup = Setup::new(RaceMode::Laps(10));
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Setup);
    assert_eq!(snapshot.mode, Mode::Laps { laps: 10 });
    assert_eq!(snapshot.elapsed_ms, 0);
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
}

#[test]
fn snapshot_shows_who_drives_on_each_lane() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    let anna = DriverRef {
        photo: Some("/api/drivers/7/photo?v=1".into()),
        ..DriverRef::named(7, "Anna", "ANN")
    };
    let car = CarRef {
        id: 3,
        name: "GT3".into(),
        scale: Some(24),
        photo: Some("/api/cars/3/photo?v=1".into()),
    };
    // An entry for every possible lane; the track has two.
    let mut entries = vec![LaneEntry::default(); 8];
    entries[1] = LaneEntry {
        driver: Some(anna.clone()),
        car: Some(car.clone()),
        team: None,
        drivers: Vec::new(),
    };
    setup.session.set_lane_entries(entries);
    let lanes = setup.session.snapshot().track.lanes;
    assert_eq!(lanes.len(), 2);
    assert_eq!((&lanes[0].driver, &lanes[0].car), (&None, &None));
    assert_eq!((&lanes[1].driver, &lanes[1].car), (&Some(anna), &Some(car)));

    // Fewer entries than lanes: the rest have nobody.
    setup.session.set_lane_entries(Vec::new());
    assert_eq!(setup.session.snapshot().track.lanes[1].driver, None);
}

#[test]
fn a_lane_has_the_scale_of_the_race_profile_else_of_its_car() {
    let car = |scale| LaneEntry {
        car: Some(CarRef {
            id: 3,
            name: "GT3".into(),
            scale,
            photo: None,
        }),
        ..LaneEntry::default()
    };
    let scales = |setup: &mut Setup, entries| {
        setup.session.set_lane_entries(entries);
        let lanes = setup.session.snapshot().track.lanes;
        lanes.iter().map(|lane| lane.scale).collect::<Vec<_>>()
    };

    let mut setup = Setup::new(RaceMode::Laps(10));
    let entries = vec![car(Some(24)), car(None)];
    assert_eq!(scales(&mut setup, entries.clone()), [Some(24), None]);

    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.scale = Some(32);
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    assert_eq!(scales(&mut setup, entries), [Some(32), Some(32)]);
    assert_eq!(scales(&mut setup, Vec::new()), [Some(32), Some(32)]);
}

#[test]
fn snapshot_describes_the_chosen_profiles_and_the_choice() {
    let setup = Setup::with(
        vec![track_profile("a", 2), track_profile("b", 4)],
        vec![race_profile("r", RaceMode::Laps(10))],
    );
    let snapshot = setup.session.snapshot();
    assert_eq!(
        snapshot.track,
        TrackDto {
            id: "a".into(),
            name: "Track a".into(),
            logo: None,
            lanes: vec![
                LaneDto {
                    name: Some("Left".into()),
                    color: "#000000".into(),
                    driver: None,
                    car: None,
                    refuel: RefuelDto::StartFinish,
                    length_cm: Some(1_235),
                    scale: None,
                    team: None,
                    drivers: Vec::new(),
                    green_in_ms: None,
                    driver_unknown: false,
                },
                LaneDto {
                    name: None,
                    color: "#000001".into(),
                    driver: None,
                    car: None,
                    refuel: RefuelDto::StartFinish,
                    length_cm: None,
                    scale: None,
                    team: None,
                    drivers: Vec::new(),
                    green_in_ms: None,
                    driver_unknown: false,
                },
            ],
            power_relays: true,
            chaos_buttons: true,
            shared_chaos: Vec::new(),
            marks_per_lap: None,
        }
    );
    assert_eq!(
        snapshot.race_profile,
        ProfileRef {
            id: "r".into(),
            name: "Race r".into()
        }
    );
    let profiles = setup.session.status_now().profiles;
    let tracks: Vec<_> = profiles.tracks.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(tracks, ["a", "b"]);
    assert_eq!(profiles.races.len(), 1);
}

/// Whether the snapshot says that the race clock runs, after checking that
/// it does: 40 ms later `elapsed_ms` has moved on, or not.
fn clock_runs(setup: &mut Setup, at: u64) -> bool {
    setup.at(at);
    let before = setup.session.snapshot();
    setup.at(at + 40);
    let after = setup.session.snapshot();
    assert_eq!(after.race_clock_running, before.race_clock_running);
    let ran = after.elapsed_ms - before.elapsed_ms;
    assert_eq!(ran, if after.race_clock_running { 40 } else { 0 });
    after.race_clock_running
}

#[test]
fn the_snapshot_says_whether_the_race_clock_runs_also_in_a_pause() {
    for (clock, in_pause) in [
        (RaceClockOnPause::Runs, true),
        (RaceClockOnPause::Stops, false),
    ] {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.rules.pause.race_clock = clock;
        for kind in [
            SessionKind::Race,
            SessionKind::Practice,
            SessionKind::Qualifying,
        ] {
            let mut setup = with_profile(profile.clone());
            setup.session.set_lane_entries(vec![driver(0), driver(1)]);
            setup.session.select_kind(kind).unwrap();
            assert!(!clock_runs(&mut setup, 0));
            setup.command_at(1_000, Command::Start).unwrap();
            assert!(clock_runs(&mut setup, 2_000));
            setup.command_at(3_000, Command::Pause).unwrap();
            assert_eq!(clock_runs(&mut setup, 4_000), in_pause);
            setup.command_at(6_000, Command::Resume).unwrap();
            assert!(clock_runs(&mut setup, 7_000));
            setup.command_at(8_000, Command::End).unwrap();
            assert!(!clock_runs(&mut setup, 9_000));
        }
    }
}

#[test]
fn the_race_clock_stands_while_the_start_lights_count_down_and_between_heats() {
    let mut setup = with_lights(FalseStart::Report);
    setup.command_at(1_000, Command::Start).unwrap();
    assert!(setup.session.counting_down());
    assert!(!clock_runs(&mut setup, 1_500));

    let mut heats = meeting(2, 1, rotation(), &[1, 2]);
    assert!(!clock_runs(&mut heats, 0));
    heats.command_at(1_000, Command::Start).unwrap();
    assert!(clock_runs(&mut heats, 2_000));
    heats.pass(0, 5_000);
    heats.pass(1, 6_000);
    assert_eq!(heats.session.snapshot().state, RaceStatus::BetweenRuns);
    assert!(!clock_runs(&mut heats, 7_000));
}
