//! Tests of the journal and of recovering an interrupted run.

use super::*;

/// The results a replay of the journal rebuilt, to be saved where they
/// are missing, by run.
fn rebuilt(setup: &mut Setup) -> Vec<(String, RaceResult)> {
    setup
        .session
        .take_result_changes()
        .into_iter()
        .filter_map(|change| match change {
            ResultChange::SaveIfMissing { run, result, .. } => Some((run, *result)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_journal_follows_the_run_and_is_cleared_when_it_is_left() {
    let mut setup = Setup::new(RaceMode::Laps(5));
    let mut journal = Vec::new();
    setup.session.select_kind(SessionKind::Race).unwrap();
    journal_of(&mut setup, &mut journal);
    assert!(journal.is_empty());
    setup.command_at(100, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.leave(0, 4_200);
    journal_of(&mut setup, &mut journal);
    assert!(matches!(
        journal[0],
        JournalEntry::Begin {
            kind: SessionKind::Race,
            ..
        }
    ));
    assert!(matches!(journal[1], JournalEntry::Run { .. }));
    assert!(matches!(
        journal[2],
        JournalEntry::Command {
            command: Command::Start,
            at_ms: 100,
            ..
        }
    ));
    // Events of the main device name it too.
    let main = Some(setup.session.track().main_device().id);
    assert_eq!(
        journal[3],
        JournalEntry::Pass {
            lane: 0,
            at_ms: 4_000,
            device: main
        }
    );
    assert_eq!(
        journal[4],
        JournalEntry::Leave {
            lane: 0,
            at_ms: 4_200,
            device: main
        }
    );
    assert_eq!(setup.session.journal_clock(), Some(4_200));
    // A refused command is not recorded.
    assert!(setup.command_at(5_000, Command::EndRun).is_err());
    journal_of(&mut setup, &mut journal);
    assert_eq!(journal.len(), 5);
    setup.command_at(6_000, Command::Discard).unwrap();
    journal_of(&mut setup, &mut journal);
    assert!(journal.is_empty());
    assert_eq!(setup.session.journal_clock(), None);
}

#[test]
fn an_interrupted_race_continues_paused_where_it_stopped() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.session.set_lane_entries(vec![driver(0)]);
    before.command_at(1_000, Command::Start).unwrap();
    before.pass(0, 5_000);
    before.pass(1, 5_500);
    before.pass(0, 9_000);
    before.take_result_changes_and_announcements();
    journal_of(&mut before, &mut journal);
    let laps = before.laps();

    // The service starts again; the controller clock starts from 0.
    let mut after = Setup::new(RaceMode::Laps(10));
    after.at(300);
    after.session.offer_recovery(journal.clone(), Some(10_000));
    let offer = after.session.status_now().recovery.unwrap();
    assert_eq!(offer.kind, SessionKind::Race);
    assert_eq!(offer.elapsed_ms, 9_000);
    assert_eq!(after.session.snapshot().state, RaceStatus::Setup);

    after.session.recover().unwrap();
    let snapshot = after.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Paused);
    assert_eq!(after.session.status_now().recovery, None);
    assert_eq!(snapshot.elapsed_ms, 9_000);
    assert_eq!(after.laps(), laps);
    assert_eq!(snapshot.track.lanes[0].driver, driver(0).driver);
    // Nothing of the replay is announced or saved again; the pause is
    // announced and recorded.
    assert_eq!(
        after.session.take_announcements(),
        [AnnouncementDto::RacePaused]
    );
    assert!(after.session.take_result_changes().is_empty());
    let mut more = Vec::new();
    journal_of(&mut after, &mut more);
    assert!(matches!(
        more[..],
        [JournalEntry::Command {
            command: Command::Pause,
            at_ms: 10_000,
            ..
        }]
    ));

    // On the new clock, 300 ms is 10 s of race clock.
    after.command_at(1_300, Command::Resume).unwrap();
    after.pass(0, 4_300);
    let snapshot = after.session.snapshot();
    let lane = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
    assert_eq!(lane.laps, 3);
    assert_eq!(lane.last_lap_ms, Some(5_000));
}

#[test]
fn an_interrupted_race_in_heats_keeps_its_run_and_saved_heats() {
    let mut before = meeting(2, 1, rotation(), &[1, 2, 3]);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    before.pass(1, 5_000);
    before.command_at(10_000, Command::Start).unwrap();
    before.pass(0, 14_000);
    let (saved, _) = results(&mut before);
    assert_eq!(saved.len(), 1);
    journal_of(&mut before, &mut journal);
    let run = match &journal[1] {
        JournalEntry::Run { id, .. } => id.clone(),
        other => panic!("{other:?}"),
    };

    // Different drivers chosen meanwhile do not matter.
    let mut after = meeting(2, 1, rotation(), &[7, 8]);
    after.session.offer_recovery(journal, Some(14_500));
    after.session.recover().unwrap();
    assert_eq!(start_order(&after), [1, 2, 3]);
    assert!(results(&mut after).0.is_empty());
    after.command_at(100, Command::Resume).unwrap();
    after.pass(1, 1_000);
    let mut saved = Vec::new();
    for change in after.session.take_result_changes() {
        if let ResultChange::Save {
            run: id, result, ..
        } = change
        {
            assert_eq!(id, run);
            saved.push(result.heat.unwrap().number);
        }
    }
    assert_eq!(saved, [2]);
}

#[test]
fn a_race_over_in_the_journal_hands_its_result_over_in_case_it_was_lost() {
    let mut before = Setup::new(RaceMode::Laps(2));
    let mut journal = Vec::new();
    before.session.set_lane_entries(vec![driver(0), driver(1)]);
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    before.pass(0, 7_900);
    before.command_at(9_000, Command::End).unwrap();
    // The service stopped after writing the journal, before the result.
    let (saved, _) = results(&mut before);
    assert_eq!(saved.len(), 1);
    let run = before.session.run_id().unwrap();
    journal_of(&mut before, &mut journal);

    let mut after = Setup::new(RaceMode::Laps(2));
    after.session.offer_recovery(journal, Some(9_000));
    assert_eq!(after.session.status_now().recovery, None);
    assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);
    let rebuilt = rebuilt(&mut after);
    assert_eq!(rebuilt.len(), 1);
    assert_eq!(rebuilt[0].0, run);
    assert_eq!(rebuilt[0].1.kind, ResultKind::Race);
    assert_eq!(rebuilt[0].1.entries, saved[0].entries);
}

#[test]
fn a_race_in_heats_continued_hands_over_the_heats_driven_once_each() {
    let mut before = meeting(2, 1, rotation(), &[1, 2, 3]);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    before.pass(1, 5_000);
    before.command_at(10_000, Command::Start).unwrap();
    // A penalty for the first heat saves it again.
    before.at(12_000);
    let penalty = PenaltyDto::Time { time_ms: 1_000 };
    before
        .session
        .give_penalty(0, Some(0), penalty, None)
        .unwrap();
    before.pass(0, 14_000);
    let (saved, _) = results(&mut before);
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0].heat, saved[1].heat);
    journal_of(&mut before, &mut journal);

    let mut after = meeting(2, 1, rotation(), &[1, 2, 3]);
    after.session.offer_recovery(journal, Some(14_500));
    assert!(rebuilt(&mut after).is_empty());
    after.session.recover().unwrap();
    let rebuilt = rebuilt(&mut after);
    assert_eq!(rebuilt.len(), 1);
    // Made anew, it ends when it is made.
    let ended_at = saved[1].ended_at.clone();
    assert_eq!(
        RaceResult {
            ended_at,
            ..rebuilt[0].1.clone()
        },
        saved[1]
    );
}

#[test]
fn a_result_not_saved_is_handed_over_again() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.command_at(5_000, Command::End).unwrap();
    let run = setup.session.run_id().unwrap();
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(results(&mut setup), (vec![], vec![]));
    setup.session.result_not_saved("another run", None);
    assert_eq!(results(&mut setup), (vec![], vec![]));
    setup.session.result_not_saved(&run, None);
    assert_eq!(results(&mut setup).0, saved);
}

#[test]
fn a_race_whose_heats_were_planned_otherwise_is_not_offered() {
    // A journal as written before it recorded the plan's version.
    let old_journal = |mut before: Setup| -> Vec<JournalEntry> {
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        let mut journal = Vec::new();
        journal_of(&mut before, &mut journal);
        journal
            .iter()
            .map(|entry| {
                let mut json = serde_json::to_value(entry).unwrap();
                json.as_object_mut().unwrap().remove("heat_plan");
                serde_json::from_value(json).unwrap()
            })
            .collect()
    };
    let mut after = Setup::new(RaceMode::Laps(10));
    let journal = old_journal(meeting(2, 2, rotation(), &[1, 2, 3]));
    after.session.offer_recovery(journal, Some(5_000));
    assert_eq!(after.session.status_now().recovery, None);
    assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);

    // Other races do not depend on the plan.
    let journal = old_journal(Setup::new(RaceMode::Laps(10)));
    after.session.offer_recovery(journal, Some(5_000));
    assert!(after.session.status_now().recovery.is_some());
}

#[test]
fn a_run_of_a_version_before_0_1_0_is_not_offered() {
    let mut before = Setup::new(RaceMode::Laps(10));
    before.session.set_lane_entries(vec![driver(0)]);
    before.command_at(1_000, Command::Start).unwrap();
    before.pass(0, 5_000);
    let mut journal = Vec::new();
    journal_of(&mut before, &mut journal);
    // Its first entry without a rules version, or with one before 0.1.0's.
    let without: Vec<JournalEntry> = journal
        .iter()
        .map(|entry| {
            let mut json = serde_json::to_value(entry).unwrap();
            json.as_object_mut().unwrap().remove("rules_version");
            serde_json::from_value(json).unwrap()
        })
        .collect();
    for old in [raced_by(&journal, 3), without] {
        let mut after = Setup::new(RaceMode::Laps(10));
        after.session.offer_recovery(old, Some(6_000));
        assert_eq!(after.session.status_now().recovery, None);
        assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);
        assert!(after.session.recover().is_err());
    }
    // That of 0.1.0 is.
    let mut after = Setup::new(RaceMode::Laps(10));
    after
        .session
        .offer_recovery(raced_by(&journal, 4), Some(6_000));
    assert!(after.session.status_now().recovery.is_some());
    after.session.recover().unwrap();
    assert_eq!(after.laps(), before.laps());
}

/// Runs a first heat of 3 laps and 4 laps of the second one, and gives
/// the journal, and the laps and tanks shown then.
fn second_heat_under_way(setup: &mut Setup) -> (Vec<JournalEntry>, Snapshot) {
    setup.command_at(0, Command::Start).unwrap();
    both_lap(setup, 0, 3);
    setup.command_at(15_000, Command::EndRun).unwrap();
    setup.command_at(20_000, Command::Start).unwrap();
    both_lap(setup, 20_000, 4);
    let mut journal = Vec::new();
    journal_of(setup, &mut journal);
    (journal, setup.session.snapshot())
}

#[test]
fn an_interrupted_race_in_heats_keeps_the_fuel_carried() {
    let mut before = thirsty_heats();
    let (journal, shown) = second_heat_under_way(&mut before);
    // Two laps with the 40 % left; the others did not count.
    assert!(shown.standings.iter().any(|s| s.laps == 2));
    let mut after = thirsty_heats();
    after.session.offer_recovery(journal, Some(37_000));
    after.session.recover().unwrap();
    let recovered = after.session.snapshot();
    assert_eq!(laps_by_lane(&recovered), laps_by_lane(&shown));
    assert_eq!(percents(&recovered), percents(&shown));
}

#[test]
fn race_control_may_discard_an_interrupted_run() {
    let mut before = meeting(2, 1, rotation(), &[1, 2, 3]);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    before.pass(1, 5_000);
    journal_of(&mut before, &mut journal);

    let mut after = Setup::new(RaceMode::Laps(5));
    after.session.offer_recovery(journal.clone(), None);
    after.session.discard_recovery().unwrap();
    assert_eq!(after.session.status_now().recovery, None);
    let (_, forgotten) = results(&mut after);
    assert_eq!(forgotten.len(), 1);
    assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);
    assert_eq!(after.session.recover(), Err(SessionError::NotAllowed));

    // Starting something new also throws it away.
    let mut other = Setup::new(RaceMode::Laps(5));
    other.session.offer_recovery(journal, None);
    other.command_at(0, Command::Start).unwrap();
    assert_eq!(other.session.status_now().recovery, None);
    assert_eq!(results(&mut other).1.len(), 1);
}

#[test]
fn a_run_that_was_over_is_not_offered() {
    let mut before = Setup::new(RaceMode::Laps(1));
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    before.pass(1, 4_500);
    journal_of(&mut before, &mut journal);
    assert!(!journal.is_empty());

    let mut after = Setup::new(RaceMode::Laps(1));
    after.session.offer_recovery(journal, None);
    assert_eq!(after.session.status_now().recovery, None);
    assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);
}

#[test]
fn an_interrupted_race_keeps_its_tanks() {
    let tank = |setup: &Setup| {
        let snapshot = setup.session.snapshot();
        let lane = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        lane.fuel.unwrap()
    };
    let mut before = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    // The car stops on the sensor and refuels from 5 s on.
    before.pass(0, 4_000);
    before.at(7_000);
    assert_eq!(tank(&before).percent, 75);
    journal_of(&mut before, &mut journal);

    let mut after = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
    after.session.offer_recovery(journal, Some(7_000));
    after.session.recover().unwrap();
    assert_eq!(tank(&after).percent, 75);
    after.command_at(500, Command::Resume).unwrap();
    after.at(2_500);
    assert_eq!(tank(&after).percent, 85);
}

#[test]
fn the_years_of_namesakes_survive_a_crash_and_go_into_the_result() {
    let jonas = |id, year| {
        let mut entry = driver(0);
        entry.driver = Some(DriverRef {
            known_year: year,
            ..DriverRef::named(id, "Jonas Keller", "JKE")
        });
        entry
    };
    let years = |setup: &Setup| -> Vec<Option<i32>> {
        let lanes = setup.session.snapshot().track.lanes;
        lanes
            .iter()
            .map(|lane| lane.driver.as_ref().unwrap().birth_year)
            .collect()
    };
    let mut before = Setup::new(RaceMode::Laps(1));
    let mut journal = Vec::new();
    before
        .session
        .set_lane_entries(vec![jonas(1, Some(1987)), jonas(2, None)]);
    assert_eq!(years(&before), [Some(1987), None]);
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    journal_of(&mut before, &mut journal);
    let text = serde_json::to_string(&journal).unwrap();
    assert!(!text.contains("known_year"));

    let mut after = Setup::new(RaceMode::Laps(1));
    after.session.offer_recovery(journal, Some(5_000));
    after.session.recover().unwrap();
    assert_eq!(years(&after), [Some(1987), None]);
}

#[test]
fn a_run_begun_before_profiles_had_uuids_gets_those_of_their_files() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.command_at(1_000, Command::Start).unwrap();
    before.pass(0, 4_000);
    journal_of(&mut before, &mut journal);

    let (mut track, mut race) = (track_profile("a", 2), race_profile("r", RaceMode::Laps(10)));
    track.uuid = Some(slotpilot_store::new_uuid());
    race.uuid = Some(slotpilot_store::new_uuid());
    let mut after = Setup::with(vec![track.clone()], vec![race.clone()]);
    after.session.offer_recovery(journal, Some(10_000));
    after.session.recover().unwrap();
    assert_eq!(after.session.track().uuid, track.uuid);
    assert_eq!(after.session.race_profile().uuid, race.uuid);
}
