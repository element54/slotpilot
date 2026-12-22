//! Tests of the lengths race control sets in setup in place of the race
//! profile's.

use slotpilot_store::{Lengths, RunLength};

use super::*;
use crate::protocol::SetupLengthDto;

fn laps(laps: usize) -> RunLength {
    RunLength::Laps { laps }
}

fn seconds(duration_s: f64) -> RunLength {
    RunLength::Time { duration_s }
}

/// A session with race profiles "x" (10 laps, practice of at most 5
/// minutes, qualifying of 2 minutes) and "y" (20 laps, open practice).
fn two_profiles() -> Setup {
    let mut x = race_profile("x", RaceMode::Laps(10));
    x.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(300));
    Setup::with(
        vec![track_profile("a", 2)],
        vec![x, race_profile("y", RaceMode::Laps(20))],
    )
}

fn shown_length(setup: &Setup) -> Option<SetupLengthDto> {
    setup.session.status_now().setup_length
}

#[test]
fn a_changed_length_is_the_runs_and_leaves_the_profile_as_it_is() {
    let mut setup = two_profiles();
    assert_eq!(
        shown_length(&setup),
        Some(SetupLengthDto {
            kind: SessionKind::Race,
            profile: laps(10),
            changed: None,
        })
    );
    setup
        .session
        .set_length(SessionKind::Race, Some(laps(15)))
        .unwrap();
    assert_eq!(
        shown_length(&setup),
        Some(SetupLengthDto {
            kind: SessionKind::Race,
            profile: laps(10),
            changed: Some(laps(15)),
        })
    );
    // The views show it already in setup; the name stays the profile's.
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.mode, Mode::Laps { laps: 15 });
    assert_eq!(snapshot.race_profile.name, "Race x");
    assert_eq!(setup.session.races[0].rules.mode, RaceMode::Laps(10));

    // Practice and qualifying keep lengths of their own.
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup
        .session
        .set_length(SessionKind::Practice, Some(seconds(120.0)))
        .unwrap();
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup
        .session
        .set_length(SessionKind::Qualifying, Some(seconds(60.0)))
        .unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.practice.time_limit_ms, Some(120_000));
    assert_eq!(
        snapshot.qualifying.length,
        Mode::Time {
            duration_ms: 60_000
        }
    );
    assert_eq!(snapshot.mode, Mode::Laps { laps: 15 });

    // Set back, it is the profile's again.
    setup
        .session
        .set_length(SessionKind::Qualifying, None)
        .unwrap();
    assert_eq!(shown_length(&setup).unwrap().changed, None);
    assert_eq!(
        setup.session.snapshot().qualifying.length,
        Mode::Time {
            duration_ms: 120_000
        }
    );
    // The profile's own length is no change either.
    setup.session.select_kind(SessionKind::Race).unwrap();
    setup
        .session
        .set_length(SessionKind::Race, Some(laps(10)))
        .unwrap();
    assert_eq!(shown_length(&setup).unwrap().changed, None);
}

#[test]
fn a_length_holds_until_another_race_profile_is_chosen() {
    let mut setup = two_profiles();
    setup
        .session
        .set_length(SessionKind::Race, Some(laps(15)))
        .unwrap();
    setup.session.select_race("x").unwrap();
    assert_eq!(setup.session.snapshot().mode, Mode::Laps { laps: 15 });
    // The files read again keep it, as long as it fits.
    let races = setup.session.races.clone();
    let tracks = setup.session.tracks.clone();
    setup
        .session
        .set_profiles(tracks.clone(), races.clone())
        .unwrap();
    assert_eq!(setup.session.snapshot().mode, Mode::Laps { laps: 15 });
    let mut changed = races.clone();
    changed[0].rules.mode = RaceMode::Time(Duration::from_secs(600));
    setup.session.set_profiles(tracks, changed).unwrap();
    assert_eq!(
        setup.session.snapshot().mode,
        Mode::Time {
            duration_ms: 600_000
        }
    );
    assert_eq!(shown_length(&setup).unwrap().changed, None);

    setup
        .session
        .set_length(SessionKind::Race, Some(seconds(300.0)))
        .unwrap();
    setup.session.select_race("y").unwrap();
    assert_eq!(setup.session.snapshot().mode, Mode::Laps { laps: 20 });
    assert_eq!(shown_length(&setup).unwrap().changed, None);
    // Back to the first, it is the profile's.
    setup.session.select_race("x").unwrap();
    assert_eq!(shown_length(&setup).unwrap().changed, None);
}

#[test]
fn a_length_must_fit_the_profile() {
    let mut setup = two_profiles();
    for wrong in [seconds(60.0), laps(0)] {
        assert_eq!(
            setup.session.set_length(SessionKind::Race, Some(wrong)),
            Err(SessionError::Invalid)
        );
    }
    assert_eq!(
        setup.session.set_length(SessionKind::Mini, Some(laps(5))),
        Err(SessionError::Invalid)
    );
    setup.session.select_kind(SessionKind::Mini).unwrap();
    assert_eq!(shown_length(&setup), None);
    // Practice that ends freely gets no time limit.
    setup.session.select_race("y").unwrap();
    setup.session.select_kind(SessionKind::Practice).unwrap();
    assert_eq!(shown_length(&setup), None);
    assert_eq!(
        setup
            .session
            .set_length(SessionKind::Practice, Some(seconds(60.0))),
        Err(SessionError::Invalid)
    );
    assert_eq!(setup.session.snapshot().practice.time_limit_ms, None);
}

#[test]
fn a_knockout_race_of_one_run_keeps_its_length() {
    let mut profile = race_profile("r", RaceMode::Laps(100));
    profile.rules.knockout = Some(slotpilot_core::KnockoutRules::new(KnockoutInterval::Laps(
        5,
    )));
    let mut setup = with_profile(profile);
    assert_eq!(shown_length(&setup), None);
    assert_eq!(
        setup.session.set_length(SessionKind::Race, Some(laps(20))),
        Err(SessionError::Invalid)
    );
}

#[test]
fn a_race_runs_and_is_saved_with_the_changed_length() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup
        .session
        .set_length(SessionKind::Race, Some(laps(2)))
        .unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.set_length(SessionKind::Race, Some(laps(3))),
        Err(SessionError::NotAllowed)
    );
    setup.pass(0, 4_000);
    setup.pass(1, 4_500);
    setup.pass(0, 8_000);
    setup.pass(1, 8_500);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    let (saved, _) = results(&mut setup);
    let race = saved.last().unwrap();
    assert_eq!(race.length, Some(ResultLength::Laps { laps: 2 }));
    assert_eq!(race.race_profile.name, "Race r");
    // Back in setup it still holds.
    setup.command_at(11_000, Command::BackToSetup).unwrap();
    assert_eq!(setup.session.snapshot().mode, Mode::Laps { laps: 2 });
}

#[test]
fn practice_and_qualifying_run_with_the_changed_length() {
    let mut setup = qualifying(
        QualifyingLength::Time(Duration::from_secs(120)),
        QualifyingStyle::Simultaneous,
    );
    setup
        .session
        .set_length(SessionKind::Qualifying, Some(seconds(10.0)))
        .unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.snapshot().qualifying.length,
        Mode::Time {
            duration_ms: 10_000
        }
    );
    setup.pass(0, 4_000);
    setup.command_at(5_000, Command::End).unwrap();
    let (saved, _) = results(&mut setup);
    assert_eq!(
        saved.last().unwrap().length,
        Some(ResultLength::Time { duration_s: 10.0 })
    );

    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(300));
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0)]);
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup
        .session
        .set_length(SessionKind::Practice, Some(seconds(5.0)))
        .unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().practice.time_limit_ms, Some(5_000));
    setup.pass(0, 2_000);
    setup.command_at(3_000, Command::End).unwrap();
    let (saved, _) = results(&mut setup);
    assert_eq!(
        saved.last().unwrap().length,
        Some(ResultLength::Time { duration_s: 5.0 })
    );
}

#[test]
fn a_race_in_heats_keeps_its_length_between_heats() {
    let mut setup = meeting(2, 3, rotation(), &[1, 2, 3]);
    setup
        .session
        .set_length(SessionKind::Race, Some(laps(1)))
        .unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 5_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    assert_eq!(
        setup.session.set_length(SessionKind::Race, Some(laps(5))),
        Err(SessionError::NotAllowed)
    );
    let (saved, _) = results(&mut setup);
    assert_eq!(
        saved.last().unwrap().length,
        Some(ResultLength::Laps { laps: 1 })
    );
}

#[test]
fn lengths_are_kept_with_the_setup_choices() {
    let mut before = two_profiles();
    before
        .session
        .set_length(SessionKind::Race, Some(laps(15)))
        .unwrap();
    let choices = before.session.setup_choices();
    assert_eq!(
        choices.lengths,
        Lengths {
            race: Some(laps(15)),
            ..Lengths::default()
        }
    );
    let json = serde_json::to_string(&choices).unwrap();
    let mut after = two_profiles();
    after
        .session
        .restore_choices(&serde_json::from_str(&json).unwrap(), Vec::new())
        .unwrap();
    assert_eq!(after.session.snapshot().mode, Mode::Laps { laps: 15 });
    assert_eq!(after.session.setup_choices(), choices);

    // Choices kept before lengths could be set have none, and none are
    // written without one.
    let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
    old.as_object_mut().unwrap().remove("lengths");
    let old: SetupChoices = serde_json::from_value(old).unwrap();
    assert!(old.lengths.is_empty());
    assert!(!serde_json::to_string(&old).unwrap().contains("lengths"));
    // Lengths of a race profile that is gone are dropped.
    let mut gone = choices;
    gone.race = "gone".into();
    let mut after = two_profiles();
    after.session.restore_choices(&gone, Vec::new()).unwrap();
    assert_eq!(after.session.snapshot().mode, Mode::Laps { laps: 10 });
}

#[test]
fn an_interrupted_race_continues_with_the_length_it_began_with() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.session.set_lane_entries(vec![driver(0), driver(1)]);
    before
        .session
        .set_length(SessionKind::Race, Some(laps(3)))
        .unwrap();
    before.command_at(1_000, Command::Start).unwrap();
    before.pass(0, 5_000);
    before.pass(1, 5_500);
    before.take_result_changes_and_announcements();
    journal_of(&mut before, &mut journal);

    // The service starts again with another length set in setup.
    let mut after = Setup::new(RaceMode::Laps(10));
    after
        .session
        .set_length(SessionKind::Race, Some(laps(7)))
        .unwrap();
    after.session.offer_recovery(journal, Some(6_000));
    after.session.recover().unwrap();
    assert_eq!(after.session.snapshot().mode, Mode::Laps { laps: 3 });
    after.command_at(100, Command::Resume).unwrap();
    after.pass(0, 4_000);
    after.pass(1, 4_500);
    after.pass(0, 8_000);
    after.pass(1, 8_500);
    assert_eq!(after.session.snapshot().state, RaceStatus::Over);
    let (saved, _) = results(&mut after);
    assert_eq!(
        saved.last().unwrap().length,
        Some(ResultLength::Laps { laps: 3 })
    );
    // Back in setup, the length set there holds again.
    after.command_at(9_000, Command::BackToSetup).unwrap();
    assert_eq!(after.session.snapshot().mode, Mode::Laps { laps: 7 });
}

#[test]
fn a_length_set_for_another_profile_while_a_run_is_offered_is_not_the_runs_profiles() {
    let mut before = two_profiles();
    let mut journal = Vec::new();
    before.session.set_lane_entries(vec![driver(0), driver(1)]);
    before.command_at(1_000, Command::Start).unwrap();
    before.pass(0, 5_000);
    before.take_result_changes_and_announcements();
    journal_of(&mut before, &mut journal);

    // While the run of "x" is offered, race control chooses "y" and sets
    // its length, then continues the run after all.
    let mut after = two_profiles();
    after.session.offer_recovery(journal, Some(6_000));
    after.session.select_race("y").unwrap();
    after
        .session
        .set_length(SessionKind::Race, Some(laps(15)))
        .unwrap();
    after.session.recover().unwrap();
    assert_eq!(after.session.snapshot().mode, Mode::Laps { laps: 10 });
    after.command_at(100, Command::End).unwrap();
    after.command_at(200, Command::BackToSetup).unwrap();
    // Back in setup, "x" is chosen with its own length.
    assert_eq!(after.session.chosen_profiles().1, "x");
    assert_eq!(after.session.snapshot().mode, Mode::Laps { laps: 10 });
    assert_eq!(shown_length(&after).unwrap().changed, None);
    assert!(after.session.setup_choices().lengths.is_empty());
}

#[test]
fn a_length_of_another_kind_keeps_a_restart_a_restart() {
    let mut setup = two_profiles();
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(1_000, Command::Restart).unwrap();
    // Practice's time limit is not the race's: the race starts again.
    setup
        .session
        .set_length(SessionKind::Practice, Some(seconds(120.0)))
        .unwrap();
    setup.session.take_announcements();
    setup.command_at(2_000, Command::Start).unwrap();
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::RaceRestarted)
    );
    // The race's own length makes the next start a new race.
    setup.command_at(3_000, Command::Restart).unwrap();
    setup
        .session
        .set_length(SessionKind::Race, Some(laps(15)))
        .unwrap();
    setup.session.take_announcements();
    setup.command_at(4_000, Command::Start).unwrap();
    assert!(
        !setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::RaceRestarted)
    );
}
