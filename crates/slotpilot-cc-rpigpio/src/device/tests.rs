use std::sync::MutexGuard;

use slotpilot_cc::{Drive, Lanes};
use slotpilot_cc_wiring::{
    ChaosButton, Input, LaneConfig, Output, RefuelInputs, SpeedTrapInputs, StartLightOutputs,
};

use super::*;
use crate::fake::{BUFFER, FakePi};

const WAIT: Duration = Duration::from_secs(2);

/// [`make_safe`] is for the whole process: the test of it runs alone.
static ALONE: std::sync::RwLock<()> = std::sync::RwLock::new(());

fn low(number: u8) -> Input {
    Input {
        number,
        active: Level::Low,
    }
}

fn output(number: u8, on: Level) -> Output {
    Output { number, on }
}

fn chaos(number: u8, switch: bool) -> ChaosButton {
    ChaosButton {
        input: low(number),
        lane: None,
        switch,
    }
}

/// Two lanes: sensors on 4 and 17 (active low), relays on 22 (on at high)
/// and 5 (on at low); a chaos button on 6, a chaos switch on 13.
fn wiring() -> WiringConfig {
    let mut config = WiringConfig::new(vec![
        LaneConfig::new(low(4), Some(output(22, Level::High))),
        LaneConfig::new(low(17), Some(output(5, Level::Low))),
    ]);
    config.chaos_buttons = vec![chaos(6, false), chaos(13, true)];
    config
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// A connection to fake pins, with no other test calling [`make_safe`].
struct Bench {
    pi: FakePi,
    gpio: RpiGpio,
    _others: std::sync::RwLockReadGuard<'static, ()>,
}

impl Bench {
    fn new(config: WiringConfig) -> Bench {
        Bench::with(FakePi::new(), config)
    }

    fn with(pi: FakePi, config: WiringConfig) -> Bench {
        let others = ALONE.read().unwrap_or_else(|e| e.into_inner());
        let gpio = start(&pi, config).expect("the pins open");
        Bench {
            pi,
            gpio,
            _others: others,
        }
    }

    fn event(&self) -> TrackEvent {
        let events = &self.gpio.connection.events;
        events.recv_timeout(WAIT).expect("an event")
    }

    /// Nothing happens, also after everything had time to settle.
    fn quiet(&self) {
        self.pi.advance(ms(100));
        let events = &self.gpio.connection.events;
        assert_eq!(events.recv_timeout(ms(40)).ok(), None);
    }

    fn ended(&self) -> Ended {
        let events = &self.gpio.connection.events;
        while events.recv_timeout(WAIT).is_ok() {}
        self.gpio.controller.ended().expect("it ended")
    }
}

fn outputs(controller: &RpiGpioController) -> MutexGuard<'_, Outputs> {
    controller.shared.outputs.lock().unwrap()
}

fn micros(at: Timestamp) -> u128 {
    at.since_origin().as_micros()
}

#[test]
fn a_car_over_the_sensor_is_a_pass_and_a_leave_at_the_edges_times() {
    let bench = Bench::new(wiring());
    bench.pi.advance(Duration::from_micros(10_250));
    bench.pi.set(4, false);
    bench.pi.advance(ms(30));
    bench.pi.set(4, true);
    bench.pi.advance(ms(5));
    let TrackEvent::Pass { lane: 0, at } = bench.event() else {
        panic!("a pass expected");
    };
    assert_eq!(micros(at), 10_250);
    let TrackEvent::Leave { lane: 0, at } = bench.event() else {
        panic!("a leave expected");
    };
    assert_eq!(micros(at), 40_250);
    assert_eq!(micros(bench.gpio.controller.now()), 45_250);
}

#[test]
fn short_pulses_are_no_passes() {
    let bench = Bench::new(wiring());
    bench.pi.advance(ms(10));
    bench.pi.set(4, false);
    bench.pi.advance(Duration::from_micros(300));
    bench.pi.set(4, true);
    bench.quiet();
    // A chaos button must hold for longer than a sensor.
    bench.pi.set(6, false);
    bench.pi.advance(ms(15));
    bench.pi.set(6, true);
    bench.quiet();
}

#[test]
fn a_start_button_reports_a_hold_long_enough_once() {
    let mut config = wiring();
    config.start_buttons = vec![low(19)];
    let bench = Bench::new(config);
    assert_eq!(bench.pi.pull(19), Some(Pull::Up));
    bench.pi.advance(ms(10));
    // A short tap is nothing.
    bench.pi.set(19, false);
    bench.pi.advance(ms(300));
    bench.pi.set(19, true);
    bench.quiet();
    bench.pi.set(19, false);
    bench.pi.advance(ms(600));
    bench.pi.advance(ms(600));
    let at = Timestamp::from_millis(10 + 300 + 100 + 1_000);
    assert_eq!(bench.event(), TrackEvent::StartButton { button: 0, at });
    bench.quiet();
}

#[test]
fn a_ready_button_reports_each_press_once_settled() {
    let mut config = wiring();
    config.ready_buttons = vec![slotpilot_cc_wiring::ReadyButton {
        input: low(19),
        lane: 1,
    }];
    let bench = Bench::new(config);
    assert_eq!(bench.pi.pull(19), Some(Pull::Up));
    bench.pi.advance(ms(10));
    bench.pi.set(19, false);
    bench.pi.advance(ms(100));
    assert!(matches!(bench.event(), TrackEvent::Ready { lane: 1, .. }));
    // Released, and a bounce on release is no press.
    bench.pi.set(19, true);
    bench.pi.advance(ms(2));
    bench.pi.set(19, false);
    bench.pi.advance(ms(2));
    bench.pi.set(19, true);
    bench.pi.advance(ms(300));
    bench.quiet();
    bench.pi.set(19, false);
    bench.pi.advance(ms(100));
    assert!(matches!(bench.event(), TrackEvent::Ready { lane: 1, .. }));
    bench.quiet();
}
#[test]
fn a_chaos_button_reports_its_press_and_a_switch_both_ways() {
    let bench = Bench::new(wiring());
    bench.pi.advance(ms(10));
    bench.pi.set(6, false);
    bench.pi.advance(ms(30));
    let at = Timestamp::from_millis(10);
    assert_eq!(
        bench.event(),
        TrackEvent::Chaos {
            lanes: Lanes::NONE,
            at
        }
    );
    bench.pi.set(6, true);
    bench.quiet();
    bench.pi.set(13, false);
    bench.pi.advance(ms(30));
    let switched = |event| match event {
        TrackEvent::ChaosSwitch { on, .. } => on,
        other => panic!("a switch expected, not {other:?}"),
    };
    assert!(switched(bench.event()));
    bench.pi.set(13, true);
    bench.pi.advance(ms(30));
    assert!(!switched(bench.event()));
}

#[test]
fn a_chaos_switch_on_from_the_start_is_reported() {
    let pi = FakePi::new();
    pi.set(13, false);
    let bench = Bench::with(pi, wiring());
    assert!(matches!(
        bench.event(),
        TrackEvent::ChaosSwitch { on: true, .. }
    ));
}

#[test]
fn every_input_of_a_lane_is_reported() {
    let mut config = wiring();
    config.lanes[0].refuel = Some(RefuelInputs::Sensor(low(18)));
    config.lanes[0].timing_points = vec![None, Some(low(19))];
    config.lanes[0].speed_trap = Some(SpeedTrapInputs {
        entry: low(20),
        exit: low(21),
    });
    let bench = Bench::new(config);
    bench.pi.advance(ms(5));
    for pin in [18, 19, 20, 21] {
        bench.pi.set(pin, false);
        bench.pi.advance(ms(2));
    }
    let at = Timestamp::from_millis;
    assert_eq!(
        [bench.event(), bench.event(), bench.event()],
        [
            TrackEvent::RefuelEnter { lane: 0, at: at(5) },
            TrackEvent::Sector {
                lane: 0,
                sector: 2,
                at: at(7)
            },
            TrackEvent::SpeedTrap {
                lane: 0,
                entered: at(9),
                at: at(11)
            },
        ]
    );
}

/// The first lane's start/finish sensor is also the exit of its refuel
/// zone, which begins at pin 18, and a chaos and a start button.
fn shared_wiring() -> WiringConfig {
    let mut config = wiring();
    config.lanes[0].refuel = Some(RefuelInputs::Zone {
        entry: low(18),
        exit: low(4),
    });
    config.chaos_buttons.push(chaos(4, false));
    config.start_buttons = vec![low(4)];
    config
}

#[test]
fn an_input_with_several_roles_reports_each() {
    let bench = Bench::new(shared_wiring());
    assert_eq!(bench.pi.pull(4), Some(Pull::Up));
    bench.pi.advance(ms(5));
    // Shorter than a button's debounce, long enough for a sensor's.
    bench.pi.set(4, false);
    bench.pi.advance(ms(5));
    let at = Timestamp::from_millis(5);
    assert_eq!(
        [bench.event(), bench.event(), bench.event()],
        [
            TrackEvent::RefuelExit { lane: 0, at },
            TrackEvent::Pass { lane: 0, at },
            TrackEvent::Chaos {
                lanes: Lanes::NONE,
                at
            },
        ]
    );
    bench.pi.advance(ms(1_100));
    let at = Timestamp::from_millis(1_005);
    assert_eq!(bench.event(), TrackEvent::StartButton { button: 0, at });
}

#[test]
fn an_input_is_pulled_for_its_first_role() {
    let mut config = wiring();
    config.chaos_buttons = vec![ChaosButton {
        input: Input {
            number: 4,
            active: Level::High,
        },
        lane: None,
        switch: false,
    }];
    let bench = Bench::new(config);
    assert_eq!(bench.pi.pull(4), Some(Pull::Up));
}

#[test]
fn an_overflow_on_a_shared_input_ends_the_stop_but_invents_no_pass() {
    let mut config = shared_wiring();
    config.chaos_buttons.pop();
    config.start_buttons.clear();
    let bench = Bench::new(config);
    bench.pi.advance(ms(10));
    bench.pi.set_unseen(4, false);
    // The next edge, of any input, tells that one is missing.
    bench.pi.set(6, false);
    bench.pi.set(6, true);
    for _ in 0..100 {
        bench.pi.advance(ms(1));
        thread::sleep(ms(1));
    }
    assert!(matches!(
        bench.event(),
        TrackEvent::RefuelExit { lane: 0, .. }
    ));
    bench.quiet();
}

#[test]
fn a_lost_release_does_not_leave_a_chaos_switch_on() {
    let bench = Bench::new(wiring());
    bench.pi.advance(ms(10));
    bench.pi.set(13, false);
    bench.pi.advance(ms(30));
    bench.event();
    bench.pi.set_unseen(13, true);
    bench.quiet();
    // The next edge, of any input, tells that one is missing.
    bench.pi.set(6, false);
    bench.pi.set(6, true);
    for _ in 0..100 {
        bench.pi.advance(ms(1));
        thread::sleep(ms(1));
    }
    assert!(matches!(
        bench.event(),
        TrackEvent::ChaosSwitch { on: false, .. }
    ));
}

#[test]
fn an_overflow_frees_the_sensors_but_invents_no_pass() {
    let bench = Bench::new(wiring());
    bench.pi.advance(ms(10));
    bench.pi.set(17, false);
    bench.pi.advance(ms(5));
    assert!(matches!(bench.event(), TrackEvent::Pass { lane: 1, .. }));
    // Lane 2's car leaves and lane 1's arrives unseen.
    bench.pi.set_unseen(17, true);
    bench.pi.set_unseen(4, false);
    bench.pi.set(6, false);
    bench.pi.set(6, true);
    let seen = bench.gpio.controller.clone();
    for _ in 0..100 {
        bench.pi.advance(ms(1));
        thread::sleep(ms(1));
    }
    assert!(matches!(bench.event(), TrackEvent::Leave { lane: 1, .. }));
    assert!(!is_high(seen.inputs(), 4), "shown all the same");
    bench.quiet();
    // It counts again from its next pass on.
    bench.pi.set(4, true);
    bench.pi.advance(ms(5));
    assert!(matches!(bench.event(), TrackEvent::Leave { lane: 0, .. }));
    bench.pi.set(4, false);
    bench.pi.advance(ms(5));
    assert!(matches!(bench.event(), TrackEvent::Pass { lane: 0, .. }));
}

#[test]
fn a_storm_on_one_input_loses_no_release_of_another() {
    let bench = Bench::new(wiring());
    bench.pi.advance(ms(10));
    bench.pi.set(13, false);
    bench.pi.advance(ms(30));
    bench.event();
    {
        // More edges than the kernel keeps, while nobody reads.
        let _stuck = outputs(&bench.gpio.controller);
        thread::sleep(ms(20));
        bench.pi.set(13, true);
        for _ in 0..BUFFER {
            bench.pi.set(4, false);
            bench.pi.set(4, true);
        }
    }
    for _ in 0..100 {
        bench.pi.advance(ms(1));
        thread::sleep(ms(1));
    }
    assert!(matches!(
        bench.event(),
        TrackEvent::ChaosSwitch { on: false, .. }
    ));
    let lost = bench.gpio.inputs.try_iter();
    assert!(
        lost.into_iter()
            .any(|event| matches!(event, InputEvent::EventsLost { .. }))
    );
}

#[test]
fn inputs_are_pulled_to_their_idle_level() {
    let mut config = WiringConfig::new(vec![
        LaneConfig::new(low(2), None),
        LaneConfig::new(
            Input {
                number: 3,
                active: Level::High,
            },
            None,
        ),
        LaneConfig::new(
            Input {
                number: 4,
                active: Level::High,
            },
            None,
        ),
    ]);
    config.chaos_buttons = vec![chaos(6, false)];
    let bench = Bench::new(config);
    assert_eq!(bench.pi.pull(2), Some(Pull::Up));
    assert_eq!(bench.pi.pull(3), Some(Pull::None), "fixed on the board");
    assert_eq!(bench.pi.pull(4), Some(Pull::Down));
    assert_eq!(bench.pi.pull(6), Some(Pull::Up));
}

#[test]
fn power_and_lights_switch_the_outputs_at_once() {
    let mut config = wiring();
    config.start_lights = vec![StartLightOutputs {
        red: vec![output(23, Level::High), output(24, Level::High)],
        green: Some(output(25, Level::High)),
        yellow: None,
        ..StartLightOutputs::default()
    }];
    let bench = Bench::new(config);
    let controller = &bench.gpio.controller;
    let level = |pin| bench.pi.output(pin).unwrap();
    assert_eq!((level(22), level(5)), (false, true), "off at first");
    assert_eq!(bench.pi.output_pull(22), Some(Pull::Down));
    assert_eq!(bench.pi.output_pull(5), Some(Pull::Up));
    controller.set_power(&[true, true]);
    assert_eq!((level(22), level(5)), (true, false));
    controller.set_power(&[false, true]);
    assert_eq!((level(22), level(5)), (false, false));
    controller.set_lights(Lights::f1(1, false, true));
    assert_eq!((level(23), level(24), level(25)), (true, false, false));
    controller.set_drive(Drive::Halted);
    let io = controller.io().unwrap();
    assert_eq!((io.inputs.len(), io.outputs.len()), (27, 27));
    assert!(io.outputs[22] && !io.outputs[23]);
    assert!(io.inputs[3], "an idle sensor is high");
}

#[test]
fn the_outputs_are_off_after_a_close() {
    let bench = Bench::new(wiring());
    bench.gpio.controller.set_power(&[true, true]);
    bench.gpio.controller.close();
    assert_eq!(bench.pi.output(22), Some(false));
    assert_eq!(bench.pi.output(5), Some(true));
    assert!(bench.pi.is_free());
    assert_eq!(bench.ended(), Ended::Closed);
    // Nothing comes back on.
    bench.gpio.controller.set_power(&[true, true]);
    assert_eq!(bench.pi.output(22), Some(false));
    drop(start(&bench.pi, wiring()).expect("the pins are free again"));
}

#[test]
fn the_outputs_are_off_once_nobody_holds_the_controller() {
    let Bench {
        pi, gpio, _others, ..
    } = Bench::new(wiring());
    gpio.controller.set_power(&[true, true]);
    let RpiGpio {
        connection: Connection { controller, events },
        controller: own,
        ..
    } = gpio;
    drop((controller, own));
    while events.recv_timeout(WAIT).is_ok() {}
    assert_eq!(pi.output(22), Some(false));
    assert!(pi.is_free());
}

#[test]
fn the_outputs_are_off_after_a_panic() {
    let bench = Bench::new(wiring());
    bench.gpio.controller.set_power(&[true, true]);
    bench.pi.panic_next();
    assert!(matches!(bench.ended(), Ended::Failed(_)));
    assert_eq!(bench.pi.output(22), Some(false));
    assert!(bench.pi.is_free());
}

#[test]
fn pins_that_fail_end_the_connection() {
    let bench = Bench::new(wiring());
    bench.pi.break_down();
    assert!(matches!(bench.ended(), Ended::Failed(_)));
}

#[test]
fn every_connection_is_made_safe_before_the_process_ends() {
    let _alone = ALONE.write().unwrap_or_else(|e| e.into_inner());
    let pi = FakePi::new();
    let gpio = start(&pi, wiring()).unwrap();
    gpio.controller.set_power(&[true, true]);
    assert_eq!(pi.output(22), Some(true));
    make_safe();
    assert_eq!(pi.output(22), Some(false));
    gpio.controller.set_power(&[true, true]);
    assert_eq!(pi.output(22), Some(false), "nothing comes back on");
}

#[test]
fn pins_that_cannot_be_used_are_refused_by_name() {
    let refused = |pi: &FakePi, config| start(pi, config).err().expect("refused");
    let pi = FakePi::new();
    pi.take(17, "spi0 CS0");
    assert!(matches!(
        refused(&pi, wiring()),
        OpenError::InUse { pin: 17, by } if by == "spi0 CS0"
    ));
    let pi = FakePi::new();
    for pin in [1, 28] {
        assert!(matches!(
            refused(&pi, WiringConfig::new(vec![LaneConfig::new(low(pin), None)])),
            OpenError::Config(ConfigError::NoSuchInput(n)) if n == pin
        ));
    }
    let relay = Some(output(1, Level::High));
    assert!(matches!(
        refused(&pi, WiringConfig::new(vec![LaneConfig::new(low(4), relay)])),
        OpenError::Config(ConfigError::NoSuchOutput(1))
    ));
    let both = Some(output(4, Level::High));
    assert!(matches!(
        refused(&pi, WiringConfig::new(vec![LaneConfig::new(low(4), both)])),
        OpenError::Twice(4)
    ));
    pi.deny();
    assert!(matches!(refused(&pi, wiring()), OpenError::Access(_)));
}

fn test_wiring(setup: PinSetup) -> WiringConfig {
    let mut config = WiringConfig::new(Vec::new());
    config.pin_setup = setup;
    config
}

#[test]
fn a_test_sets_up_the_free_pins_without_a_second_job() {
    let pi = FakePi::new();
    pi.take(18, "pwm");
    let bench = Bench::with(pi, test_wiring(PinSetup::Every));
    let setup = bench.gpio.controller.setup();
    assert_eq!(setup[&4], PinMode::Input(Pull::Up));
    for pin in [2, 8, 14, 18] {
        assert!(!setup.contains_key(&pin), "GPIO {pin}");
    }
    assert_eq!(setup.len(), 26 - 9 - 1);
}

#[test]
fn a_test_waits_for_the_pins_the_service_still_has() {
    // The race's connection is still closing: its pins are not left off as
    // those of another program are.
    let _others = ALONE.read().unwrap_or_else(|e| e.into_inner());
    let pi = FakePi::running();
    let race = start(
        &pi,
        test_wiring(PinSetup::Chosen([(17, PinMode::Output)].into())),
    )
    .unwrap();
    let test = || start(&pi, test_wiring(PinSetup::Every));
    assert!(matches!(test(), Err(OpenError::InUse { pin: 17, .. })));
    race.controller.close();
    assert!(test().unwrap().controller.setup().contains_key(&17));
}

#[test]
fn a_test_sets_up_the_pins_chosen_and_their_outputs() {
    let chosen =
        |pins: &[(u8, PinMode)]| test_wiring(PinSetup::Chosen(pins.iter().copied().collect()));
    let config = chosen(&[
        (2, PinMode::Input(Pull::Up)),
        (9, PinMode::Output),
        (10, PinMode::Off),
    ]);
    let bench = Bench::new(config);
    let controller = &bench.gpio.controller;
    assert_eq!(controller.setup().len(), 2);
    assert_eq!(bench.pi.output(9), Some(false));
    controller.set_outputs(Some(BTreeMap::from([(9, true), (2, true)])));
    assert_eq!(bench.pi.output(9), Some(true));
    controller.set_outputs(None);
    assert_eq!(bench.pi.output(9), Some(false));
    assert!(matches!(
        start(&FakePi::new(), chosen(&[(3, PinMode::Input(Pull::Down))])),
        Err(OpenError::NoPullDown(3))
    ));
}

#[test]
fn the_clock_is_sampled_whenever_asked() {
    let bench = Bench::with(FakePi::running(), wiring());
    let controller = &bench.gpio.controller;
    let before = controller.now();
    let sample = controller.clock_sample().expect("a sample");
    assert!(sample.device >= before && sample.device <= controller.now());
    assert!(sample.round_trip() < ms(50));
}

#[test]
fn the_clock_goes_on_when_the_trackers_count_wraps() {
    let bench = Bench::new(wiring());
    // 32 bits of microseconds are some 71 minutes.
    for _ in 0..10 {
        bench.pi.advance(Duration::from_secs(600));
        thread::sleep(ms(20));
    }
    bench.pi.set(4, false);
    bench.pi.advance(ms(5));
    let at = Timestamp::from_millis(6_000_000);
    assert_eq!(bench.event(), TrackEvent::Pass { lane: 0, at });
}

#[test]
fn the_controller_says_what_it_is() {
    let bench = Bench::new(wiring());
    let info = bench.gpio.controller.info();
    assert_eq!(info.device_id.as_deref(), Some("rpi-gpio"));
    assert_eq!(info.pins.len(), 26);
    assert!(info.features.lane_power && info.features.chaos);
}
