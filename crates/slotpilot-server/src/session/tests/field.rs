//! Tests of the field: the one list of drivers for every kind of run.

use super::*;
use crate::session::LaneChoices;

/// A session on a two-lane track "a" or a four-lane track "b", with a race
/// profile "r" for a race of 2 laps and "heats" for one in heats.
fn both() -> Setup {
    let mut heats = race_profile("heats", RaceMode::Laps(2));
    heats.meeting = Some(rotation());
    let mut setup = Setup::with(
        vec![track_profile("a", 2), track_profile("b", 4)],
        vec![race_profile("r", RaceMode::Laps(2)), heats],
    );
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    setup
}

/// The field, each by the driver's id with their lane.
fn field(setup: &Setup) -> Vec<(i64, Option<usize>)> {
    setup
        .session
        .status_now()
        .field
        .iter()
        .map(|entry| (entry.entrant.driver.id, entry.lane))
        .collect()
}

fn without_lane(setup: &Setup) -> Vec<i64> {
    let snapshot = setup.session.snapshot();
    snapshot
        .drivers_without_lane
        .iter()
        .map(|entrant| entrant.driver.id)
        .collect()
}

fn entrants(ids: &[i64]) -> Vec<EntrantDto> {
    ids.iter().copied().map(entrant).collect()
}

#[test]
fn the_field_stays_whatever_is_chosen_next() {
    let mut setup = both();
    setup.session.select_race("heats").unwrap();
    setup.session.set_entrants(entrants(&[3, 1, 2])).unwrap();
    assert_eq!(start_order(&setup), [3, 1, 2]);
    let listed = [(3, Some(0)), (1, Some(1)), (2, None)];
    for kind in [
        SessionKind::Practice,
        SessionKind::Qualifying,
        SessionKind::Mini,
        SessionKind::Race,
    ] {
        setup.session.select_kind(kind).unwrap();
        assert_eq!(field(&setup), listed, "{kind:?}");
    }
    setup.session.select_race("r").unwrap();
    assert_eq!(field(&setup), listed);
    assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(3), Some(1)]);
    setup.session.select_track("b").unwrap();
    assert_eq!(field(&setup), [(3, Some(0)), (1, Some(1)), (2, Some(2))]);
    setup.session.select_track("a").unwrap();
    assert_eq!(field(&setup), listed);
}

#[test]
fn drivers_put_on_the_lanes_drive_in_a_race_in_heats_too() {
    let mut setup = both();
    setup
        .session
        .assign_lane(1, Some(entrant(5)), None)
        .unwrap();
    setup
        .session
        .assign_lane(0, Some(entrant(4)), None)
        .unwrap();
    setup.session.select_race("heats").unwrap();
    assert_eq!(start_order(&setup), [5, 4]);
    setup.command_at(0, Command::Start).unwrap();
    let not_now = Err(SessionError::NotAllowed);
    assert_eq!(setup.session.assign_lane(0, None, None), not_now);
    assert_eq!(setup.session.add_entrants(entrants(&[6])), not_now);
    assert_eq!(setup.session.remove_entrant(5), not_now);
    assert_eq!(setup.session.move_entrant(5, 1), not_now);
    assert_eq!(setup.session.place_entrant(5, None), not_now);
}

/// Three drivers on a track with two lanes: a race of one run, a mini race
/// and a qualifying would leave one out.
#[test]
fn nothing_starts_that_would_leave_a_driver_out() {
    let mut setup = both();
    setup.session.set_entrants(entrants(&[1, 2, 3])).unwrap();
    for kind in [SessionKind::Race, SessionKind::Mini] {
        setup.session.select_kind(kind).unwrap();
        assert_eq!(without_lane(&setup), [3], "{kind:?}");
        assert_eq!(
            setup.command_at(0, Command::Start),
            Err(SessionError::DriversWithoutLane)
        );
        assert_eq!(
            setup.session.button_press(),
            ButtonPress::Refused(CommandAction::Start, StartRefusal::DriversWithoutLane)
        );
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    }
    // In a qualifying they take turns.
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    assert!(without_lane(&setup).is_empty());
    assert_eq!(setup.session.button_press(), ButtonPress::Start);
    // In heats everyone drives.
    setup.session.select_kind(SessionKind::Race).unwrap();
    setup.session.select_race("heats").unwrap();
    assert!(without_lane(&setup).is_empty());
    assert_eq!(setup.session.button_press(), ButtonPress::Start);
    // And with a lane for each in one run.
    setup.session.select_race("r").unwrap();
    setup.session.remove_entrant(1).unwrap();
    assert_eq!(field(&setup), [(2, Some(1)), (3, Some(0))]);
    assert!(without_lane(&setup).is_empty());
    setup.command_at(0, Command::Start).unwrap();
}

#[test]
fn a_qualifying_one_after_another_takes_in_who_has_no_lane() {
    let mut setup = qualifying(
        QualifyingLength::Laps(1),
        QualifyingStyle::OneAtATime { lane: 0 },
    );
    setup.session.add_entrants(entrants(&[7])).unwrap();
    let everyone = field(&setup).len();
    setup.command_at(0, Command::Start).unwrap();
    let plan = setup.session.snapshot().qualifying.plan.unwrap();
    assert_eq!(plan.runs.len(), everyone);
}

#[test]
fn practice_starts_with_those_on_the_lanes_and_lists_who_waits() {
    let mut setup = both();
    setup.session.set_entrants(entrants(&[1, 2, 3])).unwrap();
    setup.session.select_kind(SessionKind::Practice).unwrap();
    assert!(without_lane(&setup).is_empty());
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(1), Some(2)]);
    assert_eq!(field(&setup), [(1, Some(0)), (2, Some(1)), (3, None)]);
}

#[test]
fn start_lights_do_not_count_down_to_a_race_that_leaves_a_driver_out() {
    let mut profile = race_profile("r", RaceMode::Laps(2));
    profile.start_lights = Some(StartLightSettings {
        race: Some(StartMode::F1),
        qualifying: None,
        resume: None,
        power: true,
        false_start: FalseStart::Abort,
        roll_out: Duration::ZERO,
    });
    let mut setup = with_profile(profile);
    setup.session.set_entrants(entrants(&[1, 2, 3])).unwrap();
    assert_eq!(
        setup.command_at(0, Command::Start),
        Err(SessionError::DriversWithoutLane)
    );
    assert!(!setup.session.counting_down());
}

#[test]
fn a_race_nobody_was_chosen_for_still_starts_on_every_lane() {
    let mut setup = both();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 2_000);
    assert_eq!(setup.laps().len(), 2);
}

#[test]
fn newcomers_are_drawn_into_the_random_start_order() {
    let mut setup = both();
    setup.session.select_race("heats").unwrap();
    setup.session.set_start_order(StartOrder::Random).unwrap();
    setup
        .session
        .assign_lane(0, Some(entrant(1)), None)
        .unwrap();
    setup.session.add_entrants(entrants(&[2, 3])).unwrap();
    let mut drawn = setup.session.setup_choices().draw;
    drawn.sort_unstable();
    assert_eq!(drawn, [1, 2, 3]);
}

#[test]
fn the_field_and_its_lanes_are_kept_across_a_restart() {
    let mut before = both();
    before.session.set_entrants(entrants(&[1, 2, 3])).unwrap();
    before.session.place_entrant(3, Some(0)).unwrap();
    let choices = before.session.setup_choices();
    assert_eq!(
        choices.lanes,
        Some(LaneChoices {
            places: vec![None, Some(1), Some(0)],
            cars: BTreeMap::new(),
        })
    );
    let json = serde_json::to_string(&choices).unwrap();
    let choices: SetupChoices = serde_json::from_str(&json).unwrap();

    let mut after = both();
    after
        .session
        .restore_choices(&choices, entrants(&[1, 2, 3]))
        .unwrap();
    assert_eq!(field(&after), [(1, None), (2, Some(1)), (3, Some(0))]);
    assert_eq!(after.session.setup_choices(), choices);
    // Driver 2 was deleted meanwhile: the others stay where they were.
    after
        .session
        .restore_choices(&choices, entrants(&[1, 3]))
        .unwrap();
    assert_eq!(field(&after), [(1, None), (3, Some(0))]);
}

/// The journal of a run begun now, without what 0.3.0 did not write.
fn as_of_0_3_0(journal: &mut [JournalEntry], heats_of: Vec<EntrantDto>) {
    let Some(JournalEntry::Begin {
        entrants, places, ..
    }) = journal.first_mut()
    else {
        panic!("a begin");
    };
    assert!(places.is_some());
    *places = None;
    *entrants = heats_of;
}

#[test]
fn a_run_continued_brings_its_field_with_it() {
    let mut before = both();
    before.session.set_entrants(entrants(&[1, 2, 3])).unwrap();
    before.session.place_entrant(3, Some(1)).unwrap();
    before.session.select_kind(SessionKind::Practice).unwrap();
    before.command_at(0, Command::Start).unwrap();
    before.pass(1, 1_000);
    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);

    let mut after = both();
    after.session.set_entrants(entrants(&[8])).unwrap();
    after.session.offer_recovery(journal.clone(), Some(2_000));
    after.session.recover().unwrap();
    assert_eq!(lane_drivers(&after.session.snapshot()), [Some(1), Some(3)]);
    assert_eq!(field(&after), [(1, Some(0)), (2, None), (3, Some(1))]);

    // One of 0.3.0, which had chosen others for a race in heats: the field
    // is who drives.
    as_of_0_3_0(&mut journal, entrants(&[5, 6, 7]));
    let mut after = both();
    after.session.offer_recovery(journal, Some(2_000));
    after.session.recover().unwrap();
    assert_eq!(field(&after), [(1, Some(0)), (3, Some(1))]);
}

#[test]
fn a_race_in_heats_of_0_3_0_is_continued_with_its_own_drivers() {
    let mut before = both();
    before.session.select_race("heats").unwrap();
    before.session.set_entrants(entrants(&[1, 2, 3])).unwrap();
    before.command_at(0, Command::Start).unwrap();
    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);
    as_of_0_3_0(&mut journal, entrants(&[1, 2, 3]));
    if let Some(JournalEntry::Begin { lanes, .. }) = journal.first_mut() {
        *lanes = vec![driver(7), driver(8)];
    }

    let mut after = both();
    after.session.offer_recovery(journal, Some(1_000));
    after.session.recover().unwrap();
    assert_eq!(start_order(&after), [1, 2, 3]);
    assert_eq!(field(&after), [(1, Some(0)), (2, Some(1)), (3, None)]);
    after.command_at(2_000, Command::Discard).unwrap();
    assert_eq!(start_order(&after), [1, 2, 3]);
}

/// 0.3.0 let one driver drive on two lanes; such a run goes on as it began.
#[test]
fn a_run_of_0_3_0_with_a_driver_on_two_lanes_goes_on() {
    let mut before = both();
    before.session.set_lane_entries(vec![driver(0), driver(1)]);
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 1_000);
    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);
    as_of_0_3_0(&mut journal, Vec::new());
    if let Some(JournalEntry::Begin { lanes, .. }) = journal.first_mut() {
        lanes[1] = driver(0);
    }

    let mut after = both();
    after.session.offer_recovery(journal, Some(2_000));
    after.session.recover().unwrap();
    assert_eq!(lane_drivers(&after.session.snapshot()), [Some(1), Some(1)]);
    after.command_at(3_000, Command::Discard).unwrap();
    assert_eq!(lane_drivers(&after.session.snapshot()), [Some(1), None]);
}
