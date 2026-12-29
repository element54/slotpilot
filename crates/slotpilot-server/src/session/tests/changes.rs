//! Tests of team races and driver changes.

use super::*;

#[test]
fn a_team_hands_its_car_to_another_driver_who_gets_the_laps_after() {
    let mut setup = Setup::new(RaceMode::Laps(3));
    setup.session.set_lane_entries(vec![team(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.session.take_announcements();
    setup.at(5_000);
    setup.session.change_driver(0, 11).unwrap();
    let shown = setup.session.snapshot().track.lanes[0].clone();
    assert_eq!(shown.driver.map(|d| d.id), Some(11));
    assert_eq!(shown.team.map(|t| t.name), Some("Team 0".into()));
    assert_eq!(
        shown.drivers.iter().map(|d| d.id).collect::<Vec<_>>(),
        [1, 11]
    );
    assert!(matches!(
        setup.session.take_announcements()[..],
        [AnnouncementDto::DriverChange { lane: 0, ref driver }] if driver.id == 11
    ));
    setup.pass(0, 8_000);
    setup.pass(0, 11_000);
    setup.pass(1, 12_000);
    setup.pass(1, 14_000);
    setup.pass(1, 16_000);
    let (saved, _) = results(&mut setup);
    let entry = saved[0].entries.iter().find(|e| e.lane == Some(1)).unwrap();
    assert_eq!(entry.driver.as_ref().map(|d| d.id), Some(1), "who started");
    assert_eq!(entry.team.as_ref().map(|t| t.id), Some(Some(1)));
    assert_eq!(
        entry.drivers.iter().map(|d| d.id).collect::<Vec<_>>(),
        [1, 11]
    );
    assert_eq!(
        entry.driver_changes,
        [slotpilot_store::ResultDriverChange {
            at_s: 5.0,
            lap: 2,
            driver: 11,
        }]
    );
    assert_eq!(entry.lap_drivers, [1, 11, 11]);
    assert!(
        saved[0]
            .events
            .iter()
            .any(|e| e.kind == ResultEventKind::DriverChange && e.lane == Some(1))
    );
    // A single driver has none of it.
    let single = saved[0].entries.iter().find(|e| e.lane == Some(2)).unwrap();
    assert!(single.team.is_none() && single.lap_drivers.is_empty());
    // Back in setup, the lane shows who starts again.
    setup.command_at(17_000, Command::BackToSetup).unwrap();
    assert_eq!(
        setup.session.snapshot().track.lanes[0]
            .driver
            .as_ref()
            .map(|d| d.id),
        Some(1)
    );
}

#[test]
fn only_a_team_driver_other_than_the_one_driving_takes_over_in_a_run() {
    let mut setup = Setup::new(RaceMode::Laps(3));
    setup.session.set_lane_entries(vec![team(0), driver(1)]);
    assert_eq!(
        setup.session.change_driver(0, 11),
        Err(SessionError::NotAllowed),
        "not in setup"
    );
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.change_driver(0, 1),
        Err(SessionError::NotAllowed),
        "already driving"
    );
    assert_eq!(
        setup.session.change_driver(1, 12),
        Err(SessionError::UnknownDriver),
        "a single driver"
    );
    assert_eq!(
        setup.session.change_driver(0, 99),
        Err(SessionError::UnknownDriver)
    );
    assert_eq!(
        setup.session.change_driver(5, 11),
        Err(SessionError::UnknownLane)
    );
    // During a pause it works.
    setup.command_at(1_000, Command::Pause).unwrap();
    assert_eq!(setup.session.change_driver(0, 11), Ok(()));
    assert_eq!(setup.session.change_driver(0, 1), Ok(()));
}

/// A time race whose plan changes drivers every 10 s, warned 3 s
/// before, with a team on lane 0 and a single driver on lane 1.
fn planned_changes() -> Setup {
    let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(600)));
    profile.driver_changes.plan = Some(ChangePlan {
        every: Duration::from_secs(10),
        warn: Duration::from_secs(3),
    });
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![team(0), driver(1)]);
    setup
}

fn next_change(setup: &Setup, lane: usize) -> Option<(i64, u64)> {
    let snapshot = setup.session.snapshot();
    let standing = snapshot.standings.iter().find(|s| s.lane == lane)?;
    standing
        .next_change
        .as_ref()
        .map(|next| (next.driver.id, next.in_ms))
}

fn soon(setup: &mut Setup) -> Vec<(usize, i64, u64)> {
    setup
        .session
        .take_announcements()
        .into_iter()
        .filter_map(|a| match a {
            AnnouncementDto::DriverChangeSoon {
                lane, driver, in_s, ..
            } => Some((lane, driver.id, in_s)),
            _ => None,
        })
        .collect()
}

fn at_controller(setup: &Setup, lane: usize) -> Option<i64> {
    setup.session.snapshot().track.lanes[lane]
        .driver
        .as_ref()
        .map(|d| d.id)
}

#[test]
fn the_plan_warns_of_a_change_and_hands_the_car_on_when_it_is_due() {
    let mut setup = planned_changes();
    assert_eq!(next_change(&setup, 0), None, "not in setup");
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    assert_eq!(next_change(&setup, 0), Some((11, 10_000)));
    assert_eq!(next_change(&setup, 1), None, "a single driver");
    tick_at(&mut setup, 6_500);
    assert_eq!(soon(&mut setup), []);
    tick_at(&mut setup, 7_100);
    assert_eq!(soon(&mut setup), [(0, 11, 3)]);
    assert_eq!(next_change(&setup, 0), Some((11, 2_900)));
    tick_at(&mut setup, 8_000);
    assert_eq!(soon(&mut setup), [], "warned once");
    tick_at(&mut setup, 10_000);
    assert_eq!(at_controller(&setup, 0), Some(11));
    assert!(setup.session.take_announcements().iter().any(
        |a| matches!(a, AnnouncementDto::DriverChange { lane: 0, driver } if driver.id == 11)
    ));
    assert_eq!(next_change(&setup, 0), Some((1, 10_000)), "round again");
    // A change by hand starts the interval again.
    setup.at(13_000);
    setup.session.change_driver(0, 1).unwrap();
    assert_eq!(next_change(&setup, 0), Some((11, 10_000)));
    tick_at(&mut setup, 20_000);
    assert_eq!(at_controller(&setup, 0), Some(1));
    tick_at(&mut setup, 23_000);
    assert_eq!(at_controller(&setup, 0), Some(11));
}

#[test]
fn the_plan_waits_during_a_pause_and_is_not_followed_twice_after_a_crash() {
    let mut before = planned_changes();
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.command_at(5_000, Command::Pause).unwrap();
    tick_at(&mut before, 30_000);
    assert_eq!(at_controller(&before, 0), Some(1), "not during a pause");
    assert_eq!(next_change(&before, 0), Some((11, 0)), "due");
    before.command_at(30_000, Command::Resume).unwrap();
    tick_at(&mut before, 30_100);
    assert_eq!(at_controller(&before, 0), Some(11));
    before.take_result_changes_and_announcements();
    journal_of(&mut before, &mut journal);

    let mut after = planned_changes();
    after.session.offer_recovery(journal, Some(31_000));
    after.session.recover().unwrap();
    assert_eq!(at_controller(&after, 0), Some(11));
    let (driver, in_ms) = next_change(&after, 0).unwrap();
    assert_eq!(driver, 1);
    assert!(
        in_ms > 8_000,
        "{in_ms}: the change from the journal, not a new one"
    );
}

/// A session whose race profile has driver changes as `changes`, with
/// a team on lane 0 and a single driver on lane 1.
fn changing(mode: RaceMode, changes: DriverChangeSettings) -> Setup {
    let mut profile = race_profile("r", mode);
    profile.driver_changes = changes;
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![team(0), driver(1)]);
    setup
}

fn rule_breaches(setup: &mut Setup) -> Vec<(usize, ChangeRuleDto, Option<i64>)> {
    setup
        .session
        .take_announcements()
        .into_iter()
        .filter_map(|a| match a {
            AnnouncementDto::DriverChangeRule { lane, rule, driver } => {
                Some((lane, rule, driver.map(|d| d.id)))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_change_takes_the_power_off_the_team_lane_for_a_while() {
    let mut setup = changing(
        RaceMode::Time(Duration::from_secs(600)),
        DriverChangeSettings {
            procedure: ChangeProcedure::PowerOff {
                off: Duration::from_secs(3),
            },
            ..Default::default()
        },
    );
    setup.command_at(0, Command::Start).unwrap();
    assert!(setup.session.snapshot().power_cut.is_empty());
    setup.at(5_000);
    setup.session.change_driver(0, 11).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.power_cut, [0]);
    assert!(snapshot.track_power, "the other lanes drive on");
    setup.at(7_900);
    assert_eq!(setup.session.snapshot().power_cut, [0]);
    setup.at(8_000);
    assert!(setup.session.snapshot().power_cut.is_empty());
}

#[test]
fn a_planned_change_at_the_pit_waits_for_the_next_pit_stop() {
    let mut setup = changing(
        RaceMode::Time(Duration::from_secs(600)),
        DriverChangeSettings {
            plan: Some(ChangePlan {
                every: Duration::from_secs(10),
                warn: Duration::ZERO,
            }),
            procedure: ChangeProcedure::Pit,
            ..Default::default()
        },
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.leave(0, 4_010);
    setup.session.take_announcements();
    tick_at(&mut setup, 10_000);
    let due: Vec<_> = setup
        .session
        .take_announcements()
        .into_iter()
        .filter(|a| matches!(a, AnnouncementDto::DriverChangeDue { lane: 0, driver, .. } if driver.id == 11))
        .collect();
    assert_eq!(due.len(), 1);
    assert_eq!(at_controller(&setup, 0), Some(1), "waits for the pit");
    assert_eq!(next_change(&setup, 0), Some((11, 0)));
    tick_at(&mut setup, 11_000);
    assert!(
        !setup
            .session
            .take_announcements()
            .iter()
            .any(|a| matches!(a, AnnouncementDto::DriverChangeDue { .. })),
        "said once"
    );
    setup.pass(0, 12_000);
    setup.leave(0, 13_500);
    assert_eq!(at_controller(&setup, 0), Some(11));
    assert_eq!(next_change(&setup, 0), Some((1, 10_000)));
}

#[test]
fn a_stint_too_long_is_warned_of_once_per_stint() {
    let mut setup = changing(
        RaceMode::Time(Duration::from_secs(600)),
        DriverChangeSettings {
            max_stint: Some(ChangeRule {
                limit: Duration::from_secs(5),
                then: RuleBreach::Warn,
            }),
            ..Default::default()
        },
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.session.take_announcements();
    tick_at(&mut setup, 5_000);
    assert_eq!(rule_breaches(&mut setup), []);
    tick_at(&mut setup, 5_100);
    assert_eq!(
        rule_breaches(&mut setup),
        [(0, ChangeRuleDto::MaxStint, Some(1))]
    );
    tick_at(&mut setup, 7_000);
    assert_eq!(rule_breaches(&mut setup), []);
    setup.at(8_000);
    setup.session.change_driver(0, 11).unwrap();
    tick_at(&mut setup, 13_100);
    assert_eq!(
        rule_breaches(&mut setup),
        [(0, ChangeRuleDto::MaxStint, Some(11))]
    );
}

#[test]
fn a_penalty_for_a_stint_too_long_is_not_given_again_after_a_crash() {
    let changes = DriverChangeSettings {
        max_stint: Some(ChangeRule {
            limit: Duration::from_secs(5),
            then: RuleBreach::Penalty(Penalty::Time(Duration::from_secs(10))),
        }),
        ..Default::default()
    };
    let mode = RaceMode::Time(Duration::from_secs(600));
    let mut before = changing(mode, changes);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 3_000);
    tick_at(&mut before, 5_100);
    assert_eq!(before.session.snapshot().penalties.len(), 1);
    before.take_result_changes_and_announcements();
    journal_of(&mut before, &mut journal);

    let mut after = changing(mode, changes);
    after.session.offer_recovery(journal, Some(6_000));
    after.session.recover().unwrap();
    after.command_at(7_000, Command::Resume).unwrap();
    tick_at(&mut after, 8_000);
    assert_eq!(after.session.snapshot().state, RaceStatus::Running);
    assert_eq!(after.session.snapshot().penalties.len(), 1);
}

#[test]
fn a_team_done_is_held_to_its_changes_and_shares() {
    let mut setup = changing(
        RaceMode::Laps(3),
        DriverChangeSettings {
            min_changes: Some(ChangeRule {
                limit: 2,
                then: RuleBreach::Penalty(Penalty::Time(Duration::from_secs(10))),
            }),
            min_share: Some(ChangeRule {
                limit: 50,
                then: RuleBreach::Warn,
            }),
            ..Default::default()
        },
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.at(5_000);
    setup.session.change_driver(0, 11).unwrap();
    setup.pass(0, 8_000);
    setup.session.take_announcements();
    setup.pass(0, 11_000);
    // Anna drove 5 s of 11 s.
    assert_eq!(
        rule_breaches(&mut setup),
        [(0, ChangeRuleDto::MinShare, Some(1))]
    );
    let penalties = setup.session.snapshot().penalties;
    assert_eq!(penalties.len(), 1);
    assert_eq!(penalties[0].source, PenaltySource::DriverChanges);
    setup.pass(1, 12_000);
    setup.pass(1, 14_000);
    setup.pass(1, 16_000);
    let (saved, _) = results(&mut setup);
    let events = &saved[0].events;
    assert!(
        events
            .iter()
            .any(|e| e.kind == ResultEventKind::TooFewChanges && e.lane == Some(1))
    );
    assert!(
        events
            .iter()
            .any(|e| e.kind == ResultEventKind::DrivingShareShort
                && e.lane == Some(1)
                && e.driver == Some(1))
    );
    assert!(
        events
            .iter()
            .any(|e| e.kind == ResultEventKind::DriverChange && e.driver == Some(11))
    );
    assert_eq!(saved[0].penalties[0].source, PenaltySource::DriverChanges);
    // The single driver is held to nothing.
    assert!(!events.iter().any(|e| e.lane == Some(2)
        && matches!(
            e.kind,
            ResultEventKind::TooFewChanges | ResultEventKind::DrivingShareShort
        )));
}

/// The team of `team(lane)` as an entrant of a race in heats.
fn team_entrant(lane: usize) -> EntrantDto {
    let entry = team(lane);
    EntrantDto {
        driver: entry.driver.unwrap(),
        car: None,
        team: entry.team,
        drivers: entry.drivers,
    }
}

#[test]
fn teams_change_lanes_between_sections_and_keep_a_standing_after_each() {
    let mut setup = meeting(2, 2, rotation(), &[]);
    setup
        .session
        .set_entrants(vec![team_entrant(0), team_entrant(1)])
        .unwrap();
    setup.command_at(0, Command::Start).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(lane_drivers(&snapshot), [Some(1), Some(2)]);
    assert_eq!(
        snapshot.track.lanes[0]
            .team
            .as_ref()
            .map(|t| t.name.clone()),
        Some("Team 0".into())
    );
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    setup.at(4_000);
    setup.session.change_driver(0, 11).unwrap();
    assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(11), Some(2)]);
    setup.pass(0, 5_000);
    setup.pass(1, 6_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    // The next section: the teams swap lanes, each starter drives again.
    setup.command_at(10_000, Command::Start).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(lane_drivers(&snapshot), [Some(2), Some(1)]);
    setup.at(11_000);
    setup.session.change_driver(1, 11).unwrap();
    assert_eq!(
        setup.session.change_driver(0, 11),
        Err(SessionError::UnknownDriver)
    );
    setup.pass(0, 13_000);
    setup.pass(1, 13_500);
    setup.pass(0, 15_000);
    setup.pass(1, 16_000);
    let (saved, _) = results(&mut setup);
    let heat = |number: usize| {
        saved
            .iter()
            .find(|r| {
                r.kind == ResultKind::Heat && r.heat.as_ref().map(|h| h.number) == Some(number)
            })
            .unwrap()
    };
    let first = heat(1);
    let team0 = first.entries.iter().find(|e| e.lane == Some(1)).unwrap();
    assert_eq!(
        team0.team.as_ref().map(|t| t.name.clone()),
        Some("Team 0".into())
    );
    assert_eq!(team0.lap_drivers, [1, 11]);
    assert_eq!(
        first
            .standings_after
            .iter()
            .map(|e| (e.team.as_ref().map(|t| t.name.clone()), e.laps))
            .collect::<Vec<_>>(),
        [(Some("Team 0".into()), 2), (Some("Team 1".into()), 2)]
    );
    let second = heat(2);
    let team0 = second.entries.iter().find(|e| e.lane == Some(2)).unwrap();
    assert_eq!(team0.lap_drivers, [11, 11]);
    assert_eq!(second.standings_after.len(), 2);
    assert!(second.standings_after.iter().all(|e| e.laps == 4));
    let overall = saved
        .iter()
        .find(|r| r.kind == ResultKind::Meeting)
        .unwrap();
    assert!(overall.entries.iter().all(|e| e.team.is_some()));
    assert!(overall.standings_after.is_empty());
}

#[test]
fn a_heat_driven_again_keeps_none_of_the_changes_of_the_attempt_thrown_away() {
    let mut setup = meeting(2, 2, rotation(), &[]);
    setup
        .session
        .set_entrants(vec![team_entrant(0), team_entrant(1)])
        .unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    setup.at(4_000);
    setup.session.change_driver(0, 11).unwrap();
    setup.pass(0, 5_000);
    setup.pass(1, 6_000);
    // The second heat: Team 0 on lane 2 changes, then it is thrown away.
    setup.command_at(10_000, Command::Start).unwrap();
    setup.at(11_000);
    setup.session.change_driver(1, 11).unwrap();
    setup.pass(1, 13_000);
    setup.command_at(14_000, Command::DiscardHeat).unwrap();
    setup.command_at(20_000, Command::Start).unwrap();
    assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(2), Some(1)]);
    setup.pass(0, 23_000);
    setup.pass(1, 23_500);
    setup.pass(0, 25_000);
    setup.pass(1, 26_000);
    let (saved, _) = results(&mut setup);
    let team0 = |number: usize| {
        saved
            .iter()
            .rfind(|r| {
                r.kind == ResultKind::Heat && r.heat.as_ref().map(|h| h.number) == Some(number)
            })
            .unwrap()
            .entries
            .iter()
            .find(|e| e.team.as_ref().map(|t| t.name.as_str()) == Some("Team 0"))
            .unwrap()
            .clone()
    };
    let first = team0(1);
    assert_eq!(first.lap_drivers, [1, 11]);
    assert_eq!(first.driver_changes.len(), 1);
    let second = team0(2);
    assert_eq!(second.lap_drivers, [1, 1]);
    assert_eq!(second.driver_changes, []);
}

#[test]
fn the_plan_changes_drivers_in_every_heat_counting_from_its_start() {
    let mut profile = race_profile("r", RaceMode::Laps(2));
    profile.meeting = Some(rotation());
    profile.driver_changes.plan = Some(ChangePlan {
        every: Duration::from_secs(10),
        warn: Duration::from_secs(3),
    });
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    setup
        .session
        .set_entrants(vec![team_entrant(0), team_entrant(1)])
        .unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(next_change(&setup, 0), Some((11, 10_000)));
    setup.pass(0, 3_000);
    setup.pass(1, 3_500);
    tick_at(&mut setup, 10_000);
    assert_eq!(
        lane_drivers(&setup.session.snapshot()),
        [Some(11), Some(12)]
    );
    setup.pass(0, 12_000);
    setup.pass(1, 12_500);
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    // The next heat begins with the starters and its own interval.
    setup.command_at(20_000, Command::Start).unwrap();
    assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(2), Some(1)]);
    assert_eq!(next_change(&setup, 1), Some((11, 10_000)));
    tick_at(&mut setup, 29_000);
    assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(2), Some(1)]);
    tick_at(&mut setup, 30_000);
    assert_eq!(
        lane_drivers(&setup.session.snapshot()),
        [Some(12), Some(11)]
    );
}

#[test]
fn a_driver_is_on_one_entrant_only() {
    let mut setup = meeting(2, 2, rotation(), &[]);
    assert_eq!(
        setup
            .session
            .set_entrants(vec![team_entrant(0), entrant(11)]),
        Err(SessionError::DriverTwice)
    );
}

#[test]
fn a_driver_change_survives_a_crash() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.session.set_lane_entries(vec![team(0)]);
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    before.at(5_000);
    before.session.change_driver(0, 11).unwrap();
    before.pass(0, 8_000);
    before.take_result_changes_and_announcements();
    journal_of(&mut before, &mut journal);

    let mut after = Setup::new(RaceMode::Laps(10));
    after.session.offer_recovery(journal, Some(9_000));
    after.session.recover().unwrap();
    assert_eq!(
        after.session.snapshot().track.lanes[0]
            .driver
            .as_ref()
            .map(|d| d.id),
        Some(11)
    );
    // The replay announces nothing of it again.
    assert!(
        !after
            .session
            .take_announcements()
            .iter()
            .any(|a| matches!(a, AnnouncementDto::DriverChange { .. }))
    );
}
