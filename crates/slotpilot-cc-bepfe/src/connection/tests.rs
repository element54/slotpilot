//! The connection against the fake box, on real threads. What depends on
//! time is tested without it in `host` and `clock`.

use std::sync::MutexGuard;

use slotpilot_cc_wiring::{Input, LaneConfig, Level, Output, Tap, Traffic};

use super::*;
use crate::fake::{FakeBox, FakeState};

/// Longer than anything takes, also on a busy machine.
const WAIT: Duration = Duration::from_secs(20);

/// Two lanes on inputs and relays 1 and 2.
fn config() -> WiringConfig {
    let lane = |number| {
        LaneConfig::new(
            Input {
                number,
                active: Level::Low,
            },
            Some(Output {
                number,
                on: Level::Low,
            }),
        )
    };
    WiringConfig::new(vec![lane(1), lane(2)])
}

/// Never lost or given up because the machine is busy.
fn patient() -> Timing {
    Timing {
        answer: WAIT,
        silence: WAIT,
        ..Timing::default()
    }
}

fn options() -> Options {
    Options {
        timing: patient(),
        ..Options::default()
    }
}

type State = Arc<Mutex<FakeState>>;

fn lock(state: &State) -> MutexGuard<'_, FakeState> {
    state.lock_or_recover()
}

fn opened(options: Options, prepare: impl FnOnce(&mut FakeState)) -> (Bepfe, State) {
    let (port, state) = FakeBox::new();
    prepare(&mut lock(&state));
    let bepfe = start_at("COM7", port, config(), options).unwrap();
    (bepfe, state)
}

/// Waits until `condition` holds.
fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let until = Instant::now() + WAIT;
    while !condition() {
        assert!(Instant::now() < until, "{what} did not happen in time");
        thread::sleep(Duration::from_millis(1));
    }
}

fn next(bepfe: &Bepfe) -> TrackEvent {
    bepfe.connection.events.recv_timeout(WAIT).unwrap()
}

/// The error of an opening that must fail.
fn refused(state: impl FnOnce(&mut FakeState), config: WiringConfig, timing: Timing) -> OpenError {
    let (port, fake) = FakeBox::new();
    state(&mut lock(&fake));
    let options = Options {
        timing,
        ..Options::default()
    };
    match start(port, config, options) {
        Ok(_) => panic!("it opened"),
        Err(e) => {
            // Nothing was switched.
            assert_eq!(lock(&fake).writes, Vec::<String>::new());
            e
        }
    }
}

#[test]
fn opening_tells_what_the_box_has_and_switches_every_relay_off() {
    let (bepfe, state) = opened(options(), |state| state.relays = 4);
    let info = bepfe.controller.info();
    assert_eq!((info.inputs, info.outputs), (Some(8), Some(4)));
    assert_eq!(info.device_id.as_deref(), Some("bepfe:COM7"));
    assert_eq!(info.pins.len(), 8);
    assert!(info.pins[3].input && info.pins[3].output);
    assert!(info.pins[4].input && !info.pins[4].output);
    assert!(info.features.lane_power);
    assert!(!info.features.start_lights);
    let state = lock(&state);
    assert_eq!(state.relays_on, 0);
    assert_eq!(state.lights, Vec::<u8>::new());
}

#[test]
fn a_box_that_does_not_answer_is_refused() {
    let short = Timing {
        answer: Duration::from_millis(20),
        ..Timing::default()
    };
    let error = refused(|state| state.silent = true, config(), short);
    assert!(matches!(error, OpenError::NoAnswer), "{error:?}");
    assert_eq!(error.to_string(), "the box does not answer");
}

#[test]
fn a_wiring_the_box_has_no_pins_for_is_refused() {
    let error = refused(|state| state.inputs = 1, config(), patient());
    assert!(
        matches!(error, OpenError::Config(ConfigError::NoSuchInput(2))),
        "{error:?}"
    );
    let error = refused(|state| state.relays = 1, config(), patient());
    assert!(
        matches!(error, OpenError::Config(ConfigError::NoSuchOutput(2))),
        "{error:?}"
    );
    let mut button = config();
    button.start_buttons = vec![Input {
        number: 5,
        active: Level::Low,
    }];
    let error = refused(|_| {}, button, patient());
    assert!(
        matches!(error, OpenError::Unsupported(Unsupported::Button)),
        "{error:?}"
    );
}

#[test]
fn a_missing_port_fails_cleanly() {
    let error = open("no-such-port", config(), Options::default()).err();
    assert!(matches!(error, Some(OpenError::Port(_))), "{error:?}");
}

#[test]
fn passes_keep_the_boxs_times() {
    // Bytes in ones and twos, as a slow line gives them.
    let (bepfe, state) = opened(options(), |state| state.chunk = 2);
    {
        let mut state = lock(&state);
        let now = state.now();
        state.pass_at(1, now);
        state.pass_at(2, now + 7);
        state.pass_at(1, now + 1_234);
    }
    let TrackEvent::Pass { lane: 0, at } = next(&bepfe) else {
        panic!("no pass on lane 1");
    };
    assert_eq!(next(&bepfe), TrackEvent::Leave { lane: 0, at });
    let after = |ms| at + Duration::from_millis(ms);
    let expected = [
        TrackEvent::Pass {
            lane: 1,
            at: after(7),
        },
        TrackEvent::Leave {
            lane: 1,
            at: after(7),
        },
        TrackEvent::Pass {
            lane: 0,
            at: after(1_234),
        },
        TrackEvent::Leave {
            lane: 0,
            at: after(1_234),
        },
    ];
    for event in expected {
        assert_eq!(next(&bepfe), event);
    }
    assert!(bepfe.controller.now() >= after(1_234));
    assert_eq!(bepfe.controller.clock_sample(), None);
}

#[test]
fn an_input_shows_active_after_a_pass() {
    let (bepfe, state) = opened(options(), |_| {});
    assert_eq!(bepfe.controller.io().unwrap().inputs, [false; 8]);
    lock(&state).pass(6);
    // The input has no lane; it is only seen as an input change.
    let change = bepfe.inputs.recv_timeout(WAIT).unwrap();
    assert!(matches!(
        change,
        InputEvent::InputsChanged {
            inputs: 0b10_0000,
            ..
        }
    ));
    wait_for("the pass being kept", || {
        bepfe.controller.shared.passed.lock_or_recover()[5].is_some()
    });
    wait_for("the input going back", || {
        !bepfe.controller.io().unwrap().inputs[5]
    });
}

#[test]
fn lane_power_is_switched_as_the_variant_says() {
    for (variant, off_and_on) in [
        (RelayVariant::Standard, "B10;"),
        (RelayVariant::Classic, "B0;B2;"),
    ] {
        let options = Options {
            relays: variant,
            ..options()
        };
        let (bepfe, state) = opened(options, |state| state.variant = variant);
        bepfe.controller.set_power(&[true, true]);
        wait_for("power on", || lock(&state).relays_on == 0b11);
        lock(&state).writes.clear();
        bepfe.controller.set_power(&[false, true]);
        wait_for("lane 1 off", || lock(&state).relays_on == 0b10);
        wait_for("the levels", || bepfe.controller.outputs() == 0b10);
        // In one write, maybe with the request that was due.
        let writes = lock(&state).writes.clone();
        assert_eq!(writes.len(), 1, "{writes:?}");
        assert_eq!(writes[0].trim_end_matches("GI;"), off_and_on);
        assert_eq!(
            bepfe.controller.io().unwrap().outputs[..3],
            [false, true, false]
        );
    }
}

#[test]
fn a_relay_that_was_not_switched_off_is_switched_off_later() {
    let quick = Options {
        timing: Timing {
            ask: Duration::from_millis(20),
            ..patient()
        },
        ..Options::default()
    };
    let (bepfe, state) = opened(quick, |_| {});
    bepfe.controller.set_power(&[true, true]);
    wait_for("power on", || lock(&state).relays_on == 0b11);
    lock(&state).refusing = 20;
    bepfe.controller.set_power(&[false, false]);
    wait_for("power off", || lock(&state).relays_on == 0);
    let refused = bepfe.notices.recv_timeout(WAIT).unwrap();
    assert!(matches!(refused, Notice::Refused(_)), "{refused:?}");
}

#[test]
fn relays_can_be_switched_directly() {
    let (bepfe, state) = opened(options(), |_| {});
    bepfe.controller.set_outputs(Some(0b1000_0000));
    wait_for("relay 8", || lock(&state).relays_on == 0b1000_0000);
    bepfe.controller.set_outputs(None);
    wait_for("relay 8 off", || lock(&state).relays_on == 0);
}

#[test]
fn the_start_light_follows_the_reds() {
    let options = Options {
        start_light: StartLight::FiveReds,
        ..options()
    };
    let (bepfe, state) = opened(options, |_| {});
    assert!(bepfe.controller.info().features.start_lights);
    for red in [1, 2, 0] {
        bepfe
            .controller
            .set_lights(Lights::f1(red, red == 0, false));
        wait_for("the light", || lock(&state).lights.last() == Some(&red));
    }
    assert_eq!(lock(&state).lights, [1, 2, 0]);
}

#[test]
fn the_bridge_is_told_when_open_and_when_it_changes() {
    let quick = Options {
        timing: Timing {
            ask: Duration::from_millis(5),
            ..patient()
        },
        ..Options::default()
    };
    let (bepfe, state) = opened(quick, |state| state.bridge = 1);
    assert!(bepfe.controller.power_bypassed());
    assert_eq!(
        bepfe.notices.recv_timeout(WAIT).unwrap(),
        Notice::Bridged(true)
    );
    lock(&state).bridge = 0;
    assert_eq!(
        bepfe.notices.recv_timeout(WAIT).unwrap(),
        Notice::Bridged(false)
    );
    assert!(!bepfe.controller.power_bypassed());
}

#[test]
fn unknown_messages_are_handed_on() {
    let (bepfe, state) = opened(options(), |_| {});
    lock(&state).say("CS=1;");
    assert_eq!(
        bepfe.notices.recv_timeout(WAIT).unwrap(),
        Notice::Unknown(b"CS=1".to_vec())
    );
}

/// Waits for the end of the events and returns why the connection ended.
fn end(bepfe: &Bepfe) -> Ended {
    let until = Instant::now() + WAIT;
    while bepfe.connection.events.recv_timeout(WAIT).is_ok() {
        assert!(Instant::now() < until, "the connection goes on");
    }
    bepfe.controller.ended().expect("noted before the end")
}

#[test]
fn a_box_that_falls_silent_is_lost() {
    let short = Options {
        timing: Timing {
            ask: Duration::from_millis(5),
            silence: Duration::from_millis(50),
            ..patient()
        },
        ..Options::default()
    };
    let (bepfe, state) = opened(short, |_| {});
    lock(&state).silent = true;
    assert!(matches!(end(&bepfe), Ended::NoAnswer { missed } if missed > 1));
}

#[test]
fn a_pulled_cable_is_a_lost_connection() {
    let (bepfe, state) = opened(options(), |_| {});
    lock(&state).unplugged = true;
    assert_eq!(end(&bepfe), Ended::Failed("the cable is unplugged".into()));
}

#[test]
fn closing_sends_nothing_and_frees_the_port() {
    let (bepfe, state) = opened(options(), |_| {});
    bepfe.controller.set_power(&[true, true]);
    wait_for("power on", || lock(&state).relays_on == 0b11);
    let writes = lock(&state).writes.len();
    bepfe.controller.close();
    assert_eq!(bepfe.controller.ended(), Some(Ended::Closed));
    let state_now = lock(&state);
    assert_eq!(
        (state_now.relays_on, state_now.writes.len()),
        (0b11, writes)
    );
    drop(state_now);
    // Only the test holds the box now, no port.
    assert_eq!(Arc::strong_count(&state), 1);
}

#[test]
fn the_bytes_can_be_watched() {
    let (port, _state) = FakeBox::new();
    let (sink, traffic) = mpsc::channel();
    let tap = Tap::new(port, move |bytes| {
        let _ = sink.send(bytes);
    });
    let _bepfe = start(tap, config(), options()).unwrap();
    assert_eq!(
        traffic.recv_timeout(WAIT).unwrap(),
        Traffic::Sent(b"GI;".to_vec())
    );
}

/// A port that takes a few bytes at a time, and sometimes none.
struct Slow {
    written: Vec<u8>,
    turns: usize,
}

impl Write for Slow {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.turns += 1;
        match self.turns % 3 {
            0 => Ok(0),
            1 => Err(ErrorKind::TimedOut.into()),
            _ => {
                let n = bytes.len().min(5);
                self.written.extend_from_slice(&bytes[..n]);
                Ok(n)
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_write_goes_on_where_the_port_gave_up() {
    let mut port = Slow {
        written: Vec::new(),
        turns: 0,
    };
    send(&mut port, b"B10;B20;B30;B40;").unwrap();
    assert_eq!(port.written, b"B10;B20;B30;B40;");
}
