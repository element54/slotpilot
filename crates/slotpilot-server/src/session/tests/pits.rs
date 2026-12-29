//! Tests of fuel, refuel points, pit stops, tires and rain.

use super::*;

#[test]
fn practice_uses_fuel_too_and_refuels_at_a_stop() {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    let percent = |setup: &Setup| {
        let snapshot = setup.session.snapshot();
        let standing = snapshot.standings.iter().find(|s| s.lane == 0);
        standing.and_then(|s| s.fuel).map(|fuel| fuel.percent)
    };
    assert_eq!(percent(&setup), Some(100));
    setup.pass(0, 4_000);
    setup.leave(0, 4_010);
    setup.pass(0, 8_000);
    assert_eq!(percent(&setup), Some(10));
    let events = setup.session.take_announcements();
    assert!(events.contains(&AnnouncementDto::FuelLow {
        lane: 0,
        percent: 10
    }));
    // 1 s of delay, then 2 s at 10 % a second.
    setup.leave(0, 11_000);
    assert_eq!(percent(&setup), Some(30));
    setup.at(15_000);
    assert_eq!(percent(&setup), Some(30));
    // Qualifying stays without fuel.
    setup.command_at(16_000, Command::Discard).unwrap();
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(17_000, Command::Start).unwrap();
    assert_eq!(percent(&setup), None);
}

#[test]
fn a_race_with_fuel_shows_the_tanks_and_announces_an_empty_one() {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
    assert!(setup.session.snapshot().fuel);
    setup.command_at(0, Command::Start).unwrap();
    let tank = |setup: &Setup, lane: usize| {
        let snapshot = setup.session.snapshot();
        snapshot
            .standings
            .iter()
            .find(|s| s.lane == lane)
            .and_then(|s| s.fuel)
    };
    assert_eq!(tank(&setup, 0).map(|f| f.percent), Some(100));
    // 45 % a lap: three laps on a full tank, the last empties it.
    assert_eq!(tank(&setup, 0).map(|f| f.laps_left), Some(3));
    for at in [4_000, 8_000, 12_000] {
        setup.pass(0, at);
        setup.leave(0, at + 10);
    }
    let fuel = tank(&setup, 0).unwrap();
    assert!(fuel.empty);
    assert_eq!(fuel.percent, 0);
    assert_eq!(fuel.laps_left, 0);
    let events = setup.session.take_announcements();
    assert!(events.contains(&AnnouncementDto::FuelLow {
        lane: 0,
        percent: 10
    }));
    assert!(events.contains(&AnnouncementDto::FuelEmpty { lane: 0 }));
    // The fourth lap was driven on an empty tank and does not count;
    // the car stays on the sensor and refuels.
    setup.pass(0, 16_000);
    assert_eq!(setup.laps()[0], (0, 3));
    setup.at(18_000);
    let fuel = tank(&setup, 0).unwrap();
    assert!(fuel.refuelling);
    assert_eq!(fuel.percent, 10);
}

#[test]
fn between_heats_the_next_drivers_see_the_fuel_they_start_with() {
    let mut setup = thirsty_heats();
    setup.command_at(0, Command::Start).unwrap();
    let first = plan(&setup.session.snapshot())[0].clone();
    assert!(
        planned_fuel(&setup.session.snapshot())
            .iter()
            .all(|(_, fuel)| fuel.is_none())
    );
    both_lap(&mut setup, 0, 3);
    setup.command_at(15_000, Command::EndRun).unwrap();
    let snapshot = setup.session.snapshot();
    // The last heat's result is on show, without tanks as ever.
    assert_eq!(percents(&snapshot), [(0, None), (1, None)]);
    let expected: Vec<(usize, i64, u8)> = plan(&snapshot)[1]
        .iter()
        .map(|&(lane, driver)| {
            let drove = first.iter().any(|&(_, d)| d == driver);
            (lane, driver, if drove { 40 } else { 100 })
        })
        .collect();
    assert!(expected.iter().any(|&(_, _, fuel)| fuel == 40));
    assert!(expected.iter().any(|&(_, _, fuel)| fuel == 100));
    let in_plan: Vec<_> = expected.iter().map(|&(_, d, f)| (d, Some(f))).collect();
    assert_eq!(planned_fuel(&snapshot), in_plan);
    let mut on_lanes: Vec<_> = expected.iter().map(|&(l, _, f)| (l, Some(f))).collect();
    on_lanes.sort_unstable();

    // From the start signal on, and again once the heat was discarded.
    setup.command_at(20_000, Command::Start).unwrap();
    assert_eq!(percents(&setup.session.snapshot()), on_lanes);
    both_lap(&mut setup, 20_000, 1);
    setup.command_at(30_000, Command::DiscardHeat).unwrap();
    assert_eq!(percents(&setup.session.snapshot()), on_lanes);
    assert_eq!(planned_fuel(&setup.session.snapshot()), in_plan);
    setup.command_at(40_000, Command::Start).unwrap();
    assert_eq!(percents(&setup.session.snapshot()), on_lanes);
}

#[test]
fn each_heat_keeps_the_levels_its_drivers_had_from_the_fuel_carried() {
    let mut setup = thirsty_heats();
    setup.command_at(0, Command::Start).unwrap();
    both_lap(&mut setup, 0, 3);
    setup.command_at(15_000, Command::EndRun).unwrap();
    let (saved, _) = results(&mut setup);
    let first = &saved[0];
    assert_eq!(first.kind, ResultKind::Heat);
    assert_eq!(
        first
            .gauges
            .as_ref()
            .and_then(|g| g.fuel.as_ref())
            .map(|f| f.per_lap),
        Some(20.0)
    );
    for entry in &first.entries {
        let levels = entry.levels.as_ref().unwrap();
        assert_eq!(levels.start.fuel, Some(100.0));
        let fuel: Vec<_> = levels.laps.iter().map(|lap| lap.fuel).collect();
        assert_eq!(fuel, [Some(80.0), Some(60.0), Some(40.0)]);
    }
    let drove: Vec<i64> = first
        .entries
        .iter()
        .filter_map(|e| e.driver.as_ref().map(|d| d.id))
        .collect();
    setup.command_at(20_000, Command::Start).unwrap();
    both_lap(&mut setup, 20_000, 1);
    setup.command_at(30_000, Command::EndRun).unwrap();
    let (saved, _) = results(&mut setup);
    let second = saved.iter().find(|r| r.kind == ResultKind::Heat).unwrap();
    for entry in &second.entries {
        let carried = drove.contains(&entry.driver.as_ref().unwrap().id);
        let levels = entry.levels.as_ref().unwrap();
        let start = if carried { 40.0 } else { 100.0 };
        assert_eq!(levels.start.fuel, Some(start));
        assert_eq!(levels.laps[0].fuel, Some(start - 20.0));
    }
    // The overall result has none.
    if let Some(overall) = saved.iter().find(|r| r.kind == ResultKind::Meeting) {
        assert_eq!(overall.gauges, None);
        assert!(overall.entries.iter().all(|e| e.levels.is_none()));
    }
}

#[test]
fn the_lights_call_up_the_next_heat_with_its_fuel() {
    let mut setup = thirsty_heats();
    setup.session.race_profile.start_lights = Some(lights(FalseStart::Report));
    setup.session.hold = || 0.0;
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 20_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    both_lap(&mut setup, 20_000, 3);
    setup.command_at(40_000, Command::EndRun).unwrap();
    setup.command_at(41_000, Command::Start).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    let shown = percents(&snapshot);
    assert!(shown.iter().any(|(_, fuel)| *fuel == Some(40)), "{shown:?}");
    tick_at(&mut setup, 60_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(percents(&snapshot), shown);
}

#[test]
fn a_car_standing_over_the_start_of_a_heat_did_not_refuel() {
    let mut setup = thirsty_heats();
    setup.command_at(0, Command::Start).unwrap();
    both_lap(&mut setup, 0, 3);
    // Both cars stop on the sensor and are moved only after the next
    // start, by then with another driver's tank.
    for lane in [0, 1] {
        setup.pass(lane, 16_000);
    }
    setup.command_at(16_100, Command::EndRun).unwrap();
    setup.command_at(20_000, Command::Start).unwrap();
    for lane in [0, 1] {
        setup.leave(lane, 20_500);
    }
    setup.command_at(30_000, Command::EndRun).unwrap();
    let (saved, _) = results(&mut setup);
    let refuelled = saved
        .iter()
        .flat_map(|result| &result.events)
        .filter(|event| event.kind == ResultEventKind::Refuel)
        .count();
    assert_eq!(refuelled, 0);
}

#[test]
fn the_snapshot_tells_where_each_lane_refuels() {
    let setup = Setup::with(vec![refuel_track()], vec![fuel_profile()]);
    let lanes = setup.session.snapshot().track.lanes;
    assert_eq!(lanes[0].refuel, RefuelDto::Zone);
    assert_eq!(lanes[1].refuel, RefuelDto::None);
    let setup = Setup::new(RaceMode::Laps(1));
    let lanes = setup.session.snapshot().track.lanes;
    assert_eq!(lanes[0].refuel, RefuelDto::StartFinish);
}

#[test]
fn a_car_refuels_at_its_refuel_point_and_the_log_says_where() {
    let mut setup = Setup::with(vec![refuel_track()], vec![fuel_profile()]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000); // 55 % left
    setup.at(7_000);
    assert_eq!(setup.tank(0).percent, 55);
    setup.leave(0, 7_000);
    setup.refuel_enter(0, 8_000);
    setup.at(10_000);
    assert!(setup.tank(0).refuelling);
    assert_eq!(setup.tank(0).percent, 65);
    setup.refuel_exit(0, 11_000);
    assert_eq!(setup.tank(0).percent, 75);
    // Lane 2 refuels nowhere, not even on start/finish.
    setup.pass(1, 4_000);
    setup.at(9_000);
    assert_eq!(setup.tank(1).percent, 55);
    let (_, result) = setup.session.run_result().unwrap();
    let refuelling: Vec<_> = result
        .events
        .iter()
        .filter(|e| {
            matches!(
                e.kind,
                ResultEventKind::Refuel
                    | ResultEventKind::RefuelEnter
                    | ResultEventKind::RefuelExit
            )
        })
        .map(|e| (e.kind, e.lane, e.place))
        .collect();
    let zone = Some(slotpilot_store::RefuelPlace::Zone);
    assert_eq!(
        refuelling,
        [
            (ResultEventKind::RefuelEnter, Some(1), zone),
            (ResultEventKind::Refuel, Some(1), zone),
            (ResultEventKind::RefuelExit, Some(1), zone),
        ]
    );
}

#[test]
fn a_stop_at_start_finish_says_so_in_the_log() {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.leave(0, 7_000);
    // Ignored: the lane refuels at start/finish.
    setup.refuel_enter(0, 8_000);
    setup.at(12_000);
    let (_, result) = setup.session.run_result().unwrap();
    let places: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.place.is_some())
        .map(|e| (e.kind, e.place))
        .collect();
    let start_finish = Some(slotpilot_store::RefuelPlace::StartFinish);
    assert_eq!(
        places,
        [
            (ResultEventKind::PitStop, start_finish),
            (ResultEventKind::Refuel, start_finish)
        ]
    );
}

#[test]
fn an_interrupted_race_keeps_a_car_at_its_refuel_point() {
    let mut before = Setup::with(vec![refuel_track()], vec![fuel_profile()]);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 4_000);
    before.leave(0, 4_010);
    before.refuel_enter(0, 5_000);
    before.at(8_000);
    assert_eq!(before.tank(0).percent, 75);
    journal_of(&mut before, &mut journal);
    assert!(journal.iter().any(|entry| matches!(
        entry,
        JournalEntry::RefuelEnter {
            lane: 0,
            at_ms: 5_000,
            ..
        }
    )));

    let mut after = Setup::with(vec![refuel_track()], vec![fuel_profile()]);
    after.session.offer_recovery(journal, Some(8_000));
    after.session.recover().unwrap();
    assert_eq!(after.tank(0).percent, 75);
    after.command_at(500, Command::Resume).unwrap();
    after.at(2_500);
    assert_eq!(after.tank(0).percent, 85);
    after.refuel_exit(0, 3_000);
    after.at(9_000);
    assert_eq!(after.tank(0).percent, 90);
}

fn pit_profile(pit_stops: slotpilot_store::PitStopSettings) -> RaceProfile {
    let mut profile = fuel_profile();
    profile.rules.mode = RaceMode::Laps(4);
    profile.pit_stops = pit_stops;
    profile
}

fn pit_stops(setup: &Setup, lane: usize) -> (usize, Option<usize>) {
    let snapshot = setup.session.snapshot();
    let standing = snapshot.standings.iter().find(|s| s.lane == lane).unwrap();
    (standing.pit_stops, standing.pit_stops_open)
}

#[test]
fn a_long_enough_stand_at_the_refuel_point_is_a_pit_stop() {
    let mut setup = Setup::with(
        vec![track_profile("a", 2)],
        vec![pit_profile(Default::default())],
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    // Driving through: no stop.
    setup.leave(0, 4_010);
    setup.take_result_changes_and_announcements();
    setup.pass(0, 8_000);
    setup.leave(0, 10_500);
    assert_eq!(pit_stops(&setup, 0), (1, None));
    assert_eq!(pit_stops(&setup, 1), (0, None));
    let announced: Vec<_> = setup
        .session
        .take_announcements()
        .into_iter()
        .filter(|a| matches!(a, AnnouncementDto::PitStop { .. }))
        .collect();
    assert_eq!(
        announced,
        [AnnouncementDto::PitStop {
            lane: 0,
            stood_ms: 2_500
        }]
    );
    let (_, result) = setup.session.run_result().unwrap();
    let stop = result
        .events
        .iter()
        .find(|e| e.kind == ResultEventKind::PitStop)
        .unwrap();
    assert_eq!((stop.lap, stop.at_s, stop.duration_s), (2, 8.0, Some(2.5)));
    let entry = &result.entries[0];
    assert_eq!(
        entry.pit_stops,
        [slotpilot_store::ResultPitStop {
            lap: 2,
            at_s: 8.0,
            stood_s: 2.5
        }]
    );
}

#[test]
fn back_in_setup_no_pit_stops_show() {
    let leave: [fn(&mut Setup); 3] = [
        |setup| setup.command_at(11_000, Command::Discard).unwrap(),
        |setup| setup.command_at(11_000, Command::Restart).unwrap(),
        |setup| {
            setup.command_at(11_000, Command::End).unwrap();
            setup.command_at(12_000, Command::BackToSetup).unwrap();
        },
    ];
    for leave in leave {
        let mut setup = Setup::with(
            vec![track_profile("a", 2)],
            vec![pit_profile(Default::default())],
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.leave(0, 4_010);
        setup.pass(0, 8_000);
        setup.leave(0, 10_500);
        assert_eq!(pit_stops(&setup, 0), (1, None));
        leave(&mut setup);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert_eq!(pit_stops(&setup, 0), (0, None));
    }
}

#[test]
fn a_pit_stop_counts_from_entry_to_exit_of_a_refuel_zone() {
    let mut setup = Setup::with(vec![refuel_track()], vec![pit_profile(Default::default())]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.leave(0, 4_010);
    setup.refuel_enter(0, 5_000);
    // A pass inside the zone does not end the stop.
    setup.pass(0, 6_000);
    setup.leave(0, 6_010);
    setup.refuel_exit(0, 8_000);
    let (_, result) = setup.session.run_result().unwrap();
    assert_eq!(result.entries[0].pit_stops[0].stood_s, 3.0);
    assert_eq!(pit_stops(&setup, 0), (1, None));
    // Lane 2 refuels nowhere: its stops are over start/finish.
    setup.pass(1, 4_500);
    setup.pass(1, 9_000);
    setup.leave(1, 11_000);
    assert_eq!(pit_stops(&setup, 1), (1, None));
}

#[test]
fn practice_counts_pit_stops_too_but_a_pause_ends_a_stand() {
    let mut setup = Setup::with(
        vec![track_profile("a", 2)],
        vec![pit_profile(Default::default())],
    );
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.leave(0, 6_000);
    assert_eq!(pit_stops(&setup, 0), (1, None));
    setup.pass(0, 8_000);
    setup.command_at(8_500, Command::Pause).unwrap();
    setup.command_at(9_000, Command::Resume).unwrap();
    setup.leave(0, 11_000);
    assert_eq!(pit_stops(&setup, 0), (1, None));
}

#[test]
fn the_last_pit_stop_allowed_ends_the_refuelling() {
    let mut setup = Setup::with(
        vec![track_profile("a", 2)],
        vec![pit_profile(slotpilot_store::PitStopSettings {
            max: Some(slotpilot_store::PitLimit {
                stops: 1,
                then: slotpilot_store::PitExcess::NoRefuel,
            }),
            ..Default::default()
        })],
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000); // 55 %
    setup.leave(0, 7_000); // 1 s of delay, 2 s of fuel: 75 %
    let fuel = |setup: &Setup| setup.session.snapshot().standings[0].fuel.unwrap().percent;
    assert_eq!(fuel(&setup), 75);
    setup.pass(0, 8_000); // 30 %
    setup.at(12_000);
    assert_eq!(fuel(&setup), 30);
    setup.leave(0, 12_000);
    assert_eq!(pit_stops(&setup, 0), (2, None));
    assert!(setup.session.snapshot().penalties.is_empty());
}

#[test]
fn a_pit_stop_beyond_the_limit_may_cost_a_penalty() {
    let mut setup = Setup::with(
        vec![track_profile("a", 2)],
        vec![pit_profile(slotpilot_store::PitStopSettings {
            max: Some(slotpilot_store::PitLimit {
                stops: 1,
                then: slotpilot_store::PitExcess::Penalty(Penalty::Time(Duration::from_secs(5))),
            }),
            ..Default::default()
        })],
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.leave(0, 6_000);
    assert!(setup.session.snapshot().penalties.is_empty());
    setup.pass(0, 8_000);
    setup.leave(0, 10_000);
    let penalties = setup.session.snapshot().penalties;
    assert_eq!(penalties.len(), 1);
    assert_eq!(penalties[0].lane, 0);
    assert_eq!(penalties[0].source, PenaltySource::PitStops);
}

fn mandatory_stops() -> RaceProfile {
    let mut profile = race_profile("pits", RaceMode::Laps(4));
    profile.pit_stops = slotpilot_store::PitStopSettings {
        min: Some(slotpilot_store::PitMinimum {
            stops: 2,
            penalty: Penalty::Time(Duration::from_secs(10)),
        }),
        ..Default::default()
    };
    profile
}

/// Lane 1 makes one pit stop and finishes four laps; lane 2 makes none
/// and is still driving.
fn drive_with_mandatory_stops(setup: &mut Setup) {
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 2_500);
    setup.leave(1, 2_510);
    for (index, at) in [3_000, 6_000, 9_000, 12_000, 15_000]
        .into_iter()
        .enumerate()
    {
        setup.pass(0, at);
        let stand = if index == 1 { 2_000 } else { 10 };
        setup.leave(0, at + stand);
    }
}

#[test]
fn missing_mandatory_pit_stops_cost_a_penalty_each_at_the_finish() {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![mandatory_stops()]);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(pit_stops(&setup, 0), (0, Some(2)));
    setup.command_at(0, Command::Discard).unwrap();
    drive_with_mandatory_stops(&mut setup);
    // Lane 1 finished with one stop of two: one penalty, and nothing
    // open any more.
    assert_eq!(pit_stops(&setup, 0), (1, None));
    assert_eq!(pit_stops(&setup, 1), (0, Some(2)));
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.penalties.len(), 1);
    assert_eq!(snapshot.penalties[0].lane, 0);
    // Lane 2 is still driving; ending the race gives it two.
    setup.command_at(16_000, Command::End).unwrap();
    let snapshot = setup.session.snapshot();
    let lanes: Vec<_> = snapshot.penalties.iter().map(|p| p.lane).collect();
    assert_eq!(lanes, [0, 1, 1]);
    assert!(
        snapshot
            .penalties
            .iter()
            .all(|p| p.source == PenaltySource::PitStops)
    );
}

#[test]
fn pit_stops_and_their_penalties_survive_a_crash_once() {
    let mut before = Setup::with(vec![track_profile("a", 2)], vec![mandatory_stops()]);
    let mut journal = Vec::new();
    drive_with_mandatory_stops(&mut before);
    journal_of(&mut before, &mut journal);
    let expected = before.session.snapshot();
    assert_eq!(expected.penalties.len(), 1);

    let mut after = Setup::with(vec![track_profile("a", 2)], vec![mandatory_stops()]);
    after.session.offer_recovery(journal, Some(15_500));
    after.session.recover().unwrap();
    let snapshot = after.session.snapshot();
    assert_eq!(snapshot.penalties, expected.penalties);
    assert_eq!(pit_stops(&after, 0), (1, None));
    assert_eq!(pit_stops(&after, 1), (0, Some(2)));
}

fn tire_profile(rain: Option<slotpilot_core::RandomRain>) -> RaceProfile {
    let mut profile = race_profile("tires", RaceMode::Laps(50));
    profile.rules.tires = Some(slotpilot_core::TireRules {
        wear_per_lap: 30.0,
        ..Default::default()
    });
    profile.rules.rain = Some(slotpilot_core::RainRules {
        random: rain,
        grid: None,
        warning: Duration::from_secs(2),
        seed: 0,
    });
    profile
}

fn tires_of(setup: &Setup, lane: usize) -> Option<TiresDto> {
    let snapshot = setup.session.snapshot();
    snapshot.standings.iter().find(|s| s.lane == lane)?.tires
}

#[test]
fn tires_wear_and_are_changed_in_the_rain_race_control_calls() {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![tire_profile(None)]);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.tires.as_ref().map(|t| t.change_ms), Some(5_000));
    assert_eq!(snapshot.weather.map(|w| w.rain), Some(false));
    assert_eq!(
        setup.session.command(Command::Weather { rain: true }),
        Err(SessionError::NotAllowed)
    );
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        tires_of(&setup, 0).map(|t| (t.percent, t.rain)),
        Some((100, false))
    );
    for at in [4_000, 8_000] {
        setup.pass(0, at);
        setup.leave(0, at + 10);
    }
    assert_eq!(tires_of(&setup, 0).map(|t| t.percent), Some(40));
    setup
        .command_at(9_000, Command::Weather { rain: true })
        .unwrap();
    let snapshot = setup.session.snapshot();
    crate::openapi::assert_matches(
        serde_json::json!({"$ref": "#/components/schemas/Snapshot"}),
        &serde_json::to_value(&snapshot).unwrap(),
    );
    let weather = snapshot.weather.unwrap();
    assert_eq!(
        weather.coming,
        Some(WeatherComingDto {
            rain: true,
            in_ms: 2_000
        })
    );
    tick_at(&mut setup, 11_500);
    assert!(setup.session.snapshot().weather.unwrap().rain);
    setup.pass(0, 12_000);
    // Standing for the change time gives rain tires.
    tick_at(&mut setup, 14_000);
    assert_eq!(tires_of(&setup, 0).and_then(|t| t.changing_ms), Some(2_000));
    tick_at(&mut setup, 17_100);
    setup.leave(0, 17_500);
    let tires = tires_of(&setup, 0).unwrap();
    assert_eq!((tires.percent, tires.rain, tires.changes), (100, true, 1));
    let events = setup.session.take_announcements();
    for expected in [
        AnnouncementDto::TiresLow {
            lane: 0,
            percent: 10,
        },
        AnnouncementDto::TiresWorn { lane: 0 },
        AnnouncementDto::RainComing { in_ms: 2_000 },
        AnnouncementDto::RainStarted,
        AnnouncementDto::TiresChanged {
            lane: 0,
            rain: true,
        },
    ] {
        assert!(events.contains(&expected), "{expected:?} in {events:?}");
    }
    use ResultEventKind as K;
    let log: Vec<_> = log_of(&setup)
        .into_iter()
        .filter(|(kind, ..)| {
            matches!(
                kind,
                K::TiresLow | K::RainWarning | K::RainStart | K::TireChange | K::PitStop
            )
        })
        .map(|(kind, at, lane, _)| (kind, at, lane))
        .collect();
    assert_eq!(
        log,
        [
            (K::RainWarning, 9.0, None),
            (K::RainStart, 11.0, None),
            (K::TiresLow, 12.0, Some(1)),
            (K::PitStop, 12.0, Some(1)),
            (K::TireChange, 17.0, Some(1)),
        ]
    );
    let (_, result) = setup.session.run_result().unwrap();
    assert_eq!(
        result.rain,
        [slotpilot_store::ResultRain {
            from_s: 11.0,
            to_s: None
        }]
    );
    let value = serde_json::to_value(&result).unwrap();
    crate::openapi::assert_matches(
        serde_json::json!({"$ref": "#/components/schemas/RaceResult"}),
        &value,
    );
    let entry = result.entries.iter().find(|e| e.lane == Some(1)).unwrap();
    let tires = entry.tires.as_ref().unwrap();
    assert_eq!(tires.changes.len(), 1);
    assert_eq!(tires.changes[0].tires, slotpilot_store::TireKind::Rain);
    // Qualifying stays without them.
    setup.command_at(18_000, Command::Discard).unwrap();
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(19_000, Command::Start).unwrap();
    assert_eq!(tires_of(&setup, 0), None);
    assert_eq!(
        setup.session.command(Command::Weather { rain: true }),
        Err(SessionError::NotAllowed)
    );
}

/// Rain without tire wear: tires that only have a type, changed in 5 s,
/// 1 s for each lap on the wrong type.
fn rain_profile() -> RaceProfile {
    let mut profile = tire_profile(None);
    profile.rules.tires = Some(slotpilot_core::TireRules::without_wear(
        Duration::from_secs(5),
        Duration::from_secs(1),
    ));
    profile
}

/// Drives lane 0 of `setup` through rain called at 9 s: laps at 4 s, 8 s
/// and 12 s (the last on slicks in the rain), a stand at the refuel
/// point for rain tires from 12 s to 17.5 s, and a lap at 21 s.
fn drive_into_the_rain(setup: &mut Setup) {
    setup.command_at(0, Command::Start).unwrap();
    for at in [4_000, 8_000] {
        setup.pass(0, at);
        setup.leave(0, at + 10);
    }
    setup
        .command_at(9_000, Command::Weather { rain: true })
        .unwrap();
    tick_at(setup, 11_500);
    setup.pass(0, 12_000);
    tick_at(setup, 17_100);
    setup.leave(0, 17_500);
    setup.pass(0, 21_000);
    setup.leave(0, 21_010);
}

#[test]
fn rain_without_tire_wear_gives_every_lane_a_tire_type() {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![rain_profile()]);
    let rules = setup.session.snapshot().tires.unwrap();
    assert_eq!(
        (rules.wear, rules.change_ms, rules.worn_level),
        (false, 5_000, 0)
    );
    drive_into_the_rain(&mut setup);
    let snapshot = setup.session.snapshot();
    crate::openapi::assert_matches(
        serde_json::json!({"$ref": "#/components/schemas/Snapshot"}),
        &serde_json::to_value(&snapshot).unwrap(),
    );
    let tires = tires_of(&setup, 0).unwrap();
    assert_eq!(
        (tires.percent, tires.rain, tires.worn, tires.changes),
        (100, true, false, 1)
    );
    assert_eq!(tires_of(&setup, 1).map(|t| t.rain), Some(false));
    let events = setup.session.take_announcements();
    assert!(events.contains(&AnnouncementDto::TiresChanged {
        lane: 0,
        rain: true
    }));
    assert!(
        !events.iter().any(|event| matches!(
            event,
            AnnouncementDto::TiresLow { .. } | AnnouncementDto::TiresWorn { .. }
        )),
        "{events:?}"
    );
    let (_, result) = setup.session.run_result().unwrap();
    crate::openapi::assert_matches(
        serde_json::json!({"$ref": "#/components/schemas/RaceResult"}),
        &serde_json::to_value(&result).unwrap(),
    );
    let entry = result.entries.iter().find(|e| e.lane == Some(1)).unwrap();
    let tires = entry.tires.as_ref().unwrap();
    assert_eq!(tires.changes.len(), 1);
    assert_eq!(tires.changes[0].tires, slotpilot_store::TireKind::Rain);
    assert_eq!((tires.wrong_type_laps, tires.worn_laps), (1, 0));
    assert_eq!(tires.penalty_s, 1.0);
    assert_eq!(entry.levels, None);
    let gauge = result
        .gauges
        .as_ref()
        .and_then(|g| g.tires.as_ref())
        .unwrap();
    assert!(!gauge.wear);
}

#[test]
fn a_run_with_rain_begun_before_tires_without_wear_goes_on_without_tires() {
    let mut before = Setup::with(vec![track_profile("a", 2)], vec![rain_profile()]);
    let mut journal = Vec::new();
    drive_into_the_rain(&mut before);
    journal_of(&mut before, &mut journal);
    // Begun by a version whose rain was only weather.
    let mut after = Setup::with(vec![track_profile("a", 2)], vec![rain_profile()]);
    after
        .session
        .offer_recovery(raced_by(&journal, 6), Some(22_000));
    after.session.recover().unwrap();
    let snapshot = after.session.snapshot();
    assert_eq!(snapshot.tires, None);
    assert!(snapshot.weather.unwrap().rain);
    assert_eq!(tires_of(&after, 0), None);
    let (_, result) = after.session.run_result().unwrap();
    let entry = result.entries.iter().find(|e| e.lane == Some(1)).unwrap();
    assert_eq!(entry.tires, None);
    assert_eq!(entry.penalty_s, 0.0);
    // Begun by this version, it goes on with them.
    let mut now = Setup::with(vec![track_profile("a", 2)], vec![rain_profile()]);
    now.session.offer_recovery(journal, Some(22_000));
    now.session.recover().unwrap();
    assert_eq!(tires_of(&now, 0).map(|t| t.rain), Some(true));
}

/// Drives lane 0 of `setup` with two long stops at the refuel point:
/// from 4 s to 12 s in the dry, and from 16 s to 40 s, with rain called at
/// 23 s that begins at 25 s. Gives what the tires showed as changing at
/// 6 s, 18 s and 27 s.
fn stop_in_the_dry_and_as_rain_begins(setup: &mut Setup) -> [Option<u64>; 3] {
    let changing = |setup: &mut Setup, at| {
        tick_at(setup, at);
        tires_of(setup, 0).unwrap().changing_ms
    };
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    let dry = changing(setup, 6_000);
    setup.leave(0, 12_000);
    setup.pass(0, 16_000);
    let still_dry = changing(setup, 18_000);
    setup
        .command_at(23_000, Command::Weather { rain: true })
        .unwrap();
    let rain = changing(setup, 27_000);
    // Noticed only as the car leaves.
    setup.leave(0, 40_000);
    [dry, still_dry, rain]
}

/// The tire changes in the event log: when, in seconds.
fn changes_logged(setup: &Setup) -> Vec<f64> {
    log_of(setup)
        .into_iter()
        .filter(|(kind, ..)| *kind == ResultEventKind::TireChange)
        .map(|(_, at, ..)| at)
        .collect()
}

/// The tire changes of lane 0 in the result: when, in seconds, and to
/// which type.
fn changes_saved(setup: &Setup) -> Vec<(f64, slotpilot_store::TireKind)> {
    let (_, result) = setup.session.run_result().unwrap();
    let entry = result.entries.iter().find(|e| e.lane == Some(1)).unwrap();
    let changes = &entry.tires.as_ref().unwrap().changes;
    changes.iter().map(|c| (c.at_s, c.tires)).collect()
}

#[test]
fn without_tire_wear_only_the_wrong_tires_are_changed_and_announced() {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![rain_profile()]);
    let changing = stop_in_the_dry_and_as_rain_begins(&mut setup);
    assert_eq!(changing, [None, None, Some(2_000)]);
    let tires = tires_of(&setup, 0).unwrap();
    assert_eq!((tires.rain, tires.changes), (true, 1));
    let announced: Vec<_> = setup
        .session
        .take_announcements()
        .into_iter()
        .filter(|event| matches!(event, AnnouncementDto::TiresChanged { .. }))
        .collect();
    assert_eq!(
        announced,
        [AnnouncementDto::TiresChanged {
            lane: 0,
            rain: true
        }]
    );
    assert_eq!(changes_logged(&setup), [30.0]);
    assert_eq!(
        changes_saved(&setup),
        [(30.0, slotpilot_store::TireKind::Rain)]
    );
}

#[test]
fn a_run_begun_when_every_stop_changed_the_tires_goes_on_so() {
    use slotpilot_store::TireKind;
    let session = || Setup::with(vec![track_profile("a", 2)], vec![rain_profile()]);
    let mut before = session();
    let mut journal = Vec::new();
    stop_in_the_dry_and_as_rain_begins(&mut before);
    journal_of(&mut before, &mut journal);

    let mut after = session();
    after
        .session
        .offer_recovery(raced_by(&journal, 7), Some(41_000));
    after.session.recover().unwrap();
    // Both stops changed after 5 s, to slicks, so the car stood on slicks
    // as the rain began.
    let tires = tires_of(&after, 0).unwrap();
    assert_eq!((tires.rain, tires.changes), (false, 2));
    assert_eq!(changes_logged(&after), [9.0, 21.0]);
    assert_eq!(
        changes_saved(&after),
        [(9.0, TireKind::Slick), (21.0, TireKind::Slick)]
    );
    // It goes on by that rule, and the next run by this version's.
    after.command_at(1_000, Command::Resume).unwrap();
    after.pass(0, 5_000);
    tick_at(&mut after, 11_000);
    after.leave(0, 11_500);
    assert_eq!(tires_of(&after, 0).map(|t| t.changes), Some(3));
    after.pass(0, 15_000);
    tick_at(&mut after, 21_000);
    assert_eq!(tires_of(&after, 0).map(|t| t.changes), Some(4));
    after.command_at(22_000, Command::Discard).unwrap();
    after.command_at(23_000, Command::Start).unwrap();
    after.pass(0, 27_000);
    tick_at(&mut after, 40_000);
    assert_eq!(tires_of(&after, 0).map(|t| t.changes), Some(0));

    // Begun by this version, it changes the wrong tires only.
    let mut now = session();
    now.session.offer_recovery(journal, Some(41_000));
    now.session.recover().unwrap();
    assert_eq!(changes_saved(&now), changes_saved(&before));
    assert_eq!(changes_saved(&now), [(30.0, TireKind::Rain)]);
}

#[test]
fn a_race_in_heats_and_practice_begun_when_every_stop_changed_the_tires_go_on_so() {
    let mut heats = rain_profile();
    heats.meeting = Some(rotation());
    for (kind, profile) in [
        (SessionKind::Race, heats),
        (SessionKind::Practice, rain_profile()),
    ] {
        let session = || {
            let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile.clone()]);
            setup.session.select_kind(kind).unwrap();
            setup
                .session
                .set_entrants(vec![entrant(1), entrant(2)])
                .unwrap();
            setup
        };
        let mut before = session();
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        tick_at(&mut before, 10_000);
        assert_eq!(tires_of(&before, 0).map(|t| t.changes), Some(0), "{kind:?}");
        journal_of(&mut before, &mut journal);
        let mut after = session();
        after
            .session
            .offer_recovery(raced_by(&journal, 7), Some(10_000));
        after.session.recover().unwrap();
        assert_eq!(tires_of(&after, 0).map(|t| t.changes), Some(1), "{kind:?}");
    }
}

#[test]
fn a_track_without_a_refuel_point_has_neither_tires_nor_rain() {
    let mut track = track_profile("a", 2);
    for lane in &mut track.lanes {
        lane.refuel = LaneRefuel::Nowhere;
    }
    let mut setup = Setup::with(vec![track], vec![tire_profile(None)]);
    let snapshot = setup.session.snapshot();
    assert_eq!((snapshot.tires, snapshot.weather), (None, None));
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(tires_of(&setup, 0), None);
    assert_eq!(
        setup.session.command(Command::Weather { rain: true }),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn a_recovered_run_has_the_same_rain_and_tires_again() {
    let random = slotpilot_core::RandomRain {
        average_dry: Duration::from_secs(8),
        average_rain: Duration::from_secs(6),
        shortest_rain: Duration::from_secs(3),
        shortest_dry: Duration::from_secs(3),
    };
    let setup = || {
        Setup::with(
            vec![track_profile("a", 2)],
            vec![tire_profile(Some(random))],
        )
    };
    let mut before = setup();
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    let mut at = 0;
    for lap in 1..=20 {
        at += 4_000;
        before.pass(0, at);
        // Every fourth lap a stop long enough for new tires.
        let stood = if lap % 4 == 0 { 5_500 } else { 10 };
        tick_at(&mut before, at + stood / 2);
        before.leave(0, at + stood);
        at += stood;
    }
    journal_of(&mut before, &mut journal);
    let expected = log_of(&before);
    use ResultEventKind as K;
    assert!(expected.iter().any(|(kind, ..)| *kind == K::RainStart));
    assert!(expected.iter().any(|(kind, ..)| *kind == K::TireChange));
    let tires = tires_of(&before, 0);

    let mut after = setup();
    after.session.offer_recovery(journal, Some(at));
    after.session.recover().unwrap();
    let log = log_of(&after);
    assert_eq!(log[..expected.len()], expected[..]);
    assert_eq!(tires_of(&after, 0), tires);
    let (_, first) = before.session.run_result().unwrap();
    let (_, again) = after.session.run_result().unwrap();
    assert_eq!(again.rain, first.rain);
    assert_eq!(again.entries[0].tires, first.entries[0].tires);
    assert!(first.entries[0].levels.is_some());
    assert_eq!(again.entries[0].levels, first.entries[0].levels);
    assert_eq!(again.gauges, first.gauges);
}

/// `journal` as 0.3.0 wrote it, with the rain of `every_s` and the run's id
/// `run`: the profile gives its rain at random on a grid.
fn with_rain_on_a_grid(journal: &[JournalEntry], every_s: u64, run: &str) -> Vec<JournalEntry> {
    raced_by(journal, 7)
        .into_iter()
        .map(|entry| match entry {
            JournalEntry::Begin { .. } => {
                let mut json = serde_json::to_value(entry).unwrap();
                let mut race: serde_json::Value =
                    serde_json::from_str(json["race"].as_str().unwrap()).unwrap();
                race["rain"]["random"] = serde_json::json!({
                    "every_s": every_s, "chance": 50.0, "shortest_s": 3.0, "longest_s": 9.0
                });
                json["race"] = race.to_string().into();
                serde_json::from_value(json).unwrap()
            }
            JournalEntry::Run { utc, .. } => JournalEntry::Run {
                id: run.to_owned(),
                utc,
            },
            other => other,
        })
        .collect()
}

/// When rain began and ended in the event log, in ms.
fn rain_logged(setup: &Setup) -> Vec<u64> {
    use ResultEventKind as K;
    log_of(setup)
        .into_iter()
        .filter(|(kind, ..)| matches!(kind, K::RainStart | K::RainEnd))
        .map(|(_, at, ..)| (at * 1_000.0_f64).round() as u64)
        .collect()
}

/// When rain on the grid of [`with_rain_on_a_grid`] begins and ends up to
/// `until_ms`, in ms, drawn from the id `run`; `heat` for a race in heats.
fn rain_on_the_grid(every_s: u64, run: &str, heat: Option<u64>, until_ms: u64) -> Vec<u64> {
    let rules = slotpilot_core::RainRules {
        random: None,
        grid: Some(slotpilot_core::RainGrid {
            every: Duration::from_secs(every_s),
            chance: 50.0,
            shortest: Duration::from_secs(3),
            longest: Duration::from_secs(9),
        }),
        warning: Duration::from_secs(2),
        seed: rain_seed(run),
    };
    let rules = heat.map_or(rules.clone(), |heat| rules.for_part(heat));
    slotpilot_core::Weather::new(rules)
        .advance(Duration::from_millis(until_ms))
        .iter()
        .filter(|event| matches!(event.kind, slotpilot_core::WeatherChange::Changed { .. }))
        .map(|event| event.clock.as_millis() as u64)
        .collect()
}

#[test]
fn a_run_begun_with_rain_on_a_grid_goes_on_on_it() {
    let random = slotpilot_core::RandomRain {
        average_dry: Duration::from_secs(8),
        average_rain: Duration::from_secs(6),
        shortest_rain: Duration::from_secs(3),
        shortest_dry: Duration::from_secs(3),
    };
    let mut heats = tire_profile(Some(random));
    heats.meeting = Some(rotation());
    for (kind, profile) in [
        (SessionKind::Race, tire_profile(Some(random))),
        (SessionKind::Practice, tire_profile(Some(random))),
        (SessionKind::Race, heats),
    ] {
        let heat = profile.meeting.is_some().then_some(0);
        let session = || {
            let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile.clone()]);
            setup.session.select_kind(kind).unwrap();
            setup
                .session
                .set_entrants(vec![entrant(1), entrant(2)])
                .unwrap();
            setup
        };
        let mut before = session();
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        before.leave(0, 4_010);
        journal_of(&mut before, &mut journal);

        let run = "0123456789abcdef";
        let mut after = session();
        after
            .session
            .offer_recovery(with_rain_on_a_grid(&journal, 5, run), Some(40_000));
        after.session.recover().unwrap();
        after.command_at(1_000, Command::Resume).unwrap();
        tick_at(&mut after, 61_000);
        let expected = rain_on_the_grid(5, run, heat, 100_000);
        assert!(expected.len() > 4, "{expected:?}");
        assert_eq!(rain_logged(&after), expected, "{kind:?} {heat:?}");

        // The next run draws its rain by this version's rules, by the
        // stored profile.
        after.command_at(62_000, Command::Discard).unwrap();
        after.command_at(63_000, Command::Start).unwrap();
        tick_at(&mut after, 163_000);
        let rules = after.session.simulation(None, profile.rules.rain.clone());
        assert_eq!(rules.1.unwrap().grid, None);
        let next = rain_logged(&after);
        assert!(next.iter().any(|at| at % 5_000 != 2_000), "{next:?}");
    }
}

#[test]
fn a_run_begun_by_this_version_has_no_grid_even_from_an_older_file() {
    // A file of before, read by this version, begins a run by averages, and
    // the journal says so.
    let mut value: serde_json::Value = serde_json::from_str(&tire_profile(None).to_json()).unwrap();
    value["rain"]["random"] = serde_json::json!({"every_s": 5, "chance": 50});
    let profile = RaceProfile::from_json("tires", &value.to_string()).unwrap();
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    let mut journal = Vec::new();
    setup.command_at(0, Command::Start).unwrap();
    journal_of(&mut setup, &mut journal);
    let JournalEntry::Begin {
        race,
        rules_version,
        ..
    } = &journal[0]
    else {
        panic!("{journal:?}");
    };
    assert_eq!(*rules_version, 11);
    assert!(race.contains("average_dry_s") && !race.contains("every_s"));
}

#[test]
fn results_keep_what_the_fuel_and_tire_gauges_showed() {
    let mut profile = tire_profile(None);
    profile.rules.fuel = fuel_profile().rules.fuel;
    profile.rules.fuel.as_mut().unwrap().consumption_per_lap = 10.0;
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.leave(0, 4_010);
    // A stop: fuel from 9 s at 10 % a second, full at 11 s; new tires
    // after 5 s.
    setup.pass(0, 8_000);
    tick_at(&mut setup, 13_500);
    setup.leave(0, 14_000);
    setup.pass(0, 18_000);
    setup.leave(0, 18_010);
    let (_, result) = setup.session.run_result().unwrap();
    crate::openapi::assert_matches(
        serde_json::json!({"$ref": "#/components/schemas/RaceResult"}),
        &serde_json::to_value(&result).unwrap(),
    );
    let gauges = result.gauges.as_ref().expect("the gauges");
    let fuel = gauges.fuel.as_ref().unwrap();
    assert_eq!((fuel.per_lap, fuel.low_level), (10.0, 20.0));
    assert_eq!(fuel.reminders, [20, 10, 5]);
    let tires = gauges.tires.as_ref().unwrap();
    assert_eq!((tires.per_lap, tires.change_s), (30.0, 5.0));
    let entry = result.entries.iter().find(|e| e.lane == Some(1)).unwrap();
    let levels = entry.levels.as_ref().expect("the levels");
    assert_eq!(
        levels.start,
        slotpilot_store::ResultLevel {
            fuel: Some(100.0),
            tires: Some(100.0)
        }
    );
    let laps: Vec<_> = levels
        .laps
        .iter()
        .map(|lap| (lap.at_s, lap.fuel, lap.tires, lap.pace))
        .collect();
    assert_eq!(
        laps,
        [
            (4.0, Some(90.0), Some(70.0), None),
            (8.0, Some(80.0), Some(40.0), None),
            (18.0, Some(90.0), Some(70.0), None),
        ]
    );
    assert_eq!(
        levels.refuels,
        [slotpilot_store::ResultRefuel {
            from_s: 9.0,
            to_s: 11.0,
            from: 80.0,
            to: 100.0
        }]
    );
    assert_eq!(entry.tires.as_ref().unwrap().changes[0].at_s, 13.0);
    // A replay shows the gauges as the views did.
    let saved = slotpilot_store::SavedResult {
        id: slotpilot_store::ResultId(1),
        run: "run".into(),
        result,
        certificate: None,
        imported: false,
        past: None,
        name: None,
    };
    let replay = crate::replay::Replay::new(
        &saved,
        std::slice::from_ref(&saved),
        crate::replay::Known::default(),
    )
    .unwrap();
    let snapshot = replay.snapshot(10_000);
    let standing = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
    let fuel = standing.fuel.unwrap();
    assert_eq!((fuel.percent, fuel.refuelling), (90, true));
    assert_eq!(standing.tires.unwrap().changing_ms, Some(2_000));
}

fn style_profile() -> RaceProfile {
    let mut profile = race_profile("style", RaceMode::Laps(50));
    profile.rules.fuel = Some(slotpilot_core::FuelRules {
        consumption_per_lap: 10.0,
        reminders: Vec::new(),
        ..Default::default()
    });
    profile.rules.tires = Some(slotpilot_core::TireRules {
        wear_per_lap: 10.0,
        reminders: Vec::new(),
        ..Default::default()
    });
    profile.rules.driving_style = Some(slotpilot_core::DrivingStyle::default());
    profile
}

#[test]
fn by_driving_style_the_views_see_the_last_lap_and_the_laps_left() {
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![style_profile()]);
    setup.command_at(0, Command::Start).unwrap();
    let standing = |setup: &Setup| {
        let snapshot = setup.session.snapshot();
        snapshot
            .standings
            .iter()
            .find(|s| s.lane == 0)
            .cloned()
            .unwrap()
    };
    assert_eq!(standing(&setup).fuel.unwrap().consumption, None);
    let mut at = 0;
    for lap in [4_000, 4_000, 4_800] {
        at += lap;
        setup.pass(0, at);
        setup.leave(0, at + 10);
    }
    let snapshot = setup.session.snapshot();
    crate::openapi::assert_matches(
        serde_json::json!({"$ref": "#/components/schemas/Snapshot"}),
        &serde_json::to_value(&snapshot).unwrap(),
    );
    let fuel = standing(&setup).fuel.unwrap();
    assert_eq!(fuel.percent, 68);
    // 10, 15 and 7 % judged: 68 % last about 6.4 laps.
    assert_eq!(
        fuel.consumption,
        Some(ConsumptionDto {
            last_lap_permille: 70,
            thirst: ThirstDto::Economical,
            laps_left: 7,
        })
    );
    assert_eq!(fuel.laps_left, 7);
    // Tires alike, the laps until they are worn below 20 %.
    let tires = standing(&setup).tires.unwrap();
    assert_eq!(tires.consumption.map(|c| c.laps_left), Some(5));
}

#[test]
fn a_recovered_run_uses_fuel_by_driving_style_as_before() {
    let setup = || Setup::with(vec![track_profile("a", 2)], vec![style_profile()]);
    let mut before = setup();
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    let mut at = 0;
    for (lap, stood) in [(4_000, 10), (4_400, 1_500), (5_000, 10), (4_100, 10)] {
        at += lap;
        before.pass(0, at);
        before.leave(0, at + stood);
    }
    before.command_at(at + 1_000, Command::Pause).unwrap();
    before.command_at(at + 2_000, Command::Resume).unwrap();
    before.pass(0, at + 6_000);
    before.leave(0, at + 6_010);
    journal_of(&mut before, &mut journal);
    let standing = |setup: &Setup| {
        let snapshot = setup.session.snapshot();
        snapshot
            .standings
            .iter()
            .find(|s| s.lane == 0)
            .cloned()
            .unwrap()
    };
    let expected = standing(&before);
    assert!(expected.fuel.unwrap().consumption.is_some());

    let mut after = setup();
    after.session.offer_recovery(journal, Some(at + 6_010));
    after.session.recover().unwrap();
    let again = standing(&after);
    assert_eq!(again.fuel, expected.fuel);
    assert_eq!(again.tires, expected.tires);
}

impl Setup {
    /// The car on `lane` passes start/finish at `millis`, whose sensor is
    /// also the exit of the lane's refuel zone.
    fn pass_out(&mut self, lane: usize, millis: u64) {
        self.refuel_exit(lane, millis);
        self.pass(lane, millis);
        self.leave(lane, millis + 10);
    }
}

fn kinds_logged(setup: &Setup, kinds: &[ResultEventKind]) -> Vec<(ResultEventKind, f64)> {
    let (_, result) = setup.session.run_result().unwrap();
    let events = result.events.iter();
    events
        .filter(|event| kinds.contains(&event.kind))
        .map(|event| (event.kind, event.at_s))
        .collect()
}

/// Laps through start/finish as the exit of the refuel zone, one with a
/// stop: its fuel, pit stop and stop-and-go are right and every lap
/// counts. A recovered run stands the same.
#[test]
fn start_finish_as_the_exit_of_the_refuel_zone_ends_a_stop_with_the_lap() {
    use ResultEventKind as K;
    let profile = || {
        let mut profile = pit_profile(Default::default());
        profile.rules.mode = RaceMode::Laps(20);
        profile.rules.stop_and_go.stand = Duration::from_secs(3);
        profile
    };
    let mut before = Setup::with(vec![refuel_track()], vec![profile()]);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass_out(0, 4_000); // 55 % left
    before.pass_out(0, 8_000); // 10 % left
    assert_eq!(before.tank(0).percent, 10);
    assert_eq!(pit_stops(&before, 0), (0, None));
    before
        .session
        .give_penalty(0, None, PenaltyDto::StopAndGo, None)
        .unwrap();
    before.refuel_enter(0, 10_000);
    before.pass_out(0, 16_000); // 5 s of fuel: 60 %, then the lap
    assert_eq!(before.tank(0).percent, 15);
    before.at(17_000);
    assert!(!before.tank(0).refuelling);
    assert_eq!(before.tank(0).percent, 15);
    before.pass_out(0, 20_000);
    let check = |setup: &Setup| {
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.standings[0].laps, 4);
        assert_eq!(snapshot.standings[0].stop_and_go, None);
        assert_eq!(snapshot.penalties[0].status, ResultPenaltyStatus::Served);
        assert_eq!(pit_stops(setup, 0), (1, None));
        // The laps without a stop leave nothing but their pass.
        assert_eq!(
            kinds_logged(
                setup,
                &[K::RefuelEnter, K::RefuelExit, K::PitStop, K::Refuel]
            ),
            [
                (K::RefuelEnter, 10.0),
                (K::PitStop, 10.0),
                (K::Refuel, 10.0),
                (K::RefuelExit, 16.0),
            ]
        );
    };
    check(&before);
    journal_of(&mut before, &mut journal);
    let (_, expected) = before.session.run_result().unwrap();

    let mut after = Setup::with(vec![refuel_track()], vec![profile()]);
    after.session.offer_recovery(journal, Some(20_010));
    after.session.recover().unwrap();
    check(&after);
    assert_eq!(after.tank(0).percent, before.tank(0).percent);
    let (_, result) = after.session.run_result().unwrap();
    assert_eq!(result.events[..expected.events.len()], expected.events[..]);
    assert_eq!(result.entries[0].pit_stops, expected.entries[0].pit_stops);
}

/// The stop that ends with the last lap still counts for the least pit
/// stops the race asks for.
#[test]
fn a_stop_that_ends_with_the_finishing_pass_counts() {
    let mut setup = Setup::with(
        vec![refuel_track()],
        vec![pit_profile(slotpilot_store::PitStopSettings {
            min: Some(slotpilot_store::PitMinimum {
                stops: 1,
                penalty: Penalty::Time(Duration::from_secs(10)),
            }),
            ..Default::default()
        })],
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass_out(0, 4_000);
    setup.pass_out(0, 8_000);
    setup.refuel_enter(0, 9_000);
    setup.pass_out(0, 18_000);
    setup.refuel_enter(0, 19_000);
    setup.pass_out(0, 28_000);
    let snapshot = setup.session.snapshot();
    assert!(snapshot.standings[0].finished);
    assert_eq!(snapshot.standings[0].pit_stops, 2);
    assert!(snapshot.penalties.is_empty(), "{:?}", snapshot.penalties);
}

#[test]
fn start_finish_as_the_entry_of_the_refuel_zone_begins_a_stop_with_the_pass() {
    let mut setup = Setup::with(vec![refuel_track()], vec![pit_profile(Default::default())]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000); // 55 % left
    setup.refuel_enter(0, 4_000);
    setup.leave(0, 4_010);
    assert_eq!(setup.session.snapshot().standings[0].laps, 1);
    setup.at(7_000);
    assert!(setup.tank(0).refuelling);
    assert_eq!(setup.tank(0).percent, 75);
    setup.refuel_exit(0, 8_000);
    setup.at(9_000);
    assert_eq!(setup.tank(0).percent, 85);
    assert_eq!(pit_stops(&setup, 0), (1, None));
    setup.pass(0, 12_000);
    setup.refuel_enter(0, 12_000);
    assert_eq!(setup.session.snapshot().standings[0].laps, 2);
    assert_eq!(setup.tank(0).percent, 40);
}
