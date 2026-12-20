//! The connection against the fake Control Unit on its serial port.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{Drive, FuelMode, Key as TrackKey, TrackEvent};
use slotpilot_cc_wiring::Ended;

use crate::codec::{Key, Program};
use crate::fake::{FakeCu, Fault, Settings};
use crate::poll::{Cu, Timing};
use crate::serial;

const WAIT: Duration = Duration::from_secs(3);

fn timing() -> Timing {
    Timing {
        answer: Duration::from_millis(100),
        gap: Duration::from_millis(1),
        press_wait: Duration::from_millis(500),
        mode_settle: Duration::ZERO,
        version_tries: 2,
        ..Timing::default()
    }
}

/// Countdown steps of 20 ms.
fn quick() -> Settings {
    Settings {
        step: Duration::from_millis(20),
        ..Settings::default()
    }
}

fn open(cu: &FakeCu) -> Cu {
    serial::start_at("fake", cu.serial(), timing()).unwrap()
}

/// The events until one that `wanted` takes, that one last.
fn until(events: &Receiver<TrackEvent>, wanted: impl Fn(&TrackEvent) -> bool) -> Vec<TrackEvent> {
    let mut seen = Vec::new();
    loop {
        let event = events
            .recv_timeout(WAIT)
            .unwrap_or_else(|e| panic!("{e} waiting; seen {seen:?}"));
        seen.push(event);
        if wanted(&event) {
            return seen;
        }
    }
}

/// Waits for the end of the event stream, which comes only once the
/// connection has noted why it ended.
pub(crate) fn until_the_end(events: &Receiver<TrackEvent>) {
    let until = Instant::now() + 3 * WAIT;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match events.recv_timeout(left) {
            Ok(_) => {}
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => panic!("the events did not end"),
        }
    }
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(2));
    }
}

/// Drops the events of the first status.
fn settled(cu: &Cu) {
    until(&cu.connection.events, |event| {
        matches!(event, TrackEvent::Fuel { lane: 5, .. })
    });
}

fn is_pass(event: &TrackEvent) -> bool {
    matches!(event, TrackEvent::Pass { .. })
}

fn ms(event: &TrackEvent) -> u64 {
    event.at().as_millis()
}

#[test]
fn a_start_runs_the_control_units_own_lights() {
    let fake = FakeCu::new(quick());
    let cu = open(&fake);
    settled(&cu);
    let controller = &cu.connection.controller;
    controller.set_drive(Drive::Free);
    controller.set_drive(Drive::Countdown);
    let seen = until(&cu.connection.events, |event| {
        matches!(event, TrackEvent::LightsOut { .. })
    });
    let reds: Vec<_> = seen
        .iter()
        .filter_map(|event| match event {
            TrackEvent::StartLights { red, .. } => Some(*red),
            _ => None,
        })
        .collect();
    assert_eq!(reds, [1, 2, 3, 4, 5]);
    assert!(!seen.iter().any(|e| matches!(e, TrackEvent::Key { .. })));
    controller.set_drive(Drive::Free);
    wait_for("the cars to drive", || fake.start() == 0);
    thread::sleep(Duration::from_millis(50));
    assert_eq!(fake.state().presses, [Key::Start, Key::Start]);
}

#[test]
fn a_pause_interrupts_the_race_and_resuming_counts_down() {
    let fake = FakeCu::new(quick());
    let cu = open(&fake);
    settled(&cu);
    let controller = &cu.connection.controller;
    controller.set_drive(Drive::Free);
    controller.set_drive(Drive::Halted);
    wait_for("the interruption", || fake.start() == 1);
    thread::sleep(Duration::from_millis(30));
    assert_eq!(fake.state().presses, [Key::Start]);
    controller.set_drive(Drive::Countdown);
    until(&cu.connection.events, |event| {
        matches!(event, TrackEvent::LightsOut { .. })
    });
    assert_eq!(fake.state().presses.len(), 2);
}

#[test]
fn the_start_key_at_the_track_is_reported_and_left_alone() {
    let fake = FakeCu::new(quick());
    let cu = open(&fake);
    settled(&cu);
    cu.connection.controller.set_drive(Drive::Free);
    fake.press_start_key();
    until(&cu.connection.events, |event| {
        matches!(
            event,
            TrackEvent::Key {
                key: TrackKey::Start,
                ..
            }
        )
    });
    thread::sleep(Duration::from_millis(60));
    assert_eq!(fake.start(), 1);
    assert!(fake.state().presses.is_empty());
}

#[test]
fn a_false_start_is_reported_without_its_car() {
    let fake = FakeCu::new(Settings {
        step: Duration::from_millis(100),
        ..Settings::default()
    });
    let cu = open(&fake);
    settled(&cu);
    cu.connection.controller.set_drive(Drive::Countdown);
    until(&cu.connection.events, |event| {
        matches!(event, TrackEvent::StartLights { red: 1, .. })
    });
    fake.false_start();
    until(&cu.connection.events, |event| {
        matches!(event, TrackEvent::FalseStart { lane: None, .. })
    });
}

#[test]
fn lap_times_are_the_control_units() {
    let fake = FakeCu::default();
    let cu = open(&fake);
    settled(&cu);
    fake.state().set_timer(10_000);
    fake.pass(1);
    fake.state().set_timer(11_234);
    fake.pass(1);
    let events = &cu.connection.events;
    let first = until(events, is_pass).pop().unwrap();
    let second = until(events, is_pass).pop().unwrap();
    assert!(matches!(first, TrackEvent::Pass { lane: 0, .. }));
    assert!((1_234..=1_236).contains(&(ms(&second) - ms(&first))));
    // The clock is not behind the passes.
    assert!(cu.connection.controller.now() >= second.at());
}

#[test]
fn a_pass_handed_out_twice_counts_once() {
    let fake = FakeCu::new(Settings {
        duplicates: true,
        ..Settings::default()
    });
    let cu = open(&fake);
    settled(&cu);
    fake.pass(2);
    thread::sleep(Duration::from_millis(5));
    fake.pass(2);
    thread::sleep(Duration::from_millis(100));
    let passes = cu.connection.events.try_iter().filter(is_pass).count();
    assert_eq!(passes, 2);
}

#[test]
fn the_older_firmware_and_its_shorter_status_work() {
    let fake = FakeCu::new(Settings {
        version: "5321".into(),
        long_status: false,
        ..Settings::default()
    });
    let cu = open(&fake);
    settled(&cu);
    assert_eq!(
        cu.connection.controller.info().firmware.as_deref(),
        Some("5321")
    );
    fake.pass(6);
    assert!(matches!(
        until(&cu.connection.events, is_pass).pop(),
        Some(TrackEvent::Pass { lane: 5, .. })
    ));
}

#[test]
fn lap_times_go_on_across_the_timers_wrap() {
    let fake = FakeCu::default();
    let cu = open(&fake);
    settled(&cu);
    fake.state().set_timer(u32::MAX - 300);
    fake.pass(1);
    fake.state().set_timer(500);
    fake.pass(1);
    let events = &cu.connection.events;
    let first = until(events, is_pass).pop().unwrap();
    let second = until(events, is_pass).pop().unwrap();
    assert!((801..=803).contains(&(ms(&second) - ms(&first))));
}

#[test]
fn resetting_the_timer_keeps_the_clock_going() {
    let fake = FakeCu::default();
    let cu = open(&fake);
    settled(&cu);
    fake.state().set_timer(500_000);
    fake.pass(1);
    let events = &cu.connection.events;
    let first = until(events, is_pass).pop().unwrap();
    cu.controller.reset_timer();
    wait_for("the reset", || {
        fake.state().received.iter().any(|frame| frame == b"=101")
    });
    thread::sleep(Duration::from_millis(30));
    fake.pass(1);
    let second = until(events, is_pass).pop().unwrap();
    let lap = ms(&second) - ms(&first);
    assert!((30..300).contains(&lap), "{lap}");
}

#[test]
fn the_mask_is_sent_again_after_the_lights_cleared_it() {
    let fake = FakeCu::new(quick());
    let cu = open(&fake);
    settled(&cu);
    cu.controller.set_mask(0b10);
    wait_for("the mask", || fake.state().mask == 0b10);
    fake.press_start_key();
    wait_for("the mask again", || {
        let state = fake.state();
        state.start == 1 && state.mask == 0b10
    });
    let masks = fake
        .state()
        .received
        .iter()
        .filter(|frame| frame.as_slice() == b":202")
        .count();
    assert_eq!(masks, 2);
}

#[test]
fn fuel_and_the_pit_lane_are_reported() {
    let fake = FakeCu::default();
    fake.set_mode(5);
    let cu = open(&fake);
    let events = &cu.connection.events;
    let first = until(events, |event| {
        matches!(event, TrackEvent::Fuel { lane: 5, .. })
    });
    assert!(matches!(
        first[0],
        TrackEvent::FuelMode {
            mode: FuelMode::On,
            pit_lane: true,
            ..
        }
    ));
    fake.pass(1);
    until(events, |event| {
        matches!(
            event,
            TrackEvent::Fuel {
                lane: 0,
                level: 14,
                ..
            }
        )
    });
    fake.enter_pit(1);
    until(events, |event| {
        matches!(
            event,
            TrackEvent::PitLane {
                lane: 0,
                in_pit: true,
                ..
            }
        )
    });
    fake.set_mode(6);
    until(events, |event| {
        matches!(
            event,
            TrackEvent::FuelMode {
                mode: FuelMode::Real,
                ..
            }
        )
    });
}

#[test]
fn sectors_come_from_the_check_lanes() {
    let fake = FakeCu::default();
    let cu = open(&fake);
    settled(&cu);
    fake.sector(3, 2);
    fake.sector(3, 3);
    let events = &cu.connection.events;
    until(events, |event| {
        matches!(
            event,
            TrackEvent::Sector {
                lane: 2,
                sector: 1,
                ..
            }
        )
    });
    until(events, |event| {
        matches!(
            event,
            TrackEvent::Sector {
                lane: 2,
                sector: 2,
                ..
            }
        )
    });
}

#[test]
fn bad_answers_are_got_over() {
    let fake = FakeCu::default();
    let cu = open(&fake);
    settled(&cu);
    fake.fault([
        Fault::BadChecksum,
        Fault::Unknown,
        Fault::Silent,
        Fault::Late(Duration::from_millis(150)),
    ]);
    wait_for("the faults", || fake.state().faults.is_empty());
    fake.pass(4);
    until(&cu.connection.events, |event| {
        matches!(event, TrackEvent::Pass { lane: 3, .. })
    });
    assert_eq!(cu.controller.ended(), None);
}

#[test]
fn a_control_unit_asleep_ends_the_connection() {
    let fake = FakeCu::default();
    let cu = open(&fake);
    settled(&cu);
    fake.state().standby = true;
    until_the_end(&cu.connection.events);
    assert_eq!(cu.controller.ended(), Some(Ended::NoAnswer { missed: 3 }));
}

#[test]
fn a_cable_pulled_ends_the_connection() {
    let fake = FakeCu::default();
    let cu = open(&fake);
    settled(&cu);
    fake.state().gone = true;
    until_the_end(&cu.connection.events);
    assert!(matches!(cu.controller.ended(), Some(Ended::Failed(_))));
}

#[test]
fn nothing_but_a_control_unit_is_taken() {
    let fake = FakeCu::default();
    fake.state().standby = true;
    let error = serial::start_at("fake", fake.serial(), timing()).err();
    assert!(
        matches!(error, Some(crate::OpenError::NoAnswer)),
        "{error:?}"
    );
}

#[test]
fn a_press_waits_for_slow_data_words() {
    let fake = FakeCu::new(Settings {
        program_time: Duration::from_millis(100),
        ..Settings::default()
    });
    let cu = open(&fake);
    settled(&cu);
    cu.controller.program(Program::new(6, 0, 9, 1).unwrap());
    cu.connection.controller.set_drive(Drive::Halted);
    wait_for("the interruption", || fake.start() == 1);
    assert_eq!(fake.state().presses, [Key::Start]);
}
