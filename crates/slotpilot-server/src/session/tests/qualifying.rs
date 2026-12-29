//! Tests of who the participants of a qualifying are: neither the lane
//! they drive on nor their number in the list is the lane whose driver
//! they are, by which everything names them.

use super::lap_notes::real_track;
use super::*;

/// A qualifying of three laps one at a time on track lane 2 of four, which
/// has no driver of its own: those of lanes 1 and 3 drive there.
fn on_a_lane_of_nobody() -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.lane_off_at_finish = Some(Duration::ZERO);
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(3),
        style: QualifyingStyle::OneAtATime { lane: 2 },
    };
    let mut setup = Setup::with(vec![real_track(4)], vec![profile]);
    setup.session.set_lane_entries(vec![
        LaneEntry::default(),
        driver(1),
        LaneEntry::default(),
        driver(3),
    ]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup
}

/// The two runs: driver 1 laps in 4 s, driver 3 in 3 s and at last in
/// 2.5 s.
fn drive(setup: &mut Setup) {
    setup.command_at(0, Command::Start).unwrap();
    for at in [4_000, 8_000, 12_000] {
        setup.pass(2, at);
    }
    setup.command_at(20_000, Command::Start).unwrap();
    for at in [23_000, 26_000, 28_500] {
        setup.pass(2, at);
    }
}

fn rows(setup: &Setup) -> Vec<(usize, usize)> {
    let snapshot = setup.session.snapshot();
    let standings = snapshot.standings.iter();
    standings.map(|s| (s.lane, s.laps)).collect()
}

fn id(entry: Option<&slotpilot_store::ResultDriver>) -> Option<i64> {
    entry.map(|driver| driver.id)
}

#[test]
fn the_snapshot_names_participants_by_the_lane_whose_driver_they_are() {
    let mut setup = on_a_lane_of_nobody();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().qualifying.run, [1]);
    assert_eq!(rows(&setup), [(1, 0), (3, 0)]);
    // Only the lane driven on takes part.
    assert_eq!(
        setup.session.lanes_in_run(),
        Some(vec![false, false, true, false])
    );
    setup.pass(2, 4_000);
    assert_eq!(rows(&setup), [(1, 1), (3, 0)]);
    let lap_clocks: Vec<_> = setup.session.snapshot().standings;
    assert!(lap_clocks[0].lap_clock.is_some());
    assert!(lap_clocks[1].lap_clock.is_none());
    setup.pass(2, 8_000);
    setup.pass(2, 12_000);
    assert_eq!(setup.session.snapshot().qualifying.run, [3]);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(2, 23_000);
    assert_eq!(rows(&setup), [(3, 1), (1, 3)]);
    assert!(!setup.session.lane_done(2), "its first driver is done");
}

#[test]
fn penalties_and_corrections_go_to_the_participant_of_the_row() {
    let mut setup = on_a_lane_of_nobody();
    let mut journal = Vec::new();
    drive(&mut setup);
    setup.at(30_000);
    // Lanes without a driver, the one driven on too, are nobody's row.
    for lane in [0, 2, 4] {
        let disqualified = PenaltyDto::Disqualified;
        assert_eq!(
            setup.session.give_penalty(lane, None, disqualified, None),
            Err(SessionError::NotAllowed)
        );
        let laps = CorrectionDto::AdjustLaps { laps: 1 };
        assert_eq!(
            setup.session.correct(lane, None, laps),
            Err(SessionError::NotAllowed)
        );
    }
    setup.at(31_000);
    let giver = CommandGiver {
        name: "Anna".into(),
        token: false,
    };
    setup
        .session
        .given_by(Some(giver), CommandAction::GivePenalty, |session| {
            session.give_penalty(3, None, PenaltyDto::Laps { laps: 1 }, None)
        })
        .unwrap();
    let command = setup.session.take_commands().remove(0);
    assert_eq!(
        (command.lane, command.driver.as_deref()),
        (Some(3), Some("Driver 3"))
    );
    correct(&mut setup, 32_000, 1, CorrectionDto::AdjustLaps { laps: 2 });
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.penalties[0].lane, 3);
    assert_eq!(snapshot.corrections[0].lane, 1);
    assert_eq!(rows(&setup), [(3, 3), (1, 5)]);

    // The result says the lane driven on and who it was.
    let (saved, _) = results(&mut setup);
    let result = saved.last().unwrap();
    let given = &result.penalties[0];
    assert_eq!((given.lane, id(given.driver.as_ref())), (Some(3), Some(4)));
    let made = &result.corrections[0];
    assert_eq!((made.lane, id(made.driver.as_ref())), (Some(3), Some(2)));

    // The journal names the rows.
    journal_of(&mut setup, &mut journal);
    let named: Vec<_> = journal
        .iter()
        .filter_map(|entry| match entry {
            JournalEntry::Penalty { lane, .. } | JournalEntry::Correction { lane, .. } => {
                Some(*lane)
            }
            _ => None,
        })
        .collect();
    assert_eq!(named, [3, 1]);
}

#[test]
fn the_result_and_what_follows_from_it_have_the_drivers() {
    let mut setup = on_a_lane_of_nobody();
    setup.session.set_track_record("a", Some(3_500));
    drive(&mut setup);
    let announced = setup.session.take_announcements();
    let records: Vec<_> = announced
        .iter()
        .filter_map(|event| match event {
            AnnouncementDto::TrackRecord { lane, time_ms } => Some((*lane, *time_ms)),
            _ => None,
        })
        .collect();
    assert_eq!(records, [(3, 3_000), (3, 2_500)]);
    assert!(announced.contains(&AnnouncementDto::RaceOver { winner: Some(3) }));

    let podium = setup.session.snapshot().podium.unwrap();
    let first = podium.entries[0].driver.as_ref().unwrap();
    assert_eq!((first.id, podium.entries[0].lane), (4, Some(2)));
    let record = podium.track_record.unwrap();
    assert_eq!((record.lane, record.driver.unwrap().id), (Some(3), 4));

    let choices = setup.session.setup_choices();
    assert_eq!(choices.qualifying_result, Some(vec![4, 2]));
    assert_eq!(choices.qualifying_best, [(2, 4_000), (4, 2_500)].into());

    let laps = setup
        .session
        .take_result_changes()
        .into_iter()
        .find_map(|change| match change {
            ResultChange::Save { result, laps, .. } => Some((result, laps.unwrap())),
            _ => None,
        });
    let (result, laps) = laps.unwrap();
    let entries: Vec<_> = result
        .entries
        .iter()
        .map(|e| (e.lane, id(e.driver.as_ref()), e.laps))
        .collect();
    assert_eq!(entries, [(Some(3), Some(4), 3), (Some(3), Some(2), 3)]);
    // The lap log numbers its entries by the row.
    let mut stints: Vec<_> = laps
        .stints
        .iter()
        .map(|stint| (stint.entry, stint.lane, stint.driver, stint.laps.len()))
        .collect();
    stints.sort_unstable();
    assert_eq!(stints, [(2, Some(3), Some(2), 3), (4, Some(3), Some(4), 3)]);
    let places: Vec<_> = laps.stints[1].laps.iter().map(|lap| lap.place).collect();
    assert_eq!(places, [Some(1), Some(1), Some(1)]);
}

/// Everyone at once: the lanes driven on are the drivers' own, but not
/// their numbers in the list.
#[test]
fn at_once_everyone_drives_on_their_own_lane() {
    let mut setup = on_a_lane_of_nobody();
    let mut profile = setup.session.race_profile.clone();
    profile.qualifying.style = QualifyingStyle::Simultaneous;
    setup
        .session
        .set_profiles(vec![real_track(4)], vec![profile])
        .unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().qualifying.run, [1, 3]);
    setup.pass(3, 3_000);
    setup.pass(2, 3_500);
    setup.pass(1, 4_000);
    setup.pass(3, 6_000);
    assert_eq!(rows(&setup), [(3, 2), (1, 1)]);
    give(&mut setup, 7_000, 3, PenaltyDto::Disqualified);
    setup.pass(1, 8_000);
    setup.pass(1, 12_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    let (saved, _) = results(&mut setup);
    let entries: Vec<_> = saved[0]
        .entries
        .iter()
        .map(|e| (e.lane, id(e.driver.as_ref()), e.laps, e.disqualified))
        .collect();
    assert_eq!(
        entries,
        [(Some(2), Some(2), 3, false), (Some(4), Some(4), 2, true)]
    );
}

/// Each run has a race clock of its own: the log keeps them apart, so the
/// replay of the result shows one run after the other.
#[test]
fn the_replay_shows_the_runs_one_after_the_other() {
    let mut setup = on_a_lane_of_nobody();
    drive(&mut setup);
    let (mut saved, _) = results(&mut setup);
    let result = saved.remove(0);
    let passes: Vec<_> = result
        .events
        .iter()
        .filter(|event| event.kind == ResultEventKind::Pass)
        .map(|event| (event.at_s, event.lap))
        .collect();
    assert_eq!(
        passes,
        [(4.0, 1), (8.0, 2), (12.0, 3), (3.0, 1), (6.0, 2), (8.5, 3)]
    );

    let saved = slotpilot_store::SavedResult {
        id: slotpilot_store::ResultId(1),
        run: "run".into(),
        result,
        certificate: None,
        imported: false,
        past: None,
        name: None,
    };
    let known = crate::replay::Known::default();
    let replay = crate::replay::Replay::new(&saved, std::slice::from_ref(&saved), known).unwrap();
    let laps = |at_ms| -> Vec<_> {
        let snapshot = replay.snapshot(at_ms);
        let standings = snapshot.standings.iter();
        standings.map(|s| (s.lane, s.laps, s.best_lap_ms)).collect()
    };
    // The first entry of the result, on lane 0 of the replay, drove last.
    assert_eq!(laps(9_000), [(1, 2, Some(4_000)), (0, 0, None)]);
    let end = replay.length_ms();
    assert_eq!(laps(end), [(0, 3, Some(2_500)), (1, 3, Some(4_000))]);
    let runs: Vec<_> = (0..end)
        .step_by(1_000)
        .map(|at| replay.snapshot(at))
        .filter(|snapshot| snapshot.state == RaceStatus::Running)
        .flat_map(|snapshot| snapshot.qualifying.run)
        .collect();
    assert!(runs.contains(&0) && runs.contains(&1));
    assert!(
        runs.is_sorted_by(|before, after| before >= after),
        "{runs:?}"
    );
}

/// The journal names the rows: a qualifying continued from it has the same
/// participants with the same penalties and corrections.
#[test]
fn a_recovered_qualifying_has_the_same_participants_again() {
    let mut before = on_a_lane_of_nobody();
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    for at in [4_000, 8_000, 12_000] {
        before.pass(2, at);
    }
    before.command_at(20_000, Command::Start).unwrap();
    before.pass(2, 23_000);
    give(&mut before, 24_000, 1, PenaltyDto::Laps { laps: 1 });
    correct(
        &mut before,
        25_000,
        3,
        CorrectionDto::AdjustLaps { laps: 1 },
    );
    journal_of(&mut before, &mut journal);
    assert_eq!(rows(&before), [(3, 2), (1, 3)]);

    let mut after = on_a_lane_of_nobody();
    after.session.offer_recovery(journal, Some(25_000));
    after.session.recover().unwrap();
    assert_eq!(rows(&after), rows(&before));
    let (was, is) = (before.session.snapshot(), after.session.snapshot());
    assert_eq!(is.qualifying.run, [3]);
    assert_eq!(is.penalties, was.penalties);
    assert_eq!(is.corrections, was.corrections);
    let entries = |setup: &mut Setup| {
        setup.command_at(30_000, Command::End).unwrap();
        results(setup).0.remove(0).entries
    };
    let expected = entries(&mut before);
    assert_eq!(entries(&mut after), expected);
}

#[test]
fn a_top_speed_is_to_the_scale_of_the_car_that_drove_it() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    let mut setup = Setup::with(vec![timed_track()], vec![profile]);
    let with_car = |lane: usize, scale| LaneEntry {
        car: Some(CarRef {
            id: lane as i64 + 1,
            name: format!("Car {lane}"),
            scale: Some(scale),
            photo: None,
        }),
        ..driver(lane)
    };
    setup
        .session
        .set_lane_entries(vec![with_car(0, 24), with_car(1, 32)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.trap(0, 125, 2_000);
    setup.pass(0, 4_000);
    setup.pass(0, 8_000);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.trap(0, 100, 12_000);
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::TopSpeed {
                lane: 1,
                speed_mm_s: 5_000,
                scale: Some(32),
            })
    );
}
