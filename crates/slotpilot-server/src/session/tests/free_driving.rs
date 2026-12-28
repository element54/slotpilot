//! Tests of laps driven while nothing is measured, for the lap log.

use slotpilot_store::lap_log::{FreeLaps, utc_millis};

use super::lap_notes::real_track;
use super::*;

/// Two lanes with a minimum lap time of 1.5 s, on hardware, in setup.
fn setup() -> Setup {
    let mut setup = Setup::with(
        vec![real_track(2)],
        vec![race_profile("r", RaceMode::Laps(3))],
    );
    setup.session.wall_clock = || "2026-12-24T18:00:00Z".into();
    setup
}

fn taken(setup: &mut Setup) -> FreeLaps {
    setup.session.take_free_laps().unwrap_or_default()
}

/// The laps since the last look: lane from 1, and time in ms.
fn laps(setup: &mut Setup) -> Vec<(usize, u64)> {
    let taken = taken(setup);
    taken
        .laps
        .iter()
        .map(|lap| (lap.lane, lap.time_ms))
        .collect()
}

/// The gaps before the passes that came too soon, since the last look.
fn gaps(free: &FreeLaps) -> Vec<Option<u64>> {
    free.passes.iter().map(|pass| pass.gap_ms).collect()
}

#[test]
fn a_lap_is_two_passes_in_a_row_on_a_lane() {
    let mut setup = setup();
    setup.pass(0, 1_000);
    setup.pass(1, 2_000);
    assert_eq!(setup.session.take_free_laps(), None);
    setup.pass(0, 6_000);
    setup.pass(1, 7_900);
    setup.pass(0, 11_200);
    let free = taken(&mut setup);
    let found: Vec<_> = free
        .laps
        .iter()
        .map(|lap| (lap.lane, lap.time_ms))
        .collect();
    assert_eq!(found, [(1, 5_000), (2, 5_900), (1, 5_200)]);
    assert_eq!(free.track, ("a".into(), "Track a".into()));
    assert_eq!(free.lane_lengths_mm, [Some(12_350), None]);
    let main = setup.session.track().main_device().id.to_string();
    assert_eq!(free.laps[0].device, Some(main));
    let first = utc_millis("2026-12-24T18:00:00Z").unwrap();
    assert_eq!(free.laps[0].ended_ms, first);
    // Later laps end as the race clock says, while the clocks agree.
    assert_eq!(free.laps[1].ended_ms, first + 1_900);
    assert_eq!(setup.session.take_free_laps(), None);
    // Nothing shows it.
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Setup);
    assert!(snapshot.standings.iter().all(|entry| entry.laps == 0));
}

#[test]
fn a_car_that_stood_longer_than_three_usual_laps_begins_anew() {
    let mut setup = setup();
    setup.pass(0, 1_000);
    // Without laps so far, 30 s.
    setup.pass(0, 31_001);
    setup.pass(0, 32_001 + 30_000);
    assert_eq!(laps(&mut setup), []);
    setup.pass(0, 62_001 + 30_000);
    assert_eq!(laps(&mut setup), [(1, 30_000)]);
    for lap in 1..=4 {
        setup.pass(0, 92_001 + lap * 4_000);
    }
    assert_eq!(laps(&mut setup).len(), 4);
    setup.pass(0, 108_001 + 12_001);
    assert_eq!(laps(&mut setup), [], "over three times 4 s");
    setup.pass(0, 120_002 + 12_000);
    assert_eq!(laps(&mut setup), [(1, 12_000)]);
}

#[test]
fn laps_of_a_run_say_what_is_usual_after_it() {
    let mut setup = setup();
    setup.command_at(0, Command::Start).unwrap();
    for lap in 0..=3 {
        setup.pass(0, 1_000 + lap * 3_000);
        setup.pass(1, 1_500 + lap * 3_000);
    }
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert_eq!(setup.session.take_free_laps(), None, "a run is none");
    setup.pass(0, 22_000);
    setup.pass(0, 32_000);
    assert_eq!(laps(&mut setup), [], "over three times 3 s");
    setup.pass(0, 40_000);
    assert_eq!(laps(&mut setup), [(1, 8_000)]);
}

#[test]
fn a_car_pushed_over_the_line_while_placed_makes_no_lap() {
    let mut setup = setup();
    // Back and forth by hand, for longer than a lap takes.
    for push in 0..8 {
        setup.pass(0, 1_000 + push * 700);
        setup.leave(0, 1_100 + push * 700);
    }
    let free = taken(&mut setup);
    assert_eq!(free.laps, []);
    assert_eq!(gaps(&free), [Some(700); 7]);
    assert!(
        free.passes
            .iter()
            .all(|pass| pass.reason.name() == "too_soon"
                && pass.lane == Some(1)
                && pass.entry.is_none())
    );
    // Then it drives off, and only what it drives counts.
    setup.pass(0, 6_600);
    setup.pass(0, 11_600);
    assert_eq!(laps(&mut setup), [(1, 5_000)]);
}

#[test]
fn a_car_standing_on_the_sensor_makes_no_lap() {
    let mut setup = setup();
    setup.pass(0, 1_000);
    // Stands there for 6 s, is moved and at once seen again.
    setup.leave(0, 7_000);
    setup.pass(0, 7_300);
    assert_eq!(taken(&mut setup).laps, []);
    // A lap after it stood there is one, with the time it took.
    setup.leave(0, 9_300);
    setup.pass(0, 13_300);
    assert_eq!(laps(&mut setup), [(1, 6_000)]);
}

#[test]
fn a_flickering_sensor_does_not_flood_the_log() {
    let mut setup = setup();
    for pass in 0..5_000 {
        setup.pass(0, 1_000 + pass * 50);
    }
    let free = taken(&mut setup);
    assert_eq!((free.laps.len(), free.passes.len()), (0, 10));
    // Repaired, it is watched again.
    setup.pass(0, 260_000);
    setup.pass(0, 260_100);
    assert_eq!(gaps(&taken(&mut setup)), [Some(100)]);
}

#[test]
fn whatever_may_have_moved_a_car_or_the_clock_cuts_the_lap() {
    type Cut = fn(&mut Setup);
    let cuts: [(&str, Cut); 7] = [
        ("connection interrupted", |setup| {
            let main = setup.session.track().main_device().id;
            setup.session.device_interrupted(&main, true);
        }),
        ("track tested", |setup| {
            setup.session.testing_wiring(true);
            setup.pass(0, 4_000);
            setup.session.testing_wiring(false);
        }),
        ("track changed", |setup| {
            let mut track = real_track(2);
            track.name = "Changed".into();
            let races = vec![race_profile("r", RaceMode::Laps(3))];
            setup.session.set_profiles(vec![track], races).unwrap();
        }),
        ("chaos switch on and off", |setup| {
            let main = setup.session.track().main_device().id;
            for on in [true, false] {
                let at = Timestamp::from_millis(3_000);
                let event = TrackEvent::ChaosSwitch {
                    lanes: Lanes::NONE,
                    on,
                    at,
                };
                setup.session.device_event(&main, event);
            }
        }),
        ("run started and thrown away", |setup| {
            setup.command_at(3_000, Command::Start).unwrap();
            setup.command_at(3_500, Command::Discard).unwrap();
        }),
        ("not counted meanwhile", |setup| {
            setup.session.count_free_driving(false);
            setup.pass(0, 4_000);
            setup.session.count_free_driving(true);
        }),
        ("controller connected again", |setup| {
            let main = setup.session.track().main_device().id;
            setup.session.detach_device(&main);
        }),
    ];
    for (what, cut) in cuts {
        let mut setup = setup();
        setup.pass(0, 1_000);
        cut(&mut setup);
        if what == "controller connected again" {
            assert!(setup.session.free_lap_begun(0).is_none(), "{what}");
            continue;
        }
        setup.pass(0, 6_000);
        assert_eq!(setup.session.take_free_laps(), None, "{what}");
        setup.pass(0, 11_000);
        assert_eq!(laps(&mut setup), [(1, 5_000)], "{what}");
    }
}

#[test]
fn laps_between_heats_and_after_the_end_count_but_none_in_a_pause() {
    let mut profile = race_profile("r", RaceMode::Laps(2));
    profile.meeting = Some(rotation());
    let mut setup = Setup::with(vec![real_track(2)], vec![profile]);
    let entrants = [1, 2].map(entrant).to_vec();
    setup.session.set_entrants(entrants).unwrap();
    let mut now = 0;
    for heat in 0..2 {
        setup.command_at(now, Command::Start).unwrap();
        setup.pass(0, now + 3_000);
        setup.command_at(now + 4_000, Command::Pause).unwrap();
        setup.pass(1, now + 5_000);
        setup.pass(1, now + 10_000);
        assert_eq!(setup.session.take_free_laps(), None, "paused");
        setup.command_at(now + 11_000, Command::Resume).unwrap();
        for pass in 0..4 {
            setup.pass(0, now + 12_000 + pass * 3_000);
            setup.pass(1, now + 13_000 + pass * 3_000);
        }
        let state = setup.session.snapshot().state;
        let ended = [RaceStatus::BetweenRuns, RaceStatus::Over][heat];
        assert_eq!(state, ended);
        taken(&mut setup);
        // The first pass after the last is no lap of its own.
        setup.command_at(now + 24_000, Command::BackToSetup).ok();
        setup.session.cut_free_laps();
        setup.pass(1, now + 25_000);
        setup.pass(1, now + 30_000);
        assert_eq!(laps(&mut setup), [(2, 5_000)], "{state:?}");
        now += 40_000;
    }
}

#[test]
fn no_laps_while_metre_laps_are_entered() {
    let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(10)));
    profile.rules.time_end = slotpilot_core::TimeEnd::MetreLap;
    let mut setup = Setup::with(vec![real_track(2)], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(0, 6_000);
    tick_at(&mut setup, 10_001);
    assert_eq!(setup.session.snapshot().state, RaceStatus::MetreLaps);
    setup.pass(0, 12_000);
    setup.pass(0, 16_000);
    assert_eq!(setup.session.take_free_laps(), None);
}

#[test]
fn a_dark_lane_has_no_laps_after_the_end_but_one_without_a_relay_has() {
    let mut track = real_track(2);
    track.lanes[0].power = Some(slotpilot_store::OutputPin {
        device: track.main_device().id,
        output: 1,
        on: slotpilot_store::Level::High,
    });
    let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(1))]);
    setup.command_at(0, Command::Start).unwrap();
    for lane in [0, 1] {
        setup.pass(lane, 3_000 + lane as u64);
    }
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    for at in [10_000, 14_000] {
        setup.pass(0, at);
        setup.pass(1, at + 100);
    }
    assert_eq!(laps(&mut setup), [(2, 4_000)]);
    setup.command_at(15_000, Command::BackToSetup).unwrap();
    setup.pass(0, 16_000);
    setup.pass(0, 20_000);
    assert_eq!(laps(&mut setup), [(1, 4_000)]);
}

/// A controller whose clock cannot be asked for.
struct NoClock;

impl slotpilot_cc::Controller for NoClock {
    fn now(&self) -> Timestamp {
        Timestamp::from_millis(0)
    }
    fn set_power(&self, _: &[bool]) {}
    fn set_drive(&self, _: slotpilot_cc::Drive) {}
    fn set_lights(&self, _: slotpilot_cc::Lights) {}
}

#[test]
fn each_device_has_laps_of_its_lanes_only_while_its_clock_is_sure() {
    let mut track = real_track(2);
    let second = DeviceId::new("second").unwrap();
    track.devices.push(DeviceProfile::new(
        second,
        "Second board",
        slotpilot_store::ControllerChoice::OsrpSerial {
            port: "/dev/ttyUSB1".into(),
        },
    ));
    track.lanes[1].sensor.as_mut().unwrap().device = second;
    let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(3))]);
    fn pass(setup: &mut Setup, device: DeviceId, millis: u64) {
        setup.at(millis);
        let at = Timestamp::from_millis(millis);
        setup
            .session
            .device_event(&device, TrackEvent::Pass { lane: 1, at });
    }
    // Not connected, its clock is not known.
    pass(&mut setup, second, 1_000);
    pass(&mut setup, second, 5_000);
    assert_eq!(setup.session.take_free_laps(), None);
    assert!(setup.session.attach_device(second, Arc::new(NoClock)));
    // It has no clock to match: as of when passes arrive.
    let begun = std::time::Instant::now();
    for seconds in 0..60 {
        setup
            .session
            .sync_clocks(begun + Duration::from_secs(seconds));
    }
    assert_eq!(
        setup.session.devices().clock(&second).0,
        crate::protocol::DeviceClock::Unsynced
    );
    pass(&mut setup, second, 6_000);
    setup.pass(0, 7_000);
    pass(&mut setup, second, 10_000);
    setup.pass(0, 11_500);
    let free = taken(&mut setup);
    let main = setup.session.track().main_device().id;
    let found: Vec<_> = free
        .laps
        .iter()
        .map(|lap| (lap.lane, lap.time_ms, lap.device.clone().unwrap()))
        .collect();
    assert_eq!(
        found,
        [(2, 4_000, second.to_string()), (1, 4_500, main.to_string())]
    );
    // The second one is gone for a moment: the first goes on.
    setup.session.device_interrupted(&second, true);
    pass(&mut setup, second, 14_000);
    setup.pass(0, 16_000);
    assert_eq!(laps(&mut setup), [(1, 4_500)]);
    // The main device has the clock of all.
    setup.session.device_interrupted(&main, true);
    pass(&mut setup, second, 18_000);
    setup.pass(0, 20_000);
    assert_eq!(setup.session.take_free_laps(), None);
}

#[test]
fn the_simulator_and_a_switch_leave_nothing() {
    let mut simulated = Setup::new(RaceMode::Laps(1));
    simulated.pass(0, 1_000);
    simulated.pass(0, 5_000);
    assert_eq!(simulated.session.take_free_laps(), None);
    let mut off = setup();
    off.session.count_free_driving(false);
    off.pass(0, 1_000);
    off.pass(0, 5_000);
    off.pass(0, 5_100);
    assert_eq!(off.session.take_free_laps(), None);
}
