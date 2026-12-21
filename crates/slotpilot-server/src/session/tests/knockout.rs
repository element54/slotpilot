//! Tests of knock-out races.

use super::*;

/// A knock-out race on a track of `lanes` lanes with a driver on each
/// lane of `driven`, one out `every` section.
fn knockout(lanes: usize, driven: &[usize], every: KnockoutInterval) -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(100));
    profile.rules.knockout = Some(slotpilot_core::KnockoutRules {
        warn_time: Duration::from_secs(3),
        ..slotpilot_core::KnockoutRules::new(every)
    });
    let mut setup = Setup::with(vec![track_profile("a", lanes)], vec![profile]);
    let entries = (0..lanes)
        .map(|lane| {
            if driven.contains(&lane) {
                driver(lane)
            } else {
                LaneEntry::default()
            }
        })
        .collect();
    setup.session.set_lane_entries(entries);
    setup
}

fn knockout_events(setup: &mut Setup) -> Vec<AnnouncementDto> {
    setup
        .session
        .take_announcements()
        .into_iter()
        .filter(|event| {
            matches!(
                event,
                AnnouncementDto::KnockoutWarning { .. }
                    | AnnouncementDto::KnockedOut { .. }
                    | AnnouncementDto::RaceOver { .. }
                    | AnnouncementDto::FinalLap { .. }
                    | AnnouncementDto::TimeUp
            )
        })
        .collect()
}

fn out_and_danger(setup: &Setup) -> Vec<(usize, Option<usize>, bool)> {
    setup
        .session
        .snapshot()
        .standings
        .iter()
        .map(|s| (s.lane, s.knocked_out.map(|out| out.lap), s.in_danger))
        .collect()
}

#[test]
fn a_knockout_race_puts_the_last_out_until_one_is_left() {
    let mut setup = knockout(3, &[0, 1, 2], KnockoutInterval::Laps(2));
    let coming = KnockoutDto {
        every: Mode::Laps { laps: 2 },
        section: 1,
        remaining: 3,
        laps_left: Some(2),
        in_ms: None,
    };
    // Shown before the start as it will begin.
    assert_eq!(setup.session.snapshot().knockout, Some(coming));
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().knockout, Some(coming));
    setup.take_result_changes_and_announcements();
    // The leader begins the last lap of the section: the last is warned.
    setup.pass(0, 3_000);
    assert_eq!(
        knockout_events(&mut setup),
        [AnnouncementDto::KnockoutWarning { lane: 2 }]
    );
    setup.pass(1, 3_200);
    assert_eq!(
        out_and_danger(&setup),
        [(0, None, false), (1, None, false), (2, None, true)]
    );
    setup.pass(0, 6_000);
    assert_eq!(
        knockout_events(&mut setup),
        [AnnouncementDto::KnockedOut { lane: 2 }]
    );
    // Its lane is without power at once; its passes no longer count.
    assert_eq!(cut(&setup), [2]);
    assert!(power(&setup));
    setup.pass(2, 6_500);
    assert_eq!(setup.laps(), [(0, 2), (1, 1), (2, 0)]);
    let pass = setup.session.run_result().unwrap().1.events;
    assert!(
        pass.iter()
            .any(|e| e.lane == Some(3) && e.pass == Some(PassStatus::KnockedOut)),
        "{pass:?}"
    );
    assert_eq!(setup.session.snapshot().knockout.unwrap().remaining, 2);

    setup.pass(1, 6_200 + 1_000);
    setup.pass(0, 9_000);
    assert_eq!(
        knockout_events(&mut setup),
        [AnnouncementDto::KnockoutWarning { lane: 1 }]
    );
    setup.pass(0, 12_000);
    let events = knockout_events(&mut setup);
    assert_eq!(events[0], AnnouncementDto::KnockedOut { lane: 1 });
    assert!(
        matches!(events[1..], [AnnouncementDto::RaceOver { .. }]),
        "{events:?}"
    );
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    assert_eq!(snapshot.knockout.unwrap().remaining, 1);
    assert!(cut(&setup).is_empty());

    let (saved, _) = results(&mut setup);
    let result = &saved[0];
    assert_eq!(result.ranking, slotpilot_store::ResultRanking::Knockout);
    assert_eq!(result.length, None, "it lasts until one is left");
    let order: Vec<_> = result
        .entries
        .iter()
        .map(|e| {
            (
                e.lane,
                e.knocked_out.map(|out| (out.lap, out.at_s, out.section)),
            )
        })
        .collect();
    assert_eq!(
        order,
        [
            (Some(1), None),
            (Some(2), Some((2, 12.0, 2))),
            (Some(3), Some((0, 6.0, 1))),
        ]
    );
    let kinds: Vec<_> = result
        .events
        .iter()
        .filter(|e| {
            matches!(
                e.kind,
                ResultEventKind::KnockoutWarning | ResultEventKind::KnockedOut
            )
        })
        .map(|e| (e.kind, e.lane))
        .collect();
    assert_eq!(
        kinds,
        [
            (ResultEventKind::KnockoutWarning, Some(3)),
            (ResultEventKind::KnockedOut, Some(3)),
            (ResultEventKind::KnockoutWarning, Some(2)),
            (ResultEventKind::KnockedOut, Some(2)),
        ]
    );
    assert_eq!(
        setup.session.snapshot().podium.unwrap().entries[0].lane,
        Some(0)
    );
}

#[test]
fn a_lane_nobody_drives_takes_no_part_in_a_knockout_race() {
    let mut setup = knockout(3, &[0, 1], KnockoutInterval::Laps(2));
    assert_eq!(setup.session.snapshot().knockout.unwrap().remaining, 2);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().knockout.unwrap().remaining, 2);
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    setup.pass(0, 6_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    let (saved, _) = results(&mut setup);
    let lanes: Vec<_> = saved[0].entries.iter().map(|e| e.lane).collect();
    assert_eq!(lanes, [Some(1), Some(2)]);
}

#[test]
fn a_knockout_by_time_waits_out_a_pause() {
    let mut setup = knockout(2, &[0, 1], KnockoutInterval::Time(Duration::from_secs(10)));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.take_result_changes_and_announcements();
    tick_at(&mut setup, 7_000);
    assert_eq!(
        knockout_events(&mut setup),
        [AnnouncementDto::KnockoutWarning { lane: 1 }]
    );
    setup.command_at(8_000, Command::Pause).unwrap();
    tick_at(&mut setup, 30_000);
    assert_eq!(
        setup.session.snapshot().knockout.unwrap().in_ms,
        Some(2_000)
    );
    setup.command_at(30_000, Command::Resume).unwrap();
    tick_at(&mut setup, 31_900);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    tick_at(&mut setup, 32_100);
    let events = knockout_events(&mut setup);
    assert_eq!(events[0], AnnouncementDto::KnockedOut { lane: 1 });
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
}

#[test]
fn a_recovered_knockout_race_keeps_its_knockouts() {
    let mut before = knockout(3, &[0, 1, 2], KnockoutInterval::Laps(2));
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 3_000);
    before.pass(1, 3_200);
    before.pass(0, 6_000);
    before.pass(2, 6_500);
    let shown = out_and_danger(&before);
    journal_of(&mut before, &mut journal);

    let mut after = knockout(3, &[0, 1, 2], KnockoutInterval::Laps(2));
    after.session.offer_recovery(journal, Some(7_000));
    after.session.recover().unwrap();
    assert_eq!(out_and_danger(&after), shown);
    after.command_at(500, Command::Resume).unwrap();
    assert_eq!(cut(&after), [2]);
    assert_eq!(after.laps(), [(0, 2), (1, 1), (2, 0)]);
}

/// A race in heats of drivers 1 to 4 on two lanes with a knock-out
/// final `every` section, its heats driven: drivers 4 and 1 reach the
/// final, on lanes 0 and 1.
fn knockout_final(every: KnockoutInterval) -> Setup {
    let mut setup = knockout_heats(every);
    // The heats end after their lap, as without knock-outs.
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 4_000);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(1, 12_500);
    setup.pass(0, 13_500);
    let snapshot = setup.session.snapshot();
    assert_eq!(plan(&snapshot)[2], [(0, 4), (1, 1)]);
    results(&mut setup);
    setup
}

/// The race in heats of [`knockout_final`] before its start.
fn knockout_heats(every: KnockoutInterval) -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(1));
    profile.rules.knockout = Some(slotpilot_core::KnockoutRules::new(every));
    profile.meeting = Some(MeetingFormat::HeatsAndFinal {
        seeding: GroupSeeding::Consecutive,
        heat_rotation: None,
        finalists: None,
        final_rotation: None,
    });
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    setup
        .session
        .set_entrants([1, 2, 3, 4].into_iter().map(entrant).collect())
        .unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    setup
}

#[test]
fn a_knockout_final_ends_the_race_in_heats_at_its_last_knockout() {
    let mut setup = knockout_final(KnockoutInterval::Time(Duration::from_secs(5)));
    // The heats knock nobody out.
    assert!(setup.session.snapshot().knockout.is_none());
    setup.command_at(20_000, Command::Start).unwrap();
    assert!(setup.session.snapshot().knockout.is_some());
    setup.take_result_changes_and_announcements();
    setup.pass(1, 22_500);
    tick_at(&mut setup, 25_100);
    let events = setup.session.take_announcements();
    assert!(
        events.contains(&AnnouncementDto::KnockedOut { lane: 0 }),
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AnnouncementDto::MeetingOver { .. })),
        "{events:?}"
    );
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    let (saved, _) = results(&mut setup);
    let final_heat = saved.iter().find(|r| r.kind == ResultKind::Heat).unwrap();
    assert_eq!(final_heat.ranking, slotpilot_store::ResultRanking::Knockout);
    assert_eq!(final_heat.length, None);
    let order: Vec<_> = final_heat
        .entries
        .iter()
        .map(|e| (e.lane, e.knocked_out.map(|out| out.lap)))
        .collect();
    assert_eq!(order, [(Some(2), None), (Some(1), Some(0))]);
    let overall = saved
        .iter()
        .find(|r| r.kind == ResultKind::Meeting)
        .unwrap();
    assert_eq!(overall.ranking, slotpilot_store::ResultRanking::Distance);
    let winner = overall.entries[0].driver.as_ref().unwrap().id;
    assert_eq!(winner, 1);
}

#[test]
fn a_knockout_due_in_a_pause_ends_the_final_once_resumed() {
    let mut setup = knockout_final(KnockoutInterval::Laps(2));
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(1, 22_500);
    setup.command_at(23_000, Command::Pause).unwrap();
    let correction = CorrectionDto::AdjustLaps { laps: 1 };
    setup.session.correct(1, None, correction).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    setup.take_result_changes_and_announcements();
    setup.command_at(30_000, Command::Resume).unwrap();
    let events = setup.session.take_announcements();
    assert!(
        events.contains(&AnnouncementDto::KnockedOut { lane: 0 }),
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AnnouncementDto::MeetingOver { .. })),
        "{events:?}"
    );
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 2, "the final and the overall result");
}

/// Race control ends `setup`'s race or heat at `end` ms, after its last
/// knock-out fell due and before a tick worked it out; the journal of the
/// run replayed then hands its results over instead of offering it again.
fn end_after_the_last_knockout_fell_due(mut setup: Setup, fresh: Setup, end: u64) {
    let mut journal = Vec::new();
    setup.command_at(end, Command::End).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    let (saved, _) = results(&mut setup);
    assert!(!saved.is_empty());
    assert!(
        saved[0]
            .events
            .iter()
            .any(|e| e.kind == ResultEventKind::End),
        "{:?}",
        saved[0].events
    );
    journal_of(&mut setup, &mut journal);

    let mut after = fresh;
    after.session.take_journal_changes();
    after.session.offer_recovery(journal, Some(end));
    assert_eq!(after.session.status_now().recovery, None);
    assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);
    let rebuilt: Vec<_> = after
        .session
        .take_result_changes()
        .into_iter()
        .filter_map(|change| match change {
            ResultChange::SaveIfMissing { result, .. } => Some(result.entries),
            _ => None,
        })
        .collect();
    assert!(rebuilt.contains(&saved[0].entries));
}

#[test]
fn a_race_ended_after_its_last_knockout_fell_due_replays_as_over() {
    let every = KnockoutInterval::Time(Duration::from_secs(60));
    let mut setup = knockout(2, &[0, 1], every);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    tick_at(&mut setup, 59_900);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    end_after_the_last_knockout_fell_due(setup, knockout(2, &[0, 1], every), 60_500);
}

#[test]
fn a_knockout_final_ended_after_its_last_knockout_fell_due_replays_as_over() {
    let every = KnockoutInterval::Time(Duration::from_secs(5));
    let mut setup = knockout_final(every);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(1, 22_500);
    tick_at(&mut setup, 24_900);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    end_after_the_last_knockout_fell_due(setup, knockout_heats(every), 25_500);
}
