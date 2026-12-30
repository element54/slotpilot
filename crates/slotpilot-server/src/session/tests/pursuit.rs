//! Tests of pursuit races.

use super::*;

/// A pursuit race of `laps` laps on two lanes, started by race control
/// at once and resumed so too, for drivers 1 and 2.
fn pursuit(laps: usize) -> Setup {
    pursuit_with(laps, |_| {})
}

/// `pursuit`, with the race profile changed by `change`.
fn pursuit_with(laps: usize, change: impl FnOnce(&mut RaceProfile)) -> Setup {
    let mut profile = with_start_modes(
        race_profile("r", RaceMode::Laps(laps)),
        Some(StartMode::RaceControl),
        None,
        Some(StartMode::RaceControl),
    );
    profile.pursuit = Some(slotpilot_core::PursuitRules {
        order: slotpilot_core::PursuitOrder::Pursuit,
        max_gap: Duration::from_secs(30),
    });
    change(&mut profile);
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup
}

/// Drives a qualifying with everyone at once whose drivers set `best`
/// (by lane) as their only lap, and goes back to setup for the race.
fn qualify(setup: &mut Setup, best: &[u64]) {
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    for (lane, &millis) in best.iter().enumerate() {
        setup.pass(lane, millis);
    }
    setup.command_at(9_000, Command::End).unwrap();
    setup.command_at(9_000, Command::BackToSetup).unwrap();
    setup.session.select_kind(SessionKind::Race).unwrap();
    setup.take_result_changes_and_announcements();
}

/// Each lane's time left until its green.
fn greens_in(setup: &Setup) -> Vec<Option<u32>> {
    let snapshot = setup.session.snapshot();
    snapshot.track.lanes.iter().map(|l| l.green_in_ms).collect()
}

fn lane_gos(setup: &mut Setup) -> Vec<AnnouncementDto> {
    setup
        .session
        .take_announcements()
        .into_iter()
        .filter(|event| matches!(event, AnnouncementDto::LaneGo { .. }))
        .collect()
}

fn begin_gaps(journal: &[JournalEntry]) -> Vec<u64> {
    match journal.first() {
        Some(JournalEntry::Begin { start_gaps_ms, .. }) => start_gaps_ms.clone(),
        _ => panic!("no begin"),
    }
}

#[test]
fn the_best_laps_of_a_qualifying_are_kept_with_the_setup_choices() {
    let mut setup = pursuit(10);
    qualify(&mut setup, &[4_000, 4_200]);
    let choices = setup.session.setup_choices();
    assert_eq!(
        choices.qualifying_best,
        BTreeMap::from([(1, 4_000), (2, 4_200)])
    );
    let json = serde_json::to_string(&choices).unwrap();
    assert!(
        json.contains(r#""qualifying_best":{"1":4000,"2":4200}"#),
        "{json}"
    );
    let mut after = pursuit(10);
    after
        .session
        .restore_choices(&serde_json::from_str(&json).unwrap(), Vec::new())
        .unwrap();
    assert_eq!(
        after.session.setup_choices().qualifying_best,
        choices.qualifying_best
    );
    // Choices kept before pursuit races have none.
    let old = r#"{"track":"a","race":"r","kind":"race","mini":{"length":{"kind":"laps","laps":10},"fuel_per_lap":null,"start_lights":true},"entrants":[],"order":"qualifying","draw":[],"qualifying_result":[1,2]}"#;
    let old: SetupChoices = serde_json::from_str(old).unwrap();
    assert!(old.qualifying_best.is_empty());
    assert_eq!(old.qualifying_result, Some(vec![1, 2]));
    assert!(
        !serde_json::to_string(&old)
            .unwrap()
            .contains("qualifying_best")
    );
}

/// What a start order, a pursuit race and the setup kept say of the last
/// qualifying.
fn qualified(setup: &Setup) -> (Option<Vec<i64>>, BTreeMap<i64, u64>, Option<String>) {
    let choices = setup.session.setup_choices();
    (
        choices.qualifying_result,
        choices.qualifying_best,
        choices.qualifying_run,
    )
}

#[test]
fn a_finished_qualifying_thrown_away_leaves_no_order_nor_best_laps() {
    let none = (None, BTreeMap::new(), None);
    let mut setup = pursuit(10);
    assert_eq!(qualified(&setup), none);
    // The one before does not come back either.
    qualify(&mut setup, &[4_000, 4_200]);
    let first = qualified(&setup);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(1, 13_000);
    setup.command_at(19_000, Command::End).unwrap();
    assert_ne!(qualified(&setup), first);
    setup.command_at(20_000, Command::Discard).unwrap();
    assert_eq!(qualified(&setup), none);

    // The next race is as without any qualifying.
    setup.session.select_kind(SessionKind::Race).unwrap();
    let snapshot = setup.session.snapshot();
    assert!(snapshot.pursuit_without_qualifying);
    assert!(snapshot.pursuit_preview.iter().all(|lane| lane.gap_ms == 0));
    setup.command_at(30_000, Command::Start).unwrap();
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    assert_eq!(begin_gaps(&journal), [0, 0]);
    setup.command_at(31_000, Command::Discard).unwrap();

    // Until the next one is driven.
    qualify(&mut setup, &[4_000, 4_200]);
    assert_eq!(qualified(&setup).0, Some(vec![1, 2]));
}

#[test]
fn only_a_finished_qualifying_thrown_away_takes_the_order_along() {
    let mut setup = pursuit(10);
    qualify(&mut setup, &[4_000, 4_200]);
    let first = qualified(&setup);
    // One under way has given none yet.
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(1, 13_000);
    setup.command_at(14_000, Command::Discard).unwrap();
    assert_eq!(qualified(&setup), first);
    // Nor does a race or a practice.
    for kind in [SessionKind::Race, SessionKind::Practice] {
        setup.session.select_kind(kind).unwrap();
        setup.command_at(20_000, Command::Start).unwrap();
        setup.command_at(21_000, Command::End).unwrap();
        setup.command_at(22_000, Command::Discard).unwrap();
        assert_eq!(qualified(&setup), first);
    }
    // Begun again, a finished one keeps its result, and so its order.
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(30_000, Command::Start).unwrap();
    setup.pass(1, 33_000);
    setup.command_at(39_000, Command::End).unwrap();
    setup.command_at(40_000, Command::Restart).unwrap();
    assert_eq!(qualified(&setup).0, Some(vec![2, 1]));
}

#[test]
fn a_pursuit_race_gives_each_lane_its_green_after_its_gap_from_the_qualifying() {
    let mut setup = pursuit(10);
    qualify(&mut setup, &[4_000, 4_200]);
    assert!(!setup.session.snapshot().pursuit_without_qualifying);
    let mut journal = Vec::new();
    setup.command_at(10_000, Command::Start).unwrap();
    journal_of(&mut setup, &mut journal);
    // 200 ms behind over 10 laps.
    assert_eq!(begin_gaps(&journal), [0, 2_000]);
    assert_eq!(greens_in(&setup), [None, Some(2_000)]);
    assert_eq!(setup.session.snapshot().power_cut, [1]);
    assert!(setup.session.snapshot().track_power);
    tick_at(&mut setup, 11_500);
    assert_eq!(greens_in(&setup), [None, Some(500)]);
    assert_eq!(lane_gos(&mut setup), []);
    tick_at(&mut setup, 12_050);
    assert_eq!(lane_gos(&mut setup), [AnnouncementDto::LaneGo { lane: 1 }]);
    assert_eq!(greens_in(&setup), [None, None]);
    assert!(setup.session.snapshot().power_cut.is_empty());
    // Logged at its green, once.
    tick_at(&mut setup, 13_000);
    assert_eq!(lane_gos(&mut setup), []);
    assert_eq!(logged(&setup, ResultEventKind::LaneGreen), [(Some(2), 2.0)]);
}

#[test]
fn a_relay_shared_with_a_lane_that_has_its_green_is_on() {
    let profile = pursuit(10).session.races[0].clone();
    let mut setup = Setup::with(vec![sharing_a_relay(2)], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    qualify(&mut setup, &[4_000, 4_200]);
    setup.command_at(10_000, Command::Start).unwrap();
    assert_eq!(greens_in(&setup), [None, Some(2_000)]);
    assert!(setup.session.snapshot().power_cut.is_empty());
    // A pass before its green is still no lap.
    setup.pass(1, 11_000);
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
}

#[test]
fn a_pause_holds_the_greens_still_to_come() {
    let mut setup = pursuit(10);
    qualify(&mut setup, &[4_000, 4_200]);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.command_at(11_000, Command::Pause).unwrap();
    tick_at(&mut setup, 30_000);
    assert_eq!(greens_in(&setup), [None, Some(1_000)]);
    assert_eq!(setup.session.snapshot().power_cut, [1]);
    assert_eq!(lane_gos(&mut setup), []);
    // Resumed through its start mode: green for the rest at once.
    setup.command_at(40_000, Command::Resume).unwrap();
    tick_at(&mut setup, 40_900);
    assert_eq!(greens_in(&setup), [None, Some(100)]);
    // A pass before it is no lap.
    setup.pass(1, 40_950);
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    tick_at(&mut setup, 41_000);
    assert_eq!(lane_gos(&mut setup), [AnnouncementDto::LaneGo { lane: 1 }]);
    // Lap 1 is timed from its green.
    setup.pass(1, 45_200);
    let snapshot = setup.session.snapshot();
    let lane_1 = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
    assert_eq!((lane_1.laps, lane_1.last_lap_ms), (1, Some(4_200)));
}

#[test]
fn a_pass_before_the_own_green_after_the_first_is_a_reported_false_start_with_its_penalty() {
    let mut setup = pursuit_with(10, |profile| {
        profile.penalties.false_start = Some(Penalty::Time(Duration::from_secs(5)));
    });
    qualify(&mut setup, &[4_000, 4_200]);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.take_result_changes_and_announcements();
    setup.pass(1, 11_000);
    setup.pass(1, 11_800);
    let said: Vec<_> = setup
        .session
        .take_announcements()
        .into_iter()
        .filter(|e| matches!(e, AnnouncementDto::FalseStart { .. }))
        .collect();
    assert_eq!(
        said,
        [AnnouncementDto::FalseStart {
            lane: 1,
            aborted: false
        }]
    );
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    let penalties: Vec<_> = snapshot
        .penalties
        .iter()
        .map(|p| (p.lane, p.penalty, p.source))
        .collect();
    assert_eq!(
        penalties,
        [(
            1,
            PenaltyDto::Time { time_ms: 5_000 },
            PenaltySource::FalseStart
        )]
    );
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    assert_eq!(
        logged(&setup, ResultEventKind::FalseStart),
        [(Some(2), 1.0)]
    );
    let (_, result) = setup.session.run_result().unwrap();
    let passes: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == ResultEventKind::Pass)
        .map(|e| e.pass)
        .collect();
    assert_eq!(
        passes,
        [Some(PassStatus::BeforeGreen), Some(PassStatus::BeforeGreen)]
    );
    // After its green it drives as anyone.
    setup.pass(1, 12_400);
    assert_eq!(reactions(&setup)[1].1, Some(400));
}

#[test]
fn before_the_first_green_the_false_start_rule_of_the_profile_applies() {
    let mut setup = pursuit_with(10, |profile| {
        profile.start_lights = Some(StartLightSettings {
            qualifying: None,
            resume: None,
            ..lights(FalseStart::Abort)
        });
    });
    setup.session.hold = || 0.0;
    qualify(&mut setup, &[4_000, 4_200]);
    setup.command_at(10_000, Command::Start).unwrap();
    assert!(setup.session.counting_down());
    setup.pass(1, 11_000);
    assert!(!setup.session.counting_down());
    assert!(setup.session.in_setup());
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::FalseStart {
                lane: 1,
                aborted: true
            })
    );
    // Started again, the first lane goes with the lights.
    setup.command_at(20_000, Command::Start).unwrap();
    tick_at(&mut setup, 24_200);
    assert_eq!(greens_in(&setup), [None, Some(2_000)]);
}

#[test]
fn each_lane_reacts_from_its_own_green() {
    let mut setup = pursuit(10);
    qualify(&mut setup, &[4_000, 4_200]);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 10_400);
    tick_at(&mut setup, 12_000);
    assert_eq!(best_starts(&mut setup), [], "lane 1 has not reacted");
    setup.pass(1, 12_350);
    assert_eq!(
        reactions(&setup),
        [
            (0, Some(400), false, Some(400)),
            (1, Some(350), true, Some(2_350))
        ]
    );
    assert_eq!(
        best_starts(&mut setup),
        [AnnouncementDto::BestStart {
            lane: 1,
            reaction_ms: 350
        }]
    );
}

#[test]
fn a_replay_of_the_journal_starts_the_lanes_alike() {
    let mut before = pursuit(10);
    qualify(&mut before, &[4_000, 4_200]);
    let mut journal = Vec::new();
    before.command_at(10_000, Command::Start).unwrap();
    before.pass(0, 10_300);
    before.command_at(11_000, Command::Pause).unwrap();
    before.command_at(15_000, Command::Resume).unwrap();
    before.pass(1, 15_500);
    tick_at(&mut before, 16_000);
    before.pass(1, 16_250);
    before.pass(0, 18_000);
    journal_of(&mut before, &mut journal);
    // A fresh session, without the qualifying: the gaps come from the
    // journal.
    let mut after = pursuit(10);
    after.session.offer_recovery(journal, Some(16_300));
    after.session.recover().unwrap();
    assert_eq!(reactions(&after), reactions(&before));
    assert_eq!(after.laps(), before.laps());
    for kind in [
        ResultEventKind::LaneGreen,
        ResultEventKind::FalseStart,
        ResultEventKind::Reaction,
    ] {
        assert_eq!(logged(&after, kind), logged(&before, kind), "{kind:?}");
    }
    assert_eq!(logged(&after, ResultEventKind::LaneGreen), [(Some(2), 6.0)]);
}

#[test]
fn a_journal_begun_before_pursuit_races_starts_everyone_together() {
    let mut before = pursuit(10);
    qualify(&mut before, &[4_000, 4_200]);
    let mut journal = Vec::new();
    before.command_at(10_000, Command::Start).unwrap();
    journal_of(&mut before, &mut journal);
    let Some(JournalEntry::Begin { start_gaps_ms, .. }) = journal.first_mut() else {
        panic!("no begin");
    };
    start_gaps_ms.clear();
    let json = serde_json::to_string(&journal[0]).unwrap();
    assert!(!json.contains("start_gaps_ms"));
    journal[0] = serde_json::from_str(&json).unwrap();
    let mut after = pursuit(10);
    after.session.offer_recovery(journal, Some(10_500));
    after.session.recover().unwrap();
    assert_eq!(greens_in(&after), [None, None]);
    assert!(after.session.snapshot().power_cut.is_empty());
}

#[test]
fn without_any_qualifying_everyone_starts_together_and_race_control_is_told() {
    let mut setup = pursuit(10);
    assert!(setup.session.snapshot().pursuit_without_qualifying);
    // Not for a qualifying under the same profile.
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    assert!(!setup.session.snapshot().pursuit_without_qualifying);
    setup.session.select_kind(SessionKind::Race).unwrap();
    let mut journal = Vec::new();
    setup.command_at(1_000, Command::Start).unwrap();
    journal_of(&mut setup, &mut journal);
    assert_eq!(begin_gaps(&journal), [0, 0]);
    assert!(!setup.session.snapshot().pursuit_without_qualifying);
    assert_eq!(greens_in(&setup), [None, None]);
    assert!(setup.session.snapshot().power_cut.is_empty());
    // Nor without a pursuit.
    let setup = started_by_race_control(10);
    assert!(!setup.session.snapshot().pursuit_without_qualifying);
}

/// The start gaps the snapshot previews: lane, gap and best lap in ms.
fn previewed(setup: &Setup) -> Vec<(usize, u64, Option<u64>)> {
    setup
        .session
        .snapshot()
        .pursuit_preview
        .iter()
        .map(|gap| (gap.lane, gap.gap_ms, gap.best_ms))
        .collect()
}

#[test]
fn race_control_sees_the_start_gaps_in_setup_and_the_start_uses_them() {
    let mut setup = pursuit(10);
    qualify(&mut setup, &[4_000, 4_200]);
    assert_eq!(
        previewed(&setup),
        [(0, 0, Some(4_000)), (1, 2_000, Some(4_200))]
    );
    let mut journal = Vec::new();
    setup.command_at(10_000, Command::Start).unwrap();
    journal_of(&mut setup, &mut journal);
    assert_eq!(begin_gaps(&journal), [0, 2_000]);
    // Under way the lanes count down instead.
    assert_eq!(previewed(&setup), []);
    assert_eq!(greens_in(&setup), [None, Some(2_000)]);
}

#[test]
fn the_preview_of_the_start_gaps_is_what_the_start_uses() {
    type Change = fn(&mut RaceProfile);
    let handicap: Change = |profile| {
        profile.pursuit = Some(slotpilot_core::PursuitRules {
            order: slotpilot_core::PursuitOrder::Handicap,
            max_gap: Duration::from_secs(30),
        });
    };
    let capped: Change = |profile| {
        profile.pursuit = Some(slotpilot_core::PursuitRules {
            order: slotpilot_core::PursuitOrder::Pursuit,
            max_gap: Duration::from_millis(1_500),
        });
    };
    let unchanged: Change = |_| {};
    for (change, best, untimed) in [
        (unchanged, [4_000, 4_200], false),
        (unchanged, [4_300, 4_000], false),
        (handicap, [4_000, 4_200], false),
        (capped, [4_000, 4_200], false),
        (unchanged, [4_000, 4_200], true),
        (handicap, [4_000, 4_200], true),
    ] {
        let mut setup = pursuit_with(10, change);
        qualify(&mut setup, &best);
        if untimed {
            // A driver who did not drive the qualifying.
            setup.session.set_lane_entries(vec![driver(0), driver(5)]);
        }
        let preview = previewed(&setup);
        let mut journal = Vec::new();
        setup.command_at(10_000, Command::Start).unwrap();
        journal_of(&mut setup, &mut journal);
        let started = begin_gaps(&journal);
        let shown: Vec<u64> = (0..started.len())
            .map(|lane| {
                preview
                    .iter()
                    .find(|gap| gap.0 == lane)
                    .map_or(0, |gap| gap.1)
            })
            .collect();
        assert_eq!(shown, started, "{best:?}, untimed {untimed}");
        assert_eq!(preview.len(), 2);
        assert_eq!(preview[1].2.is_none(), untimed);
    }
}

#[test]
fn the_start_gaps_are_previewed_only_before_a_pursuit_race() {
    let mut setup = pursuit(10);
    // Without any qualifying everyone starts together.
    assert_eq!(previewed(&setup), [(0, 0, None), (1, 0, None)]);
    qualify(&mut setup, &[4_000, 4_200]);
    assert_eq!(previewed(&setup).len(), 2);
    // Not for a qualifying under the same profile.
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    assert_eq!(previewed(&setup), []);
    let json = serde_json::to_string(&setup.session.snapshot()).unwrap();
    assert!(!json.contains("pursuit_preview"), "{json}");
    // Not for lanes without a driver.
    setup.session.select_kind(SessionKind::Race).unwrap();
    setup.session.set_lane_entries(vec![driver(0)]);
    assert_eq!(previewed(&setup), [(0, 0, Some(4_000))]);
    // Nor without a pursuit.
    let mut plain = with_profile(race_profile("r", RaceMode::Laps(10)));
    plain.session.set_lane_entries(vec![driver(0), driver(1)]);
    assert_eq!(previewed(&plain), []);
}

#[test]
fn the_result_of_a_pursuit_race_has_the_start_gaps_and_laps_without_them() {
    let mut setup = pursuit(2);
    qualify(&mut setup, &[4_000, 4_500]);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 14_000);
    setup.pass(0, 18_000);
    tick_at(&mut setup, 11_000);
    setup.pass(1, 15_500);
    setup.pass(1, 20_000);
    let (saved, _) = results(&mut setup);
    let entries: Vec<_> = saved[0]
        .entries
        .iter()
        .map(|e| (e.lane, e.time_s, e.best_lap_s, e.start_gap_s))
        .collect();
    assert_eq!(
        entries,
        [
            (Some(1), Some(8.0), Some(4.0), Some(0.0)),
            (Some(2), Some(10.0), Some(4.5), Some(1.0))
        ]
    );
    assert!(
        saved[0]
            .to_csv(&[])
            .lines()
            .next()
            .unwrap()
            .contains(",start_gap_s,")
    );
    // Any other race has none.
    let mut setup = started_by_race_control(1);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_200);
    let (saved, _) = results(&mut setup);
    assert!(saved[0].entries.iter().all(|e| e.start_gap_s.is_none()));
}
