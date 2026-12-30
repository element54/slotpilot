//! Tests of a qualifying whose drivers take turns: in groups, everyone on
//! every lane, or one after another with more drivers than lanes.

use super::lap_notes::real_track;
use super::*;

/// A qualifying of `laps` laps as `style` says for the drivers `ids`, in
/// this order, on `lanes` lanes.
fn taking_turns(lanes: usize, laps: usize, style: QualifyingStyle, ids: &[i64]) -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.lane_off_at_finish = Some(Duration::ZERO);
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(laps),
        style,
    };
    let mut setup = Setup::with(vec![real_track(lanes)], vec![profile]);
    let entrants = ids.iter().map(|&id| entrant(id)).collect();
    setup.session.set_entrants(entrants).unwrap();
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.session.set_qualifying_order(ids.to_vec()).unwrap();
    setup
}

/// Four drivers in two groups on two lanes, two laps each.
fn two_groups() -> Setup {
    taking_turns(2, 2, QualifyingStyle::Simultaneous, &[1, 2, 3, 4])
}

fn plan_of(setup: &Setup) -> crate::protocol::QualifyingPlanDto {
    setup.session.snapshot().qualifying.plan.unwrap()
}

/// The drivers of each run, by lane.
fn groups(setup: &Setup) -> Vec<Vec<(usize, i64)>> {
    let runs = plan_of(setup).runs.into_iter();
    runs.map(|run| {
        let mut seats: Vec<_> = run.seats.iter().map(|s| (s.lane, s.driver)).collect();
        seats.sort_unstable();
        seats
    })
    .collect()
}

/// The overall standings: driver, laps and best lap.
fn overall(setup: &Setup) -> Vec<(i64, usize, Option<u64>)> {
    let standings = plan_of(setup).standings.into_iter();
    standings
        .map(|s| (s.driver, s.laps, s.best_lap_ms))
        .collect()
}

/// A run begun at `start` on lanes 0 and 1, with two laps of `times` each.
fn drive_run(setup: &mut Setup, start: u64, times: [u64; 2]) {
    setup.command_at(start, Command::Start).unwrap();
    let mut passes: Vec<_> = [0, 1]
        .into_iter()
        .flat_map(|lane| [1, 2].map(|lap| (start + lap * times[lane], lane)))
        .collect();
    passes.sort_unstable();
    for (at, lane) in passes {
        setup.pass(lane, at);
    }
}

fn ids(result: &RaceResult) -> Vec<Option<i64>> {
    let drivers = result.entries.iter().map(|entry| entry.driver.as_ref());
    drivers.map(|driver| driver.map(|d| d.id)).collect()
}

/// (run, lane, laps) of the runs of `driver` in `result`.
fn runs_of(result: &RaceResult, driver: i64) -> Vec<(usize, usize, usize)> {
    let mut entries = result.entries.iter();
    let of = |e: &&slotpilot_store::ResultEntry| e.driver.as_ref().map(|d| d.id) == Some(driver);
    let entry = entries.find(of).unwrap();
    entry.runs.iter().map(|r| (r.run, r.lane, r.laps)).collect()
}

#[test]
fn the_finish_screen_of_a_group_names_the_track_record_it_beat() {
    let mut setup = two_groups();
    setup.session.set_track_record("a", Some(3_500));
    let named = |podium: Option<PodiumDto>| {
        let record = podium.unwrap().track_record?;
        Some((record.driver?.id, record.time_ms, record.previous_ms))
    };
    drive_run(&mut setup, 0, [4_000, 3_000]);
    let group = setup.session.snapshot().heat_podium;
    assert_eq!(named(group), Some((2, 3_000, 3_500)));
    // The overall result names it too.
    drive_run(&mut setup, 20_000, [3_000, 4_000]);
    let overall = setup.session.snapshot().podium;
    assert_eq!(named(overall), Some((2, 3_000, 3_500)));
}

#[test]
fn the_finish_screen_of_a_group_without_the_record_does_not_name_it() {
    let ids = [1, 2, 3, 4, 5, 6];
    let mut setup = taking_turns(2, 2, QualifyingStyle::Simultaneous, &ids);
    setup.session.set_track_record("a", Some(3_500));
    drive_run(&mut setup, 0, [4_000, 3_000]);
    // As fast, but the record is the first's.
    drive_run(&mut setup, 20_000, [3_000, 4_000]);
    let podium = setup.session.snapshot().heat_podium.unwrap();
    assert_eq!(podium.track_record, None);
}

#[test]
fn four_drivers_on_two_lanes_qualify_in_two_groups() {
    let mut setup = two_groups();
    // In setup the lanes show the first group.
    assert_eq!(groups(&setup), [[(0, 1), (1, 2)], [(0, 3), (1, 4)]]);
    assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(1), Some(2)]);
    let plan = plan_of(&setup);
    assert_eq!((plan.current_run, plan.shown_run), (None, None));
    assert!(plan.standings.is_empty());

    setup.session.take_announcements();
    drive_run(&mut setup, 0, [4_000, 3_000]);
    let group_over = |group, driver: i64| AnnouncementDto::QualifyingGroupOver {
        group,
        leader: entrant(driver).driver.into(),
    };
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&group_over(1, 2))
    );
    // The first group stays on show with its result.
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    assert_eq!(lane_drivers(&snapshot), [Some(1), Some(2)]);
    assert_eq!(laps_by_lane(&snapshot), [(1, 2), (0, 2)]);
    assert!(snapshot.qualifying.run.is_empty());
    let plan = plan_of(&setup);
    assert_eq!((plan.current_run, plan.shown_run), (Some(1), Some(0)));
    assert!(plan.runs[0].driven && !plan.runs[1].driven);

    setup.command_at(20_000, Command::Start).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(lane_drivers(&snapshot), [Some(3), Some(4)]);
    assert_eq!(laps_by_lane(&snapshot), [(0, 0), (1, 0)]);
    assert_eq!(snapshot.qualifying.run, [0, 1]);
    setup.pass(0, 22_000);
    setup.pass(1, 25_000);
    assert_eq!(
        overall(&setup),
        [
            (3, 1, Some(2_000)),
            (2, 2, Some(3_000)),
            (1, 2, Some(4_000)),
            (4, 1, Some(5_000)),
        ]
    );
    setup.pass(0, 25_000);
    setup.session.take_announcements();
    setup.pass(1, 30_000);
    let said = setup.session.take_announcements();
    assert!(said.contains(&group_over(2, 3)), "{said:?}");
    let winner = entrant(3).driver.into();
    assert!(said.contains(&AnnouncementDto::MeetingOver { winner }));

    // One result, in the order of the best laps.
    let (saved, _) = results(&mut setup);
    let [result] = &saved[..] else {
        panic!("{} results", saved.len())
    };
    assert_eq!(result.kind, ResultKind::Qualifying);
    assert_eq!(ids(result), [Some(3), Some(2), Some(1), Some(4)]);
    assert_eq!(result.entries[0].lane, Some(1));
    assert_eq!(result.entries[0].lap_times_s, [2.0, 3.0]);
    assert_eq!(runs_of(result, 3), [(2, 1, 2)]);
    assert_eq!(runs_of(result, 2), [(1, 2, 2)]);
    // The log tells the runs apart.
    let passes = |run| {
        let events = result.events.iter();
        events
            .filter(|e| e.kind == ResultEventKind::Pass && e.run == Some(run))
            .count()
    };
    assert_eq!((passes(1), passes(2)), (4, 4));
    assert!(result.events.iter().all(|event| event.run.is_some()));
    // It is the grid of the race after it, and the winner screen's order.
    let podium = setup.session.snapshot().podium.unwrap();
    let on_podium = podium.entries.iter();
    let on_podium: Vec<_> = on_podium.map(|e| e.driver.as_ref().map(|d| d.id)).collect();
    assert_eq!(on_podium, [Some(3), Some(2), Some(1), Some(4)]);
    setup.session.command(Command::BackToSetup).unwrap();
    setup
        .session
        .set_start_order(StartOrder::Qualifying)
        .unwrap();
    let order: Vec<_> = setup.session.start_order();
    let order: Vec<_> = order.iter().map(|entrant| entrant.driver.id).collect();
    assert_eq!(order, [3, 2, 1, 4]);
}

#[test]
fn nine_drivers_on_four_lanes_are_three_groups_of_three() {
    let everyone: Vec<i64> = (1..=9).collect();
    let mut setup = taking_turns(4, 1, QualifyingStyle::Simultaneous, &everyone);
    let sizes: Vec<_> = groups(&setup).iter().map(Vec::len).collect();
    assert_eq!(sizes, [3, 3, 3]);
    for (run, start) in [(0, 0), (1, 10_000), (2, 20_000)] {
        setup.command_at(start, Command::Start).unwrap();
        assert_eq!(plan_of(&setup).current_run, Some(run));
        for lane in 0..3 {
            let lap = 5_000 - 1_000 * run as u64 + 10 * lane as u64;
            setup.pass(lane, start + lap);
        }
    }
    let order: Vec<_> = overall(&setup).iter().map(|row| row.0).collect();
    assert_eq!(order, [7, 8, 9, 4, 5, 6, 1, 2, 3]);
    assert_eq!(results(&mut setup).0.len(), 1);
}

#[test]
fn everyone_on_every_lane_counts_with_the_best_lap_and_its_lane() {
    let mut setup = taking_turns(2, 2, QualifyingStyle::EveryLane, &[1, 2]);
    assert_eq!(groups(&setup), [[(0, 1), (1, 2)], [(0, 2), (1, 1)]]);
    drive_run(&mut setup, 0, [4_000, 3_000]);
    // Driver 1 is faster on lane 1.
    drive_run(&mut setup, 20_000, [3_500, 2_500]);
    assert_eq!(overall(&setup), [(1, 4, Some(2_500)), (2, 4, Some(3_000))]);
    let (saved, _) = results(&mut setup);
    let first = &saved[0].entries[0];
    assert_eq!((first.lane, first.best_lap_s), (Some(2), Some(2.5)));
    assert_eq!(first.lap_times_s, [4.0, 4.0, 2.5, 2.5]);
    assert_eq!(runs_of(&saved[0], 1), [(1, 1, 2), (2, 2, 2)]);
    assert_eq!(runs_of(&saved[0], 2), [(1, 2, 2), (2, 1, 2)]);
}

#[test]
fn everyone_on_every_lane_sits_out_as_in_a_race_in_heats() {
    let setup = taking_turns(2, 1, QualifyingStyle::EveryLane, &[1, 2, 3]);
    let groups = groups(&setup);
    assert_eq!(groups.len(), 3);
    for id in 1..=3 {
        let lanes = groups.iter().flatten().filter(|seat| seat.1 == id);
        let mut lanes: Vec<_> = lanes.map(|seat| seat.0).collect();
        lanes.sort_unstable();
        assert_eq!(lanes, [0, 1], "driver {id}");
    }
}

#[test]
fn one_after_another_the_whole_list_drives_on_the_lane() {
    let style = QualifyingStyle::OneAtATime { lane: 1 };
    let mut setup = taking_turns(2, 1, style, &[3, 1, 2]);
    assert_eq!(groups(&setup), [[(1, 3)], [(1, 1)], [(1, 2)]]);
    setup.session.take_announcements();
    for (start, lap) in [(0, 3_000), (10_000, 2_000), (20_000, 4_000)] {
        setup.command_at(start, Command::Start).unwrap();
        setup.pass(1, start + lap);
    }
    let said = setup.session.take_announcements();
    let runs: Vec<_> = said
        .iter()
        .filter_map(|event| match event {
            AnnouncementDto::QualifyingRunOver { lane, position } => Some((*lane, *position)),
            _ => None,
        })
        .collect();
    assert_eq!(runs, [(1, 1), (1, 1), (1, 3)]);
    let (saved, _) = results(&mut setup);
    assert_eq!(ids(&saved[0]), [Some(1), Some(3), Some(2)]);
}

#[test]
fn who_all_have_a_lane_keep_it_without_a_draw() {
    let mut setup = qualifying(QualifyingLength::Laps(1), QualifyingStyle::Simultaneous);
    assert!(setup.session.snapshot().qualifying.plan.is_none());
    assert_eq!(
        setup.session.draw_qualifying_order(),
        Err(SessionError::NotAllowed)
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 4_000);
    let (saved, _) = results(&mut setup);
    assert!(saved[0].entries.iter().all(|entry| entry.runs.is_empty()));
    assert!(saved[0].events.iter().all(|event| event.run.is_none()));
    // Nor is it in the journal.
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    assert!(journal.iter().all(|entry| !matches!(
        entry,
        JournalEntry::Begin {
            qualifying_draw: Some(_),
            ..
        }
    )));
}

#[test]
fn the_order_is_drawn_again_or_set_by_hand_and_takes_newcomers_in() {
    let mut setup = two_groups();
    let order = |setup: &Setup| -> Vec<i64> {
        let entrants = plan_of(setup).entrants.into_iter();
        entrants.map(|entrant| entrant.driver.id).collect()
    };
    let set = |setup: &mut Setup, order: &[i64]| setup.session.set_qualifying_order(order.into());
    // Two change places, and so their groups.
    set(&mut setup, &[1, 4, 3, 2]).unwrap();
    assert_eq!(groups(&setup), [[(0, 1), (1, 4)], [(0, 3), (1, 2)]]);
    for wrong in [&[1, 4, 3][..], &[1, 4, 3, 3], &[1, 4, 3, 9]] {
        assert_eq!(set(&mut setup, wrong), Err(SessionError::Invalid));
    }
    // Whoever comes or goes changes nothing for the others.
    let others = |setup: &Setup, new: i64| {
        let mut order = order(setup);
        order.retain(|&id| id != new);
        order
    };
    setup.session.add_entrants(vec![entrant(5)]).unwrap();
    assert_eq!(order(&setup).len(), 5);
    assert_eq!(others(&setup, 5), [1, 4, 3, 2]);
    setup.session.remove_entrant(4).unwrap();
    assert_eq!(others(&setup, 5), [1, 3, 2]);
    // Another draw is of the same drivers, and sooner or later another.
    let before = order(&setup);
    let drawn = (0..200).any(|_| {
        setup.session.draw_qualifying_order().unwrap();
        let mut now = order(&setup);
        let differs = now != before;
        now.sort_unstable();
        assert_eq!(now, [1, 2, 3, 5]);
        differs
    });
    assert!(drawn);
    // It is kept across a restart, and stands once the qualifying began.
    let kept = order(&setup);
    let choices = setup.session.setup_choices();
    let json = serde_json::to_string(&choices).unwrap();
    let mut again = two_groups();
    let entrants = [1, 2, 3, 5].map(entrant).into();
    let choices = serde_json::from_str(&json).unwrap();
    again.session.restore_choices(&choices, entrants).unwrap();
    assert_eq!(order(&again), kept);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.session.draw_qualifying_order(),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(order(&setup), kept);
}

#[test]
fn a_group_thrown_away_is_driven_again_and_the_others_stay() {
    let mut setup = two_groups();
    drive_run(&mut setup, 0, [4_000, 3_000]);
    // Nothing is under way that could be thrown away.
    assert_eq!(
        setup.command_at(10_000, Command::DiscardHeat),
        Err(SessionError::NotAllowed)
    );
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 22_000);
    setup
        .session
        .give_penalty(0, None, PenaltyDto::Laps { laps: 1 }, None)
        .unwrap();
    setup.session.take_announcements();
    setup.session.take_result_changes();
    setup.command_at(23_000, Command::DiscardHeat).unwrap();
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::HeatDiscarded { heat: 2 }]
    );
    let discarded = setup.session.take_result_changes();
    let [ResultChange::ForgetHeat { unsaved, .. }] = &discarded[..] else {
        panic!("{discarded:?}")
    };
    assert_eq!(unsaved.result.entries.len(), 2);
    assert_eq!(unsaved.laps.stints.len(), 1);
    // The group on show is still the second, with nothing driven.
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    assert_eq!(lane_drivers(&snapshot), [Some(3), Some(4)]);
    assert!(snapshot.penalties.is_empty());
    let laps: Vec<_> = overall(&setup).iter().map(|row| (row.0, row.1)).collect();
    assert_eq!(laps, [(2, 2), (1, 2), (3, 0), (4, 0)]);

    drive_run(&mut setup, 30_000, [5_000, 2_000]);
    let (saved, _) = results(&mut setup);
    assert_eq!(saved.len(), 1);
    assert_eq!(ids(&saved[0]), [Some(4), Some(2), Some(1), Some(3)]);
    assert!(saved[0].penalties.is_empty());
    let second = saved[0].events.iter().filter(|e| e.run == Some(2));
    let passes = second.filter(|e| e.kind == ResultEventKind::Pass);
    assert_eq!(passes.count(), 4);
}

#[test]
fn a_penalty_or_correction_for_an_earlier_group_counts_while_a_later_one_drives() {
    let mut setup = two_groups();
    drive_run(&mut setup, 0, [4_000, 3_000]);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 22_000);
    let session = &mut setup.session;
    // To driver 2 of the first group, and to driver 4 who drives now.
    session
        .give_penalty(1, Some(0), PenaltyDto::Disqualified {}, None)
        .unwrap();
    session
        .give_penalty(1, None, PenaltyDto::Laps { laps: 1 }, None)
        .unwrap();
    session
        .correct(
            0,
            Some(0),
            CorrectionDto::SetLapTime {
                lap: 1,
                time_ms: 2_500,
            },
        )
        .unwrap();
    assert_eq!(overall(&setup)[1], (1, 2, Some(2_500)));
    let last = plan_of(&setup).standings[3];
    assert!(last.disqualified && last.driver == 2);
    let penalties = setup.session.snapshot().penalties;
    let shown: Vec<_> = penalties.iter().map(|p| (p.heat, p.lane)).collect();
    assert_eq!(shown, [(Some(0), 1), (Some(1), 1)]);
    // Taken back by the numbers shown.
    let first = &penalties[0];
    setup.session.revoke_penalty(first.heat, first.id).unwrap();
    assert!(plan_of(&setup).standings.iter().all(|s| !s.disqualified));
    setup
        .session
        .give_penalty(1, Some(0), PenaltyDto::Disqualified {}, None)
        .unwrap();

    setup.pass(1, 25_000);
    setup.pass(0, 26_000);
    setup.pass(1, 30_000);
    let (saved, _) = results(&mut setup);
    let penalties = saved[0].penalties.iter().map(|penalty| {
        let driver = penalty.driver.as_ref().map(|driver| driver.id);
        (driver, penalty.run, penalty.lane)
    });
    assert_eq!(
        penalties.collect::<Vec<_>>(),
        [
            (Some(2), Some(1), Some(2)),
            (Some(4), Some(2), Some(2)),
            (Some(2), Some(1), Some(2)),
        ]
    );
    let correction = &saved[0].corrections[0];
    assert_eq!(correction.run, Some(1));
    assert_eq!(correction.driver.as_ref().map(|d| d.id), Some(1));
    // Once over, a penalty changes the grid with the result.
    setup
        .session
        .give_penalty(0, Some(1), PenaltyDto::Disqualified {}, None)
        .unwrap();
    let (saved, _) = results(&mut setup);
    assert_eq!(ids(&saved[0])[0], Some(1));
}

#[test]
fn teams_qualify_in_groups_as_drivers_do() {
    let mut setup = two_groups();
    let teams = (0..3).map(|lane| {
        let entry = team(lane);
        EntrantDto {
            driver: entry.driver.unwrap(),
            car: None,
            team: entry.team,
            drivers: entry.drivers,
        }
    });
    setup.session.set_entrants(teams.collect()).unwrap();
    let everyone: Vec<i64> = {
        let entrants = plan_of(&setup).entrants.into_iter();
        let mut ids: Vec<_> = entrants.map(|entrant| entrant.driver.id).collect();
        ids.sort_unstable();
        ids
    };
    setup.session.set_qualifying_order(everyone).unwrap();
    // Two on the lanes at first, then the third.
    assert_eq!(
        groups(&setup).iter().map(Vec::len).collect::<Vec<_>>(),
        [2, 1]
    );
    drive_run(&mut setup, 0, [4_000, 3_000]);
    let snapshot = setup.session.snapshot();
    assert_eq!(
        snapshot.track.lanes[1].team.as_ref().unwrap().name,
        "Team 1"
    );
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 22_000);
    setup.pass(0, 24_000);
    let (saved, _) = results(&mut setup);
    let names = saved[0].entries.iter().map(|entry| {
        let team = entry.team.as_ref().unwrap();
        (team.name.clone(), entry.drivers.len())
    });
    let expected = ["Team 2", "Team 1", "Team 0"].map(|name| (name.to_owned(), 2));
    assert_eq!(names.collect::<Vec<_>>(), expected);
}

/// What race control does and what drives past, one after the other.
#[derive(Debug, Clone, Copy)]
enum Step {
    Do(u64, Command),
    Pass(u64, usize),
    Disqualify(u64, usize, usize),
}

fn take(setup: &mut Setup, step: Step) {
    match step {
        Step::Do(at, command) => assert_eq!(setup.command_at(at, command), Ok(()), "{step:?}"),
        Step::Pass(at, lane) => setup.pass(lane, at),
        Step::Disqualify(at, run, lane) => {
            setup.at(at);
            setup
                .session
                .give_penalty(lane, Some(run), PenaltyDto::Disqualified {}, None)
                .unwrap();
        }
    }
}

#[test]
fn a_qualifying_by_turns_goes_on_after_a_crash_in_every_phase() {
    use Command::{DiscardHeat, EndRun, Pause, Resume, Start};
    use Step::{Disqualify, Do, Pass};
    let steps = [
        Do(1_000, Start),
        Pass(4_000, 1),
        Do(5_000, Pause),
        Do(6_000, Resume),
        Pass(7_500, 1),
        Do(9_000, EndRun),
        Disqualify(10_000, 0, 1),
        Do(20_000, Start),
        Pass(23_000, 1),
        Do(24_000, DiscardHeat),
        Do(30_000, Start),
        Pass(32_500, 1),
        Do(33_000, EndRun),
    ];
    let styles = [
        (QualifyingStyle::Simultaneous, 1),
        (QualifyingStyle::EveryLane, 1),
        (QualifyingStyle::OneAtATime { lane: 1 }, 1),
    ];
    for (style, _) in styles {
        for crashed in 1..=steps.len() {
            let what = format!("{style:?}, crashed after {:?}", steps[crashed - 1]);
            let begin = || taking_turns(2, 3, style, &[4, 2, 3, 1]);
            let mut setup = begin();
            for step in &steps[..crashed] {
                take(&mut setup, *step);
            }
            if setup.session.is_over() {
                // Nothing to go on with.
                continue;
            }
            let mut journal = Vec::new();
            journal_of(&mut setup, &mut journal);
            let journal: Vec<JournalEntry> =
                serde_json::from_str(&serde_json::to_string(&journal).unwrap()).unwrap();
            // The service that takes over had another order in setup.
            let mut again = begin();
            again
                .session
                .set_qualifying_order(vec![1, 2, 3, 4])
                .unwrap();
            let clock = Some(setup.session.now().as_millis());
            again.session.offer_recovery(journal, clock);
            again.session.recover().unwrap();
            assert_eq!(plan_of(&again), plan_of(&setup), "{what}");
            let (now, before) = (again.session.snapshot(), setup.session.snapshot());
            assert_eq!(lane_drivers(&now), lane_drivers(&before), "{what}");
            assert_eq!(laps_by_lane(&now), laps_by_lane(&before), "{what}");
            assert_eq!(now.penalties, before.penalties, "{what}");
            let result = |setup: &Setup| {
                let (_, result) = setup.session.run_result().unwrap();
                let of_drivers = result.events.into_iter().filter(|e| e.lane.is_some());
                let passes = of_drivers.filter(|e| e.kind == ResultEventKind::Pass);
                (result.entries, result.penalties, passes.collect::<Vec<_>>())
            };
            assert_eq!(result(&again), result(&setup), "{what}");
        }
    }
}

#[test]
fn a_chaos_button_and_a_false_start_say_who_drives_on_the_lane() {
    // Drivers 1 and 2 have lanes 0 and 1; both drive on lane 0.
    let mut profile = race_profile("r", RaceMode::Laps(5));
    profile.start_lights = Some(StartLightSettings {
        qualifying: Some(StartMode::F1),
        ..lights(FalseStart::Report)
    });
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    let green = |setup: &mut Setup, from: u64| {
        (from..from + 15_000)
            .step_by(100)
            .find(|&at| {
                tick_at(setup, at);
                setup.session.snapshot().state == RaceStatus::Running
            })
            .unwrap()
    };
    let called = |setup: &mut Setup, at| {
        setup.session.take_announcements();
        chaos(setup, 0, at);
        let said = setup.session.take_announcements().into_iter();
        said.filter_map(|event| match event {
            AnnouncementDto::ChaosCalled { lane, rows, .. } => Some((lane, rows)),
            _ => None,
        })
        .collect::<Vec<_>>()
    };
    setup.command_at(0, Command::Start).unwrap();
    let at = green(&mut setup, 0);
    assert_eq!(called(&mut setup, at + 1_000), [(Some(0), vec![])]);
    setup.command_at(at + 2_000, Command::EndRun).unwrap();
    let start = at + 30_000;
    setup.command_at(start, Command::Start).unwrap();
    tick_at(&mut setup, start + 1_500);
    setup.pass(0, start + 1_600);
    let lights = shown_lights(&setup).unwrap();
    assert_eq!(
        (lights.false_starts, lights.false_start_rows),
        (vec![0], vec![1])
    );
    let at = green(&mut setup, start + 1_700);
    assert_eq!(called(&mut setup, at + 1_000), [(Some(0), vec![1])]);
}

/// A journal of 0.3.0 knows neither the places nor a draw: those on the
/// lanes drive on, also where more drivers were chosen for a race in heats.
#[test]
fn a_qualifying_of_an_older_journal_goes_on_with_those_on_the_lanes() {
    let mut setup = qualifying(QualifyingLength::Laps(3), QualifyingStyle::Simultaneous);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 4_000);
    let mut journal = Vec::new();
    journal_of(&mut setup, &mut journal);
    let JournalEntry::Begin {
        entrants, places, ..
    } = &mut journal[0]
    else {
        panic!("{:?}", journal[0]);
    };
    *places = None;
    *entrants = [7, 8, 9].map(entrant).to_vec();
    let text = serde_json::to_string(&journal).unwrap();
    assert!(!text.contains("qualifying_draw"), "{text}");

    let mut again = qualifying(QualifyingLength::Laps(3), QualifyingStyle::Simultaneous);
    again
        .session
        .offer_recovery(serde_json::from_str(&text).unwrap(), Some(5_000));
    again.session.recover().unwrap();
    let (now, before) = (again.session.snapshot(), setup.session.snapshot());
    assert!(now.qualifying.plan.is_none());
    assert_eq!(lane_drivers(&now), lane_drivers(&before));
    assert_eq!(laps_by_lane(&now), laps_by_lane(&before));
}

/// The saved result of the qualifying of `setup`, over by now, and its
/// replay on a track of `lanes` lanes.
fn replay_of(setup: &mut Setup, lanes: usize) -> (RaceResult, crate::replay::Replay) {
    let result = results(setup).0.remove(0);
    (result.clone(), super::replay_of(result, lanes))
}

/// What the views show of a qualifying by turns: the runs with who drove
/// them, the standings over all, and those of the run on show.
type Shown = (
    Vec<crate::protocol::QualifyingRunDto>,
    (Option<usize>, Option<usize>),
    Vec<crate::protocol::QualifyingStandingDto>,
    Vec<(usize, usize, Option<u64>)>,
);

fn shown(snapshot: &Snapshot) -> Shown {
    let mut plan = snapshot.qualifying.plan.clone().unwrap();
    for run in &mut plan.runs {
        run.seats.sort_by_key(|seat| seat.lane);
    }
    let rows = snapshot.standings.iter();
    (
        plan.runs,
        (plan.current_run, plan.shown_run),
        plan.standings,
        rows.map(|s| (s.lane, s.laps, s.best_lap_ms)).collect(),
    )
}

/// The replay of a qualifying by turns shows one run after the other with
/// the standings over all, as they were live.
#[test]
fn the_replay_shows_the_runs_as_they_were_driven() {
    let styles = [
        QualifyingStyle::Simultaneous,
        QualifyingStyle::EveryLane,
        QualifyingStyle::OneAtATime { lane: 1 },
    ];
    for style in styles {
        let mut setup = taking_turns(2, 2, style, &[1, 2, 3]);
        setup.session.take_announcements();
        let mut live = Vec::new();
        let mut said = Vec::new();
        for run in 0_u64.. {
            let start = 1_000 + run * 40_000;
            if run == 1 {
                // Thrown away: the replay knows nothing of it.
                setup.command_at(start - 20_000, Command::Start).unwrap();
                setup.pass(1, start - 18_000);
                setup
                    .command_at(start - 15_000, Command::DiscardHeat)
                    .unwrap();
                setup.session.take_announcements();
            }
            drive_run(&mut setup, start, [4_000 - 100 * run, 3_000 + 50 * run]);
            let end = start + 19_000;
            if run == 0 {
                setup.at(end);
                let laps = PenaltyDto::Laps { laps: 1 };
                let given = setup.session.give_penalty(1, Some(0), laps, None);
                given.unwrap();
            }
            if setup.session.snapshot().state == RaceStatus::Running {
                setup.command_at(end, Command::EndRun).unwrap();
            }
            live.push(setup.session.snapshot());
            said.extend(setup.session.take_announcements());
            if setup.session.is_over() {
                break;
            }
        }
        let (result, replay) = replay_of(&mut setup, 2);
        let starts = replay.part_starts();
        assert_eq!(starts.len(), live.len(), "{style:?}");
        for (run, live) in live.iter().enumerate() {
            let next = starts.get(run + 1);
            let at = next.map_or(replay.length_ms(), |start| start - 1);
            let replayed = replay.snapshot(at);
            assert_eq!(replayed.state, live.state, "{style:?}, run {run}");
            assert_eq!(shown(&replayed), shown(live), "{style:?}, run {run}");
            assert_eq!(lane_drivers(&replayed), lane_drivers(live), "{style:?}");
            let podium = |snapshot: &Snapshot| {
                let podium = snapshot.podium.as_ref().or(snapshot.heat_podium.as_ref());
                let entries = podium.unwrap().entries.iter();
                entries
                    .map(|e| (e.position, e.lane, e.driver.as_ref().map(|d| d.id), e.laps))
                    .collect::<Vec<_>>()
            };
            assert_eq!(podium(&replayed), podium(live), "{style:?}, run {run}");
            // In the middle of the run.
            let during = replay.snapshot(starts[run] + 3_500);
            assert_eq!(during.state, RaceStatus::Running);
            let plan = during.qualifying.plan.unwrap();
            assert_eq!((plan.current_run, plan.shown_run), (Some(run), Some(run)));
            assert!(!during.qualifying.run.is_empty());
        }
        let over = |said: &[AnnouncementDto]| -> Vec<String> {
            let of_runs = said.iter().filter(|event| {
                matches!(
                    event,
                    AnnouncementDto::QualifyingGroupOver { .. }
                        | AnnouncementDto::QualifyingRunOver { .. }
                        | AnnouncementDto::MeetingOver { .. }
                        | AnnouncementDto::RaceOver { .. }
                )
            });
            of_runs
                .map(|event| serde_json::to_string(event).unwrap())
                .collect()
        };
        assert_eq!(over(&replay.cues(0, replay.length_ms())), over(&said));
        let entries = result.entries.iter();
        let order: Vec<_> = entries.map(|e| e.driver.as_ref().unwrap().id).collect();
        let last = replay.snapshot(replay.length_ms());
        let plan = last.qualifying.plan.unwrap();
        let shown: Vec<_> = plan.standings.iter().map(|s| s.driver).collect();
        assert_eq!(shown, order);
    }
}

/// Drivers 1 to 3 or 4 in groups on two lanes, driver 1 having started too
/// early on lane 0.
fn after_a_false_start(ids: &[i64]) -> Setup {
    let mut setup = taking_turns(2, 2, QualifyingStyle::Simultaneous, ids);
    let mut profile = setup.session.profile().clone();
    profile.start_lights = Some(lights(FalseStart::Abort));
    profile.penalties.false_start = Some(Penalty::Laps(1));
    let tracks = vec![real_track(2)];
    setup.session.set_profiles(tracks, vec![profile]).unwrap();
    setup.session.hold = || 0.0;
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 1_000);
    setup.at(3_000);
    setup
}

/// The penalties once the next start was given.
fn penalties_after_the_start(mut setup: Setup) -> usize {
    setup.command_at(10_000, Command::Start).unwrap();
    tick_at(&mut setup, 14_300);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    setup.session.snapshot().penalties.len()
}

#[test]
fn a_false_start_costs_nobody_put_on_the_lane_since() {
    let setup = after_a_false_start(&[1, 2, 3, 4]);
    assert_eq!(penalties_after_the_start(setup), 1);
    // Another driver there.
    let mut setup = after_a_false_start(&[1, 2, 3, 4]);
    let other = Some(entrant(9));
    setup.session.assign_lane(0, other, None).unwrap();
    assert_eq!(penalties_after_the_start(setup), 0);
    // They no longer take turns, and driver 1 has another lane or none.
    let mut setup = after_a_false_start(&[1, 2, 3]);
    setup.session.remove_entrant(1).unwrap();
    assert_eq!(penalties_after_the_start(setup), 0);
}

#[test]
fn a_false_start_before_the_next_group_costs_its_driver_after_a_crash() {
    for style in [QualifyingStyle::Simultaneous, QualifyingStyle::EveryLane] {
        let build = || {
            let mut setup = taking_turns(2, 2, style, &[1, 2, 3, 4]);
            let mut profile = setup.session.profile().clone();
            profile.start_lights = Some(lights(FalseStart::Abort));
            profile.penalties.false_start = Some(Penalty::Laps(1));
            let tracks = vec![real_track(2)];
            setup.session.set_profiles(tracks, vec![profile]).unwrap();
            setup.session.hold = || 0.0;
            setup
        };
        let mut setup = build();
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_300);
        setup.command_at(6_000, Command::EndRun).unwrap();
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(1, 11_000);
        let mut journal = Vec::new();
        journal_of(&mut setup, &mut journal);
        let mut after = build();
        after.at(12_000);
        after.session.offer_recovery(journal, Some(12_000));
        after.session.recover().unwrap();
        let given = [setup, after].map(|mut setup| {
            setup.command_at(20_000, Command::Start).unwrap();
            tick_at(&mut setup, 24_300);
            let snapshot = setup.session.snapshot();
            assert_eq!(snapshot.state, RaceStatus::Running);
            let penalties = snapshot.penalties.iter();
            let lanes: Vec<_> = penalties.map(|p| (p.heat, p.lane)).collect();
            assert_eq!(lanes.len(), 1, "{style:?}");
            (lanes, lane_drivers(&snapshot))
        });
        assert_eq!(given[0], given[1], "{style:?}");
    }
}

#[test]
fn a_track_record_goes_with_the_group_it_was_driven_in() {
    let mut setup = two_groups();
    setup.session.set_track_record("a", Some(3_000));
    drive_run(&mut setup, 0, [2_900, 4_000]);
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 22_000);
    setup.command_at(22_100, Command::DiscardHeat).unwrap();
    // Driven again slower than the first group's record.
    drive_run(&mut setup, 30_000, [2_950, 4_000]);
    let podium = setup.session.snapshot().podium.unwrap();
    let record = podium.track_record.unwrap();
    assert_eq!((record.time_ms, record.previous_ms), (2_900, 3_000));
    assert_eq!(record.driver.map(|d| d.id), Some(1));
}

#[test]
fn a_race_or_tournament_starts_from_a_qualifying_by_turns_of_every_style() {
    for style in [
        QualifyingStyle::Simultaneous,
        QualifyingStyle::EveryLane,
        QualifyingStyle::OneAtATime { lane: 0 },
    ] {
        let mut setup = taking_turns(2, 1, style, &[1, 2, 3, 4]);
        let mut profile = setup.session.profile().clone();
        profile.pursuit = Some(slotpilot_core::PursuitRules {
            order: slotpilot_core::PursuitOrder::Pursuit,
            max_gap: Duration::from_secs(30),
        });
        let mut bracket = race_profile("bracket", RaceMode::Laps(10));
        bracket.meeting = Some(MeetingFormat::Bracket);
        let tracks = vec![real_track(2)];
        setup
            .session
            .set_profiles(tracks, vec![profile, bracket])
            .unwrap();
        // The higher the number, the faster the driver.
        let mut at = 0;
        while setup.session.snapshot().state != RaceStatus::Over {
            setup.command_at(at, Command::Start).unwrap();
            let mut seats: Vec<_> = lane_drivers(&setup.session.snapshot())
                .into_iter()
                .enumerate()
                .filter_map(|(lane, id)| Some((5_000 - 200 * u64::try_from(id?).unwrap(), lane)))
                .collect();
            seats.sort_unstable();
            for (time, lane) in seats {
                setup.pass(lane, at + time);
            }
            at += 20_000;
            assert!(at < 400_000, "{style:?} does not end");
        }
        // Driver 4 broke a rule in a run long over.
        let runs = plan_of(&setup).runs;
        let seat = |run: &crate::protocol::QualifyingRunDto| {
            run.seats.iter().find(|s| s.driver == 4).map(|s| s.lane)
        };
        let (run, lane) = (runs.iter().enumerate())
            .find_map(|(run, of)| Some((run, seat(of)?)))
            .unwrap();
        setup
            .session
            .give_penalty(lane, Some(run), PenaltyDto::Disqualified {}, None)
            .unwrap();
        setup.command_at(at, Command::BackToSetup).unwrap();

        setup.session.select_kind(SessionKind::Race).unwrap();
        setup.session.set_lane_entries(vec![driver(1), driver(2)]);
        let gaps = setup.session.pursuit_preview();
        let gaps: Vec<_> = gaps.iter().map(|g| (g.best_ms, g.gap_ms)).collect();
        assert_eq!(gaps, [(Some(4_600), 2_000), (Some(4_400), 0)], "{style:?}");

        setup.session.select_race("bracket").unwrap();
        let entrants = [1, 2, 3, 4].map(entrant).to_vec();
        setup.session.set_entrants(entrants).unwrap();
        setup
            .session
            .set_start_order(StartOrder::Qualifying)
            .unwrap();
        assert_eq!(start_order(&setup), [3, 2, 1, 4], "{style:?}");
    }
}
