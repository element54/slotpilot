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
