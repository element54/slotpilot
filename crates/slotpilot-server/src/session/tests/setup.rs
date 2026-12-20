//! Tests of setup: profiles, choices kept across a restart, entrants and
//! the start order.

use super::*;

/// A session with tracks "a", "b" and race profiles "x", "y".
fn two_of_each() -> Setup {
    Setup::with(
        vec![track_profile("a", 2), track_profile("b", 4)],
        vec![
            race_profile("x", RaceMode::Laps(10)),
            race_profile("y", RaceMode::Laps(20)),
        ],
    )
}

#[test]
fn the_series_choice_is_kept_with_the_setup_choices() {
    let mut before = two_of_each();
    let choice = SeriesChoice {
        series: 4,
        round: Some(9),
    };
    before.session.set_series_choice(Some(choice));
    let choices = before.session.setup_choices();
    assert_eq!(choices.series, Some(choice));
    assert_eq!(before.session.snapshot().series_choice, Some(choice));
    let json = serde_json::to_string(&choices).unwrap();
    let mut after = two_of_each();
    after
        .session
        .restore_choices(&serde_json::from_str(&json).unwrap(), Vec::new())
        .unwrap();
    assert_eq!(after.session.series_choice(), Some(choice));
    // Choices kept before there were series have none.
    let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
    old.as_object_mut().unwrap().remove("series");
    let old: SetupChoices = serde_json::from_value(old).unwrap();
    assert_eq!(old.series, None);
}

#[test]
fn the_name_of_the_next_run_is_kept_with_the_setup_choices() {
    let mut before = two_of_each();
    before.session.name_next_run(Some("Club race".to_owned()));
    let choices = before.session.setup_choices();
    assert_eq!(choices.next_run_name.as_deref(), Some("Club race"));
    let json = serde_json::to_string(&choices).unwrap();
    let mut after = two_of_each();
    after
        .session
        .restore_choices(&serde_json::from_str(&json).unwrap(), Vec::new())
        .unwrap();
    assert_eq!(
        after.session.snapshot().next_run_name.as_deref(),
        Some("Club race")
    );
    // Choices kept before the name was shared have none; without one,
    // none is written.
    let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
    old.as_object_mut().unwrap().remove("next_run_name");
    let old: SetupChoices = serde_json::from_value(old).unwrap();
    assert_eq!(old.next_run_name, None);
    assert!(
        !serde_json::to_string(&old)
            .unwrap()
            .contains("next_run_name")
    );
    // A name no start would take is dropped.
    let mut long = choices.clone();
    long.next_run_name = Some("x".repeat(61));
    after.session.restore_choices(&long, Vec::new()).unwrap();
    assert_eq!(after.session.snapshot().next_run_name, None);
}

#[test]
fn setup_choices_are_restored_after_a_restart() {
    let mut before = two_of_each();
    before.session.select_track("b").unwrap();
    before.session.select_race("y").unwrap();
    before.session.select_kind(SessionKind::Practice).unwrap();
    before
        .session
        .set_entrants(vec![entrant(3), entrant(1)])
        .unwrap();
    before.session.set_start_order(StartOrder::Random).unwrap();
    let choices = before.session.setup_choices();
    assert_eq!(choices.track, "b");
    assert_eq!(choices.race, "y");
    assert_eq!(choices.kind, SessionKind::Practice);
    assert_eq!(
        choices.entrants,
        [
            EntrantInput {
                driver: 3,
                car: Some(30),
                team: None,
                co_drivers: Vec::new()
            },
            EntrantInput {
                driver: 1,
                car: Some(10),
                team: None,
                co_drivers: Vec::new()
            }
        ]
    );
    assert_eq!(choices.order, StartOrder::Random);

    let mut after = two_of_each();
    after
        .session
        .restore_choices(&choices, vec![entrant(3), entrant(1)])
        .unwrap();
    // The same draw, not a new one.
    assert_eq!(after.session.setup_choices(), choices);
    let snapshot = after.session.snapshot();
    assert_eq!(snapshot.kind, SessionKind::Practice);
    assert_eq!(snapshot.track.lanes.len(), 4);
}

#[test]
fn restored_choices_skip_what_is_gone() {
    let mut before = two_of_each();
    before.session.select_track("b").unwrap();
    before.session.select_race("y").unwrap();
    before
        .session
        .set_entrants(vec![entrant(1), entrant(2)])
        .unwrap();
    before.session.set_start_order(StartOrder::Random).unwrap();
    let mut choices = before.session.setup_choices();
    choices.track = "gone".into();

    // Driver 2 was deleted meanwhile.
    let mut after = two_of_each();
    after
        .session
        .restore_choices(&choices, vec![entrant(1)])
        .unwrap();
    let restored = after.session.setup_choices();
    assert_eq!(restored.track, "a");
    assert_eq!(restored.race, "y");
    assert_eq!(restored.entrants.len(), 1);
    // The remaining driver was drawn: no new draw.
    assert_eq!(restored.draw, choices.draw);
}

#[test]
fn choices_are_restored_only_in_setup() {
    let mut setup = two_of_each();
    let choices = setup.session.setup_choices();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.restore_choices(&choices, Vec::new()),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn a_session_needs_profiles() {
    let (_sim, connection) = Simulator::new(2);
    let controller = connection.controller;
    let none = Session::new(
        main_device(controller.clone()),
        vec![],
        vec![race_profile("r", RaceMode::Laps(1))],
    );
    assert!(matches!(none, Err(SessionError::NoProfiles)));
    let none = Session::new(main_device(controller), vec![track_profile("a", 2)], vec![]);
    assert!(matches!(none, Err(SessionError::NoProfiles)));
}

#[test]
fn the_devices_go_by_the_ids_of_the_chosen_track() {
    let (_sim, connection) = Simulator::new(2);
    let mut due = track_profile("b", 2);
    let due_id = slotpilot_store::DeviceId::new("due").unwrap();
    due.devices[0].id = due_id;
    let mut session = Session::new(
        main_device(connection.controller),
        vec![track_profile("a", 2), due],
        vec![race_profile("r", RaceMode::Laps(1))],
    )
    .unwrap();
    let simulator = slotpilot_store::DeviceId::new("simulator").unwrap();
    let (_, other) = Simulator::new(2);
    assert!(session.attach_device(simulator, other.controller.clone()));
    session.select_track("b").unwrap();
    // A device of the track chosen before is not taken any more.
    assert!(!session.attach_device(simulator, other.controller.clone()));
    assert!(session.attach_device(due_id, other.controller));
}

#[test]
fn profiles_are_chosen_before_the_start() {
    let mut setup = Setup::with(
        vec![track_profile("a", 2), track_profile("b", 4)],
        vec![
            race_profile("short", RaceMode::Laps(10)),
            race_profile("timed", RaceMode::Time(Duration::from_secs(300))),
        ],
    );
    assert_eq!(setup.session.select_track("b"), Ok(()));
    assert_eq!(setup.session.select_race("timed"), Ok(()));
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.track.id, "b");
    assert_eq!(snapshot.standings.len(), 4);
    assert_eq!(
        snapshot.mode,
        Mode::Time {
            duration_ms: 300_000
        }
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(3, 4_000);
    assert_eq!(setup.session.snapshot().standings[0].lane, 3);
}

#[test]
fn unknown_profiles_cannot_be_chosen() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    assert_eq!(
        setup.session.select_track("x"),
        Err(SessionError::UnknownProfile)
    );
    assert_eq!(
        setup.session.select_race("x"),
        Err(SessionError::UnknownProfile)
    );
}

#[test]
fn profiles_cannot_change_once_a_race_exists() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.select_track("a"),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(
        setup.session.select_race("r"),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(
        setup.session.set_profiles(
            vec![track_profile("a", 2)],
            vec![race_profile("r", RaceMode::Laps(3))]
        ),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn reloaded_profiles_keep_the_choice_if_it_still_exists() {
    let mut setup = Setup::with(
        vec![track_profile("a", 2), track_profile("b", 4)],
        vec![race_profile("r", RaceMode::Laps(10))],
    );
    setup.session.select_track("b").unwrap();
    assert_eq!(setup.session.chosen_profiles(), ("b", "r"));
    let reloaded = setup.session.set_profiles(
        vec![track_profile("a", 2), track_profile("b", 3)],
        vec![race_profile("s", RaceMode::Laps(5))],
    );
    assert_eq!(reloaded, Ok(()));
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.track.id, "b");
    assert_eq!(
        snapshot.track.lanes.len(),
        3,
        "the reloaded content is used"
    );
    assert_eq!(
        snapshot.race_profile.id, "s",
        "a vanished choice falls back to the first"
    );
    assert_eq!(setup.session.chosen_profiles(), ("b", "s"));
}

#[test]
fn reloading_without_profiles_is_refused_and_keeps_the_old_ones() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    assert_eq!(
        setup
            .session
            .set_profiles(vec![], vec![race_profile("s", RaceMode::Laps(5))]),
        Err(SessionError::NoProfiles)
    );
    assert_eq!(setup.session.snapshot().race_profile.id, "r");
}
