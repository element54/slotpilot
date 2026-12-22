//! Tests of sectors and of timing inputs on several devices.

use super::*;

#[test]
fn sector_passes_are_logged_and_survive_a_crash() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    // Not logged in setup.
    before.at(500);
    before.sim.sector(0, 1).unwrap();
    let event = before.events.try_recv().unwrap();
    before.session.track_event(event);
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 2_000);
    before.at(3_200);
    before.sim.sector(0, 2).unwrap();
    let event = before.events.try_recv().unwrap();
    before.session.track_event(event);
    let sectors = |setup: &Setup| {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::Sector)
            .map(|e| (e.lane, e.sector, e.at_s, e.lap))
            .collect::<Vec<_>>()
    };
    assert_eq!(sectors(&before), [(Some(1), Some(2), 3.2, 1)]);
    journal_of(&mut before, &mut journal);
    assert!(journal.iter().any(|entry| matches!(
        entry,
        JournalEntry::Sector {
            lane: 0,
            sector: 2,
            at_ms: 3_200,
            ..
        }
    )));

    let mut after = Setup::new(RaceMode::Laps(10));
    after.session.offer_recovery(journal, Some(4_000));
    after.session.recover().unwrap();
    assert_eq!(sectors(&after), [(Some(1), Some(2), 3.2, 1)]);
}

fn timing_of(result: &RaceResult, lane: usize) -> Vec<slotpilot_store::ResultLapTiming> {
    result
        .entries
        .iter()
        .find(|entry| entry.lane == Some(lane))
        .map(|entry| entry.lap_timing.clone())
        .unwrap_or_default()
}

#[test]
fn sector_times_and_top_speeds_go_into_the_result_and_survive_a_crash() {
    let mut before = Setup::with(
        vec![timed_track()],
        vec![race_profile("r", RaceMode::Laps(10))],
    );
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    // Lane 1: lap 2 from 2 s (the first lap counts at the first
    // pass), sectors of 1.5, 1.5 and 1.2 s; 4 m/s in the trap.
    before.pass(0, 2_000);
    before.sector(0, 1, 3_500);
    before.trap(0, 125, 4_000);
    before.sector(0, 2, 5_000);
    before.pass(0, 6_200);
    // Lane 2: sector 2 of 150 cm in 0.5 s, 3 m/s.
    before.pass(1, 2_000);
    before.sector(1, 1, 4_000);
    before.pass(1, 4_500);
    let check = |setup: &Setup| {
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(
            timing_of(&result, 1),
            [slotpilot_store::ResultLapTiming {
                lap: 2,
                sectors_s: vec![Some(1.5), Some(1.5), Some(1.2)],
                top_speed_m_s: Some(4.0),
            }]
        );
        assert_eq!(
            timing_of(&result, 2),
            [slotpilot_store::ResultLapTiming {
                lap: 2,
                sectors_s: vec![Some(2.0), Some(0.5)],
                top_speed_m_s: Some(3.0),
            }]
        );
        let logged: Vec<_> = result
            .events
            .iter()
            .filter(|e| matches!(e.kind, ResultEventKind::SectorTime | ResultEventKind::Speed))
            .map(|e| (e.kind, e.lane, e.lap, e.sector, e.time_s, e.speed_m_s))
            .collect();
        assert_eq!(
            logged,
            [
                (
                    ResultEventKind::SectorTime,
                    Some(1),
                    2,
                    Some(1),
                    Some(1.5),
                    None
                ),
                (ResultEventKind::Speed, Some(1), 2, None, None, Some(4.0)),
                (
                    ResultEventKind::SectorTime,
                    Some(2),
                    2,
                    Some(1),
                    Some(2.0),
                    None
                ),
                (
                    ResultEventKind::SectorTime,
                    Some(2),
                    2,
                    Some(2),
                    Some(0.5),
                    None
                ),
                (ResultEventKind::Speed, Some(2), 2, None, None, Some(3.0)),
                (
                    ResultEventKind::SectorTime,
                    Some(1),
                    2,
                    Some(2),
                    Some(1.5),
                    None
                ),
                (
                    ResultEventKind::SectorTime,
                    Some(1),
                    2,
                    Some(3),
                    Some(1.2),
                    None
                ),
            ]
        );
    };
    check(&before);
    journal_of(&mut before, &mut journal);
    let mut after = Setup::with(
        vec![timed_track()],
        vec![race_profile("r", RaceMode::Laps(10))],
    );
    after.session.offer_recovery(journal, Some(7_000));
    after.session.recover().unwrap();
    check(&after);
}

#[test]
fn no_sector_spans_a_pause() {
    let mut setup = Setup::with(
        vec![timed_track()],
        vec![race_profile("r", RaceMode::Laps(10))],
    );
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 2_000);
    setup.command_at(2_500, Command::Pause).unwrap();
    setup.command_at(3_000, Command::Resume).unwrap();
    setup.sector(0, 1, 3_500);
    setup.sector(0, 2, 5_000);
    let (_, result) = setup.session.run_result().unwrap();
    assert_eq!(
        timing_of(&result, 1),
        [slotpilot_store::ResultLapTiming {
            lap: 2,
            sectors_s: vec![None, Some(1.5)],
            top_speed_m_s: None,
        }]
    );
}

#[test]
fn practice_standings_carry_the_lap_under_way_and_the_best_laps_sectors() {
    let mut setup = Setup::with(
        vec![timed_track()],
        vec![race_profile("r", RaceMode::Laps(10))],
    );
    setup.session.select_kind(SessionKind::Practice).unwrap();
    let own = |setup: &Setup| {
        let snapshot = setup.session.snapshot();
        let standing = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        (standing.best_sectors_ms.clone(), standing.lap_clock.clone())
    };
    assert_eq!(own(&setup), (Vec::new(), None));
    setup.command_at(0, Command::Start).unwrap();
    setup.at(500);
    let clock = |running_ms, splits_ms: Vec<Option<u64>>, last_whole| {
        Some(LapClockDto {
            running_ms,
            splits_ms,
            last_whole,
        })
    };
    assert_eq!(own(&setup), (Vec::new(), clock(None, Vec::new(), false)));
    // The first pass ends the first lap, timed from the start, and
    // starts the first the ghost can time.
    setup.pass(0, 5_000);
    setup.sector(0, 1, 6_500);
    setup.at(7_000);
    assert_eq!(
        own(&setup),
        (
            Vec::new(),
            clock(Some(2_000), vec![Some(1_500), None], false)
        )
    );
    setup.sector(0, 2, 8_000);
    setup.pass(0, 9_200);
    setup.at(9_300);
    assert_eq!(
        own(&setup),
        (
            vec![Some(1_500), Some(1_500), Some(1_200)],
            clock(Some(100), vec![None, None], true)
        )
    );
    // A slower lap keeps the best lap's sectors.
    setup.sector(0, 1, 11_000);
    setup.pass(0, 14_000);
    assert_eq!(own(&setup).0, [Some(1_500), Some(1_500), Some(1_200)]);
    // A pause stops the lap under way; the lap over it is not whole.
    setup.command_at(14_500, Command::Pause).unwrap();
    assert_eq!(own(&setup).1, clock(None, Vec::new(), true));
    // A pass during the pause starts no lap the ghost could time.
    setup.pass(0, 14_800);
    setup.at(14_900);
    assert_eq!(own(&setup).1, clock(None, Vec::new(), true));
    setup.command_at(15_000, Command::Resume).unwrap();
    setup.pass(0, 19_000);
    setup.at(19_100);
    assert_eq!(own(&setup).1, clock(Some(100), vec![None, None], false));
}

fn lap_clock(
    running_ms: Option<u64>,
    splits_ms: Vec<Option<u64>>,
    last_whole: bool,
) -> Option<LapClockDto> {
    Some(LapClockDto {
        running_ms,
        splits_ms,
        last_whole,
    })
}

/// The lap under way of track lane `lane` in the snapshot.
fn clock_of(setup: &Setup, lane: usize) -> Option<LapClockDto> {
    let snapshot = setup.session.snapshot();
    let standing = snapshot.standings.iter().find(|s| s.lane == lane).unwrap();
    assert!(standing.best_sectors_ms.is_empty(), "only in practice");
    standing.lap_clock.clone()
}

#[test]
fn race_standings_carry_the_lap_under_way_as_the_race_times_it() {
    let mut setup = Setup::with(
        vec![timed_track()],
        vec![race_profile("r", RaceMode::Laps(10))],
    );
    setup
        .session
        .set_lane_entries(vec![driver(0), LaneEntry::default()]);
    assert_eq!(clock_of(&setup, 0), None, "in setup");
    setup.command_at(0, Command::Start).unwrap();
    // Lap 1 runs from the start, the grid standing past the line; the
    // lane nobody drives on has none.
    setup.at(500);
    assert_eq!(clock_of(&setup, 0), lap_clock(Some(500), Vec::new(), false));
    assert_eq!(clock_of(&setup, 1), lap_clock(None, Vec::new(), false));
    setup.pass(0, 5_000);
    setup.sector(0, 1, 6_500);
    setup.at(7_000);
    assert_eq!(
        clock_of(&setup, 0),
        lap_clock(Some(2_000), vec![Some(1_500), None], false)
    );
    // None while paused; kept through the pause by the race profile, the
    // lap runs on with the pause in it, without splits.
    setup.command_at(7_500, Command::Pause).unwrap();
    setup.at(8_000);
    assert_eq!(clock_of(&setup, 0), lap_clock(None, Vec::new(), false));
    setup.command_at(8_500, Command::Resume).unwrap();
    setup.at(9_000);
    assert_eq!(
        clock_of(&setup, 0),
        lap_clock(Some(4_000), Vec::new(), false)
    );
    setup.pass(0, 10_000);
    setup.at(10_100);
    assert_eq!(
        clock_of(&setup, 0),
        lap_clock(Some(100), vec![None, None], false)
    );
    setup.pass(0, 14_000);
    setup.at(14_100);
    assert_eq!(
        clock_of(&setup, 0),
        lap_clock(Some(100), vec![None, None], true)
    );
}

#[test]
fn a_race_drops_the_lap_under_way_in_a_pause_if_its_profile_says_so() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.rules.pause.running_lap = RunningLapOnPause::Restart;
    let mut setup = Setup::with(vec![timed_track()], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 5_000);
    setup.command_at(6_000, Command::Pause).unwrap();
    setup.command_at(7_000, Command::Resume).unwrap();
    setup.at(7_500);
    assert_eq!(clock_of(&setup, 0).unwrap().running_ms, None);
    // The next pass only starts timing.
    setup.pass(0, 8_000);
    setup.at(8_500);
    assert_eq!(clock_of(&setup, 0).unwrap().running_ms, Some(500));
}

#[test]
fn a_driver_finished_has_no_lap_under_way() {
    let mut setup = Setup::with(
        vec![timed_track()],
        vec![race_profile("r", RaceMode::Laps(1))],
    );
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 5_000);
    setup.at(5_500);
    assert_eq!(clock_of(&setup, 0), lap_clock(None, Vec::new(), false));
    assert_eq!(clock_of(&setup, 1).unwrap().running_ms, Some(5_500));
}

#[test]
fn a_heat_carries_the_lap_under_way_of_its_track_lanes() {
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 3_000);
    setup.at(3_200);
    assert_eq!(clock_of(&setup, 1).unwrap().running_ms, None, "finished");
    assert_eq!(clock_of(&setup, 0).unwrap().running_ms, Some(3_200));
    // Between heats the heat just driven shows none.
    setup.pass(0, 3_500);
    setup.at(4_000);
    assert_eq!(clock_of(&setup, 0), None);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.at(10_700);
    assert_eq!(clock_of(&setup, 1).unwrap().running_ms, Some(700));
}

#[test]
fn a_faster_top_speed_of_the_run_is_announced_after_the_first() {
    let mut setup = Setup::with(
        vec![timed_track()],
        vec![race_profile("r", RaceMode::Laps(10))],
    );
    // Not while nothing runs.
    setup.trap(0, 100, 500);
    setup.command_at(1_000, Command::Start).unwrap();
    setup.take_result_changes_and_announcements();
    let speeds = |setup: &mut Setup| {
        setup
            .session
            .take_announcements()
            .into_iter()
            .filter(|a| matches!(a, AnnouncementDto::TopSpeed { .. }))
            .collect::<Vec<_>>()
    };
    setup.trap(0, 125, 2_000);
    assert_eq!(speeds(&mut setup), []);
    setup.trap(0, 125, 3_000);
    assert_eq!(speeds(&mut setup), []);
    setup.trap(0, 100, 4_000);
    assert_eq!(
        speeds(&mut setup),
        [AnnouncementDto::TopSpeed {
            lane: 0,
            speed_mm_s: 5_000,
            scale: None
        }]
    );
    let (_, result) = setup.session.run_result().unwrap();
    let top: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == ResultEventKind::TopSpeed)
        .map(|e| (e.lane, e.speed_m_s))
        .collect();
    assert_eq!(top, [(Some(1), Some(5.0))]);
    // Paused: not measured.
    setup.command_at(5_000, Command::Pause).unwrap();
    setup.trap(0, 50, 5_500);
    assert_eq!(speeds(&mut setup), []);
}

/// The timed track of a main device and a second one, `sectors`, whose
/// timing points and refuel zone the tests pass; lane 2 refuels in a
/// zone. Both connected, the second played by a simulator.
fn timed_devices() -> (Setup, DeviceId, Simulator) {
    let mut track = timed_track();
    track.lanes[1].refuel = slotpilot_store::LaneRefuel::Zone {
        entry: None,
        exit: None,
    };
    let sectors = DeviceId::new("sectors").unwrap();
    track.devices.push(DeviceProfile::new(
        sectors,
        "Sector board",
        slotpilot_store::ControllerChoice::OsrpSerial {
            port: "/dev/ttyUSB1".into(),
        },
    ));
    let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(10))]);
    let (sim, connection) = Simulator::new(2);
    assert!(setup.session.attach_device(sectors, connection.controller));
    (setup, sectors, sim)
}

impl Setup {
    /// Device `device` reports `event`, its time on the race clock.
    fn reported_by(&mut self, device: DeviceId, event: TrackEvent) {
        self.session.device_event(&device, event);
    }

    /// The car on `lane` passes timing point `point` at `millis`, as
    /// device `device` reports it.
    fn device_sector(&mut self, device: DeviceId, lane: usize, point: usize, millis: u64) {
        self.reported_by(
            device,
            TrackEvent::Sector {
                lane,
                sector: point,
                at: Timestamp::from_millis(millis),
            },
        );
    }
}

#[test]
fn passes_name_their_device_and_a_recovered_run_logs_them_alike() {
    let (mut before, sectors, _sim) = timed_devices();
    let main = before.session.track().main_device().id;
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 2_000);
    before.at(3_500);
    before.device_sector(sectors, 0, 1, 3_500);
    before.trap(0, 125, 4_000);
    before.at(5_000);
    before.device_sector(sectors, 0, 2, 5_000);
    before.pass(0, 6_200);
    before.leave(0, 6_300);
    before.at(7_000);
    before.reported_by(
        sectors,
        TrackEvent::RefuelEnter {
            lane: 1,
            at: Timestamp::from_millis(7_000),
        },
    );
    before.at(7_500);
    before.reported_by(
        sectors,
        TrackEvent::RefuelExit {
            lane: 1,
            at: Timestamp::from_millis(7_500),
        },
    );
    use ResultEventKind as K;
    let simulator = named(main, "Simulator");
    let board = named(sectors, "Sector board");
    assert_eq!(
        device_events(&before, K::Pass),
        [(Some(1), simulator.clone()), (Some(1), simulator.clone())]
    );
    assert_eq!(
        device_events(&before, K::Sector),
        [(Some(1), board.clone()), (Some(1), board.clone())]
    );
    assert_eq!(device_events(&before, K::Speed), [(Some(1), simulator)]);
    assert_eq!(
        device_events(&before, K::RefuelEnter),
        [(Some(2), board.clone())]
    );
    assert_eq!(device_events(&before, K::RefuelExit), [(Some(2), board)]);
    // A sector time spans two timing points, perhaps of two devices.
    assert!(
        device_events(&before, K::SectorTime)
            .iter()
            .all(|(_, device)| device.is_none())
    );
    journal_of(&mut before, &mut journal);
    assert!(journal.contains(&JournalEntry::Pass {
        lane: 0,
        at_ms: 2_000,
        device: Some(main)
    }));
    assert!(journal.contains(&JournalEntry::Sector {
        lane: 0,
        sector: 1,
        at_ms: 3_500,
        device: Some(sectors)
    }));
    assert!(journal.contains(&JournalEntry::RefuelExit {
        lane: 1,
        at_ms: 7_500,
        device: Some(sectors)
    }));
    let (_, expected) = before.session.run_result().unwrap();

    let (mut after, _, _sim) = timed_devices();
    after.session.offer_recovery(journal, Some(7_500));
    after.session.recover().unwrap();
    let (_, result) = after.session.run_result().unwrap();
    assert_eq!(result.events[..expected.events.len()], expected.events[..]);
    assert_eq!(timing_of(&result, 1), timing_of(&expected, 1));
    assert_eq!(
        timing_of(&result, 1)[0].sectors_s,
        [Some(1.5), Some(1.5), Some(1.2)]
    );
}

#[test]
fn a_timing_point_earlier_than_the_last_pass_is_ignored_and_logged() {
    let (mut before, sectors, _sim) = timed_devices();
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 2_000);
    before.at(3_500);
    before.device_sector(sectors, 0, 1, 3_500);
    before.pass(0, 6_000);
    // Point 2 at 5 s arrives after start/finish at 6 s.
    before.at(6_050);
    before.device_sector(sectors, 0, 2, 5_000);
    // Without it the lap since 6 s would get a last sector from 5 s.
    before.pass(0, 10_000);
    let logged = |setup: &Setup| {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .filter(|e| matches!(e.kind, ResultEventKind::Sector))
            .map(|e| (e.at_s, e.sector, e.pass, e.device.clone()))
            .collect::<Vec<_>>()
    };
    let board = named(sectors, "Sector board");
    let expected = [
        (3.5, Some(1), None, board.clone()),
        (5.0, Some(2), Some(PassStatus::OutOfOrder), board),
    ];
    assert_eq!(logged(&before), expected);
    let check = |setup: &Setup| {
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(
            timing_of(&result, 1),
            [slotpilot_store::ResultLapTiming {
                lap: 2,
                sectors_s: vec![Some(1.5)],
                top_speed_m_s: None,
            }]
        );
    };
    check(&before);
    journal_of(&mut before, &mut journal);

    let (mut after, _, _sim) = timed_devices();
    after.session.offer_recovery(journal, Some(10_000));
    after.session.recover().unwrap();
    assert_eq!(logged(&after), expected);
    check(&after);
}

#[test]
fn a_time_a_little_ahead_of_the_main_device_is_harmless() {
    let (mut before, sectors, _sim) = timed_devices();
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    before.pass(0, 2_000);
    // The main device's clock reads 3 s, the other device's time maps
    // to 3.2 s, e.g. as the main device ticks only every 250 ms.
    before.at(3_000);
    before.device_sector(sectors, 0, 1, 3_200);
    let snapshot = before.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.elapsed_ms, 3_000);
    before.sector(0, 2, 4_000);
    before.pass(0, 5_000);
    let check = |setup: &Setup| {
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(
            timing_of(&result, 1),
            [slotpilot_store::ResultLapTiming {
                lap: 2,
                sectors_s: vec![Some(1.2), Some(0.8), Some(1.0)],
                top_speed_m_s: None,
            }]
        );
    };
    check(&before);
    // A crash just after it: the journal is ahead of the clock saved.
    journal_of(&mut before, &mut journal);
    let journal: Vec<_> = journal
        .into_iter()
        .take_while(|entry| !matches!(entry, JournalEntry::Sector { sector: 2, .. }))
        .collect();
    let (mut after, _, _sim) = timed_devices();
    after.session.offer_recovery(journal, Some(3_000));
    after.session.recover().unwrap();
    let snapshot = after.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Paused);
    assert_eq!(snapshot.elapsed_ms, 3_200);
    // No sector spans the crash.
    after.command_at(500, Command::Resume).unwrap();
    after.sector(0, 2, 1_300);
    let (_, result) = after.session.run_result().unwrap();
    assert_eq!(timing_of(&result, 1)[0].sectors_s, [Some(1.2)]);
}
