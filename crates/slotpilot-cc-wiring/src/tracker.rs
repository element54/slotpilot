//! Turns input samples into lane passes and button presses.
//!
//! Wired controllers report changes of their input state, not passes.
//! Each connector turns what its controller reports into [`Sample`]s; the
//! tracker compares each sample's input state with the previous one and
//! reports what changed on the configured inputs.

use std::time::Duration;

use slotpilot_cc::{Lanes, TrackEvent};
use slotpilot_core::Timestamp;

use crate::clock::ControllerClock;
use crate::config::{
    ChaosButton, Input, Inputs, ReadyButton, RefuelInputs, SpeedTrapInputs, WiringConfig,
};

/// The lanes of chaos button `button` of `config`, and whether it is a
/// switch. An input listed for several lanes is one button of them all: of
/// its entries of one kind, which change together, only the first gives the
/// lanes (none if it is listed without a lane alone), the others `None`, so
/// that a press is one event.
fn chaos_input(config: &WiringConfig, button: usize) -> Option<(Lanes, bool)> {
    let buttons = &config.chaos_buttons;
    let own = buttons.get(button)?;
    let same = |other: &ChaosButton| other.input == own.input && other.switch == own.switch;
    if buttons[..button].iter().any(same) {
        return None;
    }
    let shared = buttons.iter().filter(|other| same(other));
    Some((shared.filter_map(|other| other.lane).collect(), own.switch))
}

/// The track event that `event` is for the service, if any: passes, freed
/// sensors, timing points, speed traps, refuel points, chaos buttons and
/// switches and ready buttons as `config` wires them, and start buttons
/// held. A chaos input of several lanes gives one event with them all.
pub fn track_event(event: InputEvent, config: &WiringConfig) -> Option<TrackEvent> {
    match event {
        InputEvent::Pass { lane, at } => Some(TrackEvent::Pass { lane, at }),
        InputEvent::SensorFree { lane, at } => Some(TrackEvent::Leave { lane, at }),
        InputEvent::TimingPoint { lane, point, at } => Some(TrackEvent::Sector {
            lane,
            sector: point,
            at,
        }),
        InputEvent::SpeedTrap { lane, entered, at } => {
            Some(TrackEvent::SpeedTrap { lane, entered, at })
        }
        InputEvent::RefuelEnter { lane, at } => Some(TrackEvent::RefuelEnter { lane, at }),
        InputEvent::RefuelExit { lane, at } => Some(TrackEvent::RefuelExit { lane, at }),
        InputEvent::ChaosPressed { button, at } => {
            chaos_input(config, button).map(|(lanes, switch)| {
                if switch {
                    let on = true;
                    TrackEvent::ChaosSwitch { lanes, on, at }
                } else {
                    TrackEvent::Chaos { lanes, at }
                }
            })
        }
        InputEvent::ChaosReleased { button, at } => chaos_input(config, button)
            .filter(|(_, switch)| *switch)
            .map(|(lanes, _)| TrackEvent::ChaosSwitch {
                lanes,
                on: false,
                at,
            }),
        InputEvent::StartPressed { button, at } => Some(TrackEvent::StartButton { button, at }),
        InputEvent::ReadyPressed { button, at } => {
            config
                .ready_buttons
                .get(button)
                .map(|button| TrackEvent::Ready {
                    lane: button.lane,
                    at,
                })
        }
        _ => None,
    }
}

/// One report of a controller's inputs, on its own clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// The controller clock when it answered, in ticks.
    pub polled_at: u32,
    /// The controller clock when the inputs changed, in ticks; for a
    /// sample without an event, when they were read.
    pub happened_at: u32,
    /// The state of all inputs: input `n` is bit `n - 1`.
    pub inputs: Inputs,
    /// Whether the inputs changed to this state (an event), or this is
    /// only the current state with nothing new buffered.
    pub event: bool,
    /// Events the controller dropped before this one.
    pub lost: u8,
}

/// Something a wired controller reported, on the controller clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    /// A car reached the start/finish sensor of `lane` (counting from 0).
    Pass { lane: usize, at: Timestamp },
    /// The start/finish sensor of `lane` is free again. Between
    /// [`InputEvent::Pass`] and this, a car stands on the sensor, which is
    /// also the refuel point.
    SensorFree { lane: usize, at: Timestamp },
    /// A car passed timing point `point` (counting from 1) of `lane`.
    TimingPoint {
        lane: usize,
        point: usize,
        at: Timestamp,
    },
    /// A car passed the second sensor of the speed trap of `lane` at `at`,
    /// having passed the first at `entered`.
    SpeedTrap {
        lane: usize,
        entered: Timestamp,
        at: Timestamp,
    },
    /// The car of `lane` reached its refuel point apart from start/finish:
    /// its refuel sensor became active, or it passed the entry of its
    /// refuel zone.
    RefuelEnter { lane: usize, at: Timestamp },
    /// The car of `lane` left its refuel point: its refuel sensor is free
    /// again, or it passed the exit of its refuel zone.
    RefuelExit { lane: usize, at: Timestamp },
    /// Chaos button `button` (position in the configured list) was pressed.
    ChaosPressed { button: usize, at: Timestamp },
    /// Chaos button `button` was released.
    ChaosReleased { button: usize, at: Timestamp },
    /// Start button `button` (position in the configured list) has been
    /// held for the wiring's hold time, which it reached at `at`. Once per
    /// hold: it fires again only after it was released.
    StartPressed { button: usize, at: Timestamp },
    /// Ready button `button` (position in the configured list) was
    /// pressed at `at`, after it had been released for at least
    /// [`READY_RELEASE`]: once per press, a bouncing contact included.
    ReadyPressed { button: usize, at: Timestamp },
    /// The raw state of all inputs changed: input `n` is bit `n - 1`.
    /// Meant for showing inputs live while wiring a track.
    InputsChanged { inputs: Inputs, at: Timestamp },
    /// The controller dropped `count` events because its buffer was full.
    EventsLost { count: u8 },
}

/// Where the hold of a start button stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StartHold {
    /// Released: the next press may fire.
    Released,
    /// Held since then, not long enough yet.
    Since(Timestamp),
    /// Fired in this hold, or held already when the inputs were first
    /// read: it counts again once released.
    Spent,
}

/// How long a ready button must have been released before a press counts:
/// a contact bouncing when pressed or released makes no second press,
/// which would take the ready back.
pub const READY_RELEASE: Duration = Duration::from_millis(50);

/// Where a ready button stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadyLatch {
    /// Pressed: it counts again once released.
    Pressed,
    /// Released since then; `None`: since before the tracker knew it.
    Released(Option<Timestamp>),
}

/// Keeps the last known input state and the controller clock.
#[derive(Debug, Clone)]
pub struct Tracker {
    /// By lane; `None` for a lane without a start/finish sensor here.
    sensors: Vec<Option<Input>>,
    /// By lane; a zone entered and left at one and the same input is a
    /// refuel sensor.
    refuel: Vec<Option<RefuelInputs>>,
    /// By lane, by timing point; `None` for one on another device.
    timing_points: Vec<Vec<Option<Input>>>,
    /// By lane.
    speed_traps: Vec<Option<SpeedTrapInputs>>,
    /// By lane: when the car passed the first sensor of the speed trap,
    /// until it passes the second.
    trap_entered: Vec<Option<Timestamp>>,
    chaos_buttons: Vec<Input>,
    /// By chaos button: whether it is a switch.
    chaos_switches: Vec<bool>,
    /// How long a chaos button must hold a new level before it counts.
    chaos_settle: Duration,
    /// By chaos button: whether it counts as pressed.
    chaos_pressed: Vec<bool>,
    /// By chaos button: since when it has held the level that does not
    /// count yet.
    chaos_since: Vec<Option<Timestamp>>,
    start_buttons: Vec<Input>,
    /// How long a start button must be held before it fires.
    start_hold: Duration,
    /// By start button: where its hold stands.
    start_holds: Vec<StartHold>,
    ready_buttons: Vec<ReadyButton>,
    /// By ready button: whether it is pressed, or since when released.
    ready_latches: Vec<ReadyLatch>,
    clock: ControllerClock,
    inputs: Option<Inputs>,
}

impl Tracker {
    /// A tracker for the inputs in `config`, with a clock that counts as
    /// the controller's does.
    pub fn new(config: &WiringConfig, clock: ControllerClock) -> Tracker {
        Tracker {
            sensors: config.lanes.iter().map(|lane| lane.sensor).collect(),
            refuel: config
                .lanes
                .iter()
                .map(|lane| match lane.refuel {
                    Some(RefuelInputs::Zone { entry, exit }) if entry == exit => {
                        Some(RefuelInputs::Sensor(entry))
                    }
                    refuel => refuel,
                })
                .collect(),
            timing_points: config
                .lanes
                .iter()
                .map(|lane| lane.timing_points.clone())
                .collect(),
            speed_traps: config.lanes.iter().map(|lane| lane.speed_trap).collect(),
            trap_entered: vec![None; config.lanes.len()],
            chaos_buttons: config
                .chaos_buttons
                .iter()
                .map(|button| button.input)
                .collect(),
            chaos_switches: config
                .chaos_buttons
                .iter()
                .map(|button| button.switch)
                .collect(),
            chaos_settle: Duration::ZERO,
            chaos_pressed: vec![false; config.chaos_buttons.len()],
            chaos_since: vec![None; config.chaos_buttons.len()],
            start_buttons: config.start_buttons.clone(),
            start_hold: config.start_hold,
            start_holds: vec![StartHold::Released; config.start_buttons.len()],
            ready_buttons: config.ready_buttons.clone(),
            ready_latches: vec![ReadyLatch::Released(None); config.ready_buttons.len()],
            clock,
            inputs: None,
        }
    }

    /// Debounces the chaos buttons and switches: a change counts once the
    /// input has held its new level for `settle`, and has the time it took
    /// that level. For controllers that report every edge of a bouncing
    /// contact. It needs samples to go on while nothing changes, as they
    /// tell that the level still holds.
    ///
    /// The sensors are not debounced: a pass counts from its first edge,
    /// and the minimum lap time drops those that follow.
    pub fn settle_chaos(mut self, settle: Duration) -> Tracker {
        self.chaos_settle = settle;
        self
    }

    /// The controller time of the latest record, if any.
    pub fn now(&self) -> Option<Timestamp> {
        self.clock.now()
    }

    /// The controller time of the raw time `raw`, as the times of events
    /// are read.
    pub fn timestamp(&self, raw: u32) -> Timestamp {
        self.clock.timestamp(raw)
    }

    /// The input state after the latest record, if any.
    pub fn inputs(&self) -> Option<Inputs> {
        self.inputs
    }

    /// Takes in one sample and returns what it reports.
    ///
    /// The first sample only sets the input state, because nothing is
    /// known about the state before it; but it reports the chaos switches
    /// that are on, as pressed at the time it was polled. A sample without a new event
    /// updates the state silently: all events have been fetched by then,
    /// so it can only differ after lost events, whose time is unknown.
    /// Only chaos buttons still report such a difference, from the time it
    /// was seen: a switch whose release got lost must not stay on.
    ///
    /// An input may have several roles, of one lane or several: each
    /// reports the change. Of those on start/finish, what ends there comes
    /// before the pass, as it belongs to the lap the pass completes:
    /// leaving the refuel zone, the lane's last timing point and the speed
    /// trap. All else comes after it.
    pub fn sample(&mut self, record: &Sample) -> Vec<InputEvent> {
        self.clock.observe(record.polled_at);
        let mut events = Vec::new();
        if record.lost > 0 {
            events.push(InputEvent::EventsLost { count: record.lost });
        }
        let previous = self.inputs.replace(record.inputs);
        if previous.is_none()
            && let Some(at) = self.clock.now()
        {
            for (button, input) in self.chaos_buttons.iter().enumerate() {
                if self.chaos_switches[button] && input.is_active(record.inputs) {
                    events.push(InputEvent::ChaosPressed { button, at });
                }
            }
        }
        let at = self.clock.timestamp(record.happened_at);
        let mut chaos = self.chaos(previous, record, at);
        chaos.extend(self.start_buttons(previous, record, at));
        chaos.extend(self.ready_buttons(previous, record, at));
        // What had to settle happened before this record, the rest at the
        // same time as the passes, which go first.
        if !self.chaos_settle.is_zero() {
            events.append(&mut chaos);
        }
        let Some(previous) = previous.filter(|_| record.event) else {
            events.append(&mut chaos);
            return events;
        };
        if previous == record.inputs {
            events.append(&mut chaos);
            return events;
        }
        let changed = |input: Input| {
            let now = input.is_active(record.inputs);
            (input.is_active(previous) != now).then_some(now)
        };
        let refuel = self.refuel_points(previous, record.inputs, at);
        let left_zone = |event: &InputEvent| match event {
            InputEvent::RefuelExit { lane, .. } => {
                matches!(self.refuel[*lane], Some(RefuelInputs::Zone { .. }))
            }
            _ => false,
        };
        let (left, refuel): (Vec<_>, Vec<_>) = refuel.into_iter().partition(left_zone);
        events.extend(left);
        // Numbered by position, also past points on another device.
        let mut points = Vec::new();
        for (lane, sensors) in self.timing_points.iter().enumerate() {
            for (index, sensor) in sensors.iter().enumerate() {
                if sensor.and_then(changed) != Some(true) {
                    continue;
                }
                let point = index + 1;
                let event = InputEvent::TimingPoint { lane, point, at };
                if point == sensors.len() {
                    events.push(event);
                } else {
                    points.push(event);
                }
            }
        }
        for (lane, trap) in self.speed_traps.iter().enumerate() {
            let Some(trap) = trap else { continue };
            if changed(trap.entry) == Some(true) {
                self.trap_entered[lane] = Some(at);
            }
            if changed(trap.exit) == Some(true)
                && let Some(entered) = self.trap_entered[lane].take()
            {
                events.push(InputEvent::SpeedTrap { lane, entered, at });
            }
        }
        let sensors = self.sensors.iter().enumerate();
        let passes = sensors.filter_map(|(lane, sensor)| Some((lane, changed((*sensor)?)?)));
        for (lane, active) in passes {
            events.push(if active {
                InputEvent::Pass { lane, at }
            } else {
                InputEvent::SensorFree { lane, at }
            });
        }
        events.extend(refuel);
        events.extend(points);
        events.append(&mut chaos);
        events.push(InputEvent::InputsChanged {
            inputs: record.inputs,
            at,
        });
        events
    }

    /// Takes in a change at a time nobody knows: a car that reached a
    /// sensor that times it makes no pass. But the refuel points on the
    /// inputs that changed are reached and left all the same, also where
    /// they share an input with such a sensor, or a stop would go on while
    /// the car drives.
    pub fn untimed(&mut self, record: &Sample) -> Vec<InputEvent> {
        let previous = self.inputs;
        let mut events = self.sample(&Sample {
            event: false,
            ..*record
        });
        if let Some(previous) = previous {
            let at = self.clock.timestamp(record.happened_at);
            events.extend(self.refuel_points(previous, record.inputs, at));
        }
        events
    }

    /// The refuel points reached and left when the inputs changed from
    /// `previous` to `inputs` at `at`.
    fn refuel_points(&self, previous: Inputs, inputs: Inputs, at: Timestamp) -> Vec<InputEvent> {
        let changed = |input: Input| {
            let now = input.is_active(inputs);
            (input.is_active(previous) != now).then_some(now)
        };
        let lanes = self.refuel.iter().enumerate();
        lanes
            .filter_map(|(lane, refuel)| {
                let reached = match (*refuel)? {
                    RefuelInputs::Sensor(input) => changed(input)?,
                    RefuelInputs::Zone { entry, .. } if changed(entry) == Some(true) => true,
                    RefuelInputs::Zone { exit, .. } if changed(exit) == Some(true) => false,
                    RefuelInputs::Zone { .. } => return None,
                };
                Some(if reached {
                    InputEvent::RefuelEnter { lane, at }
                } else {
                    InputEvent::RefuelExit { lane, at }
                })
            })
            .collect()
    }

    /// The chaos buttons pressed and released, as of `record` at `at`,
    /// with the inputs `previous` before it.
    fn chaos(
        &mut self,
        previous: Option<Inputs>,
        record: &Sample,
        at: Timestamp,
    ) -> Vec<InputEvent> {
        let mut events = Vec::new();
        let settle = self.chaos_settle;
        let held = |since: Timestamp| at.since(since).is_some_and(|held| held >= settle);
        let mut report = |button: usize, pressed: bool, at: Timestamp| {
            events.push(if pressed {
                InputEvent::ChaosPressed { button, at }
            } else {
                InputEvent::ChaosReleased { button, at }
            });
        };
        for (button, input) in self.chaos_buttons.iter().enumerate() {
            let active = input.is_active(record.inputs);
            let pressed = &mut self.chaos_pressed[button];
            let since = &mut self.chaos_since[button];
            let Some(previous) = previous else {
                *pressed = active;
                continue;
            };
            // Whether the level before held until this record is only
            // known if no events in between were lost.
            let known = record.lost == 0;
            if known && let Some(start) = since.take_if(|start| held(*start)) {
                *pressed = !*pressed;
                report(button, *pressed, start);
            }
            if active == *pressed {
                *since = None;
                continue;
            }
            let unchanged = known && input.is_active(previous) == active;
            let start = since.filter(|_| unchanged).unwrap_or(at);
            if held(start) {
                *pressed = active;
                *since = None;
                report(button, active, start);
            } else {
                *since = Some(start);
            }
        }
        events
    }

    /// The ready buttons pressed, as of `record` at `at`, with the inputs
    /// `previous` before it. A press counts once the button had been
    /// released for [`READY_RELEASE`]; one held when the inputs are first
    /// read, or whose level changed while events were lost, counts only
    /// after a release. One listed twice for a lane counts once, or the
    /// second would take the ready back.
    fn ready_buttons(
        &mut self,
        previous: Option<Inputs>,
        record: &Sample,
        at: Timestamp,
    ) -> Vec<InputEvent> {
        let mut events = Vec::new();
        for (button, wired) in self.ready_buttons.iter().enumerate() {
            if self.ready_buttons[..button].contains(wired) {
                continue;
            }
            let active = wired.input.is_active(record.inputs);
            let latch = &mut self.ready_latches[button];
            if previous.is_none() || record.lost > 0 {
                *latch = match (active, previous) {
                    (true, _) => ReadyLatch::Pressed,
                    (false, None) => ReadyLatch::Released(None),
                    (false, Some(_)) => ReadyLatch::Released(Some(at)),
                };
                continue;
            }
            match (*latch, active) {
                (ReadyLatch::Pressed, false) => *latch = ReadyLatch::Released(Some(at)),
                (ReadyLatch::Released(since), true) => {
                    let settled = since.is_none_or(|since| {
                        at.since(since)
                            .is_some_and(|released| released >= READY_RELEASE)
                    });
                    if settled {
                        events.push(InputEvent::ReadyPressed { button, at });
                    }
                    *latch = ReadyLatch::Pressed;
                }
                _ => {}
            }
        }
        events
    }

    /// The start buttons held long enough, as of `record` at `at`, with
    /// the inputs `previous` before it. A hold whose level between the
    /// records is unknown, as events were lost, begins again.
    fn start_buttons(
        &mut self,
        previous: Option<Inputs>,
        record: &Sample,
        at: Timestamp,
    ) -> Vec<InputEvent> {
        let mut events = Vec::new();
        for (button, input) in self.start_buttons.iter().enumerate() {
            let active = input.is_active(record.inputs);
            let hold = &mut self.start_holds[button];
            if previous.is_none() || !active {
                // One held when the inputs are first read may have been
                // held for long, or be stuck: it counts once released.
                *hold = if active {
                    StartHold::Spent
                } else {
                    StartHold::Released
                };
                continue;
            }
            let since = match *hold {
                StartHold::Spent => continue,
                StartHold::Since(since) if record.lost == 0 => since,
                StartHold::Since(_) | StartHold::Released => at,
            };
            if at.since(since).is_some_and(|held| held >= self.start_hold) {
                *hold = StartHold::Spent;
                events.push(InputEvent::StartPressed {
                    button,
                    at: since + self.start_hold,
                });
            } else {
                *hold = StartHold::Since(since);
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{LaneConfig, Level};

    const IDLE: Inputs = Inputs::MAX;

    fn low(number: u8) -> Input {
        Input {
            number,
            active: Level::Low,
        }
    }

    /// Two lanes on inputs 1 and 2, chaos buttons on inputs 5 and 6, all
    /// active low.
    fn tracker() -> Tracker {
        let mut config = WiringConfig::new(vec![
            LaneConfig::new(low(1), None),
            LaneConfig::new(low(2), None),
        ]);
        config.chaos_buttons = [5, 6]
            .map(|input| ChaosButton {
                input: low(input),
                lane: None,
                switch: false,
            })
            .to_vec();
        Tracker::new(&config, ControllerClock::new(config.tick))
    }

    fn record(sequence: u8, happened_at: u32, inputs: Inputs) -> Sample {
        Sample {
            polled_at: happened_at + 2,
            happened_at,
            inputs,
            event: sequence != 0,
            lost: 0,
        }
    }

    fn without_raw(events: Vec<InputEvent>) -> Vec<InputEvent> {
        events
            .into_iter()
            .filter(|e| !matches!(e, InputEvent::InputsChanged { .. }))
            .collect()
    }

    fn ms(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    #[test]
    fn first_record_only_sets_the_state() {
        let mut tracker = tracker();
        assert_eq!(tracker.now(), None);
        assert_eq!(tracker.sample(&record(1, 100, IDLE & !0b01)), vec![]);
        assert_eq!(tracker.inputs(), Some(IDLE & !0b01));
        assert_eq!(tracker.now(), Some(ms(102)));
    }

    #[test]
    fn sensor_going_active_is_a_pass_at_the_event_time() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        let events = tracker.sample(&record(1, 1_234, IDLE & !0b10));
        assert_eq!(
            events,
            vec![
                InputEvent::Pass {
                    lane: 1,
                    at: ms(1_234)
                },
                InputEvent::InputsChanged {
                    inputs: IDLE & !0b10,
                    at: ms(1_234)
                },
            ]
        );
        assert_eq!(tracker.now(), Some(ms(1_236)));
    }

    #[test]
    fn a_lane_without_a_sensor_makes_no_passes() {
        let config = WiringConfig::new(vec![LaneConfig::default(), LaneConfig::new(low(2), None)]);
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 200, IDLE & !0b11))),
            vec![InputEvent::Pass {
                lane: 1,
                at: ms(200)
            }]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(2, 300, IDLE))),
            vec![InputEvent::SensorFree {
                lane: 1,
                at: ms(300)
            }]
        );
    }

    #[test]
    fn sensor_going_inactive_frees_the_lane() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        tracker.sample(&record(1, 200, IDLE & !0b01));
        assert_eq!(
            without_raw(tracker.sample(&record(2, 900, IDLE))),
            vec![InputEvent::SensorFree {
                lane: 0,
                at: ms(900)
            }]
        );
    }

    #[test]
    fn simultaneous_changes_are_all_reported() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 500, IDLE & !0b0001_0011))),
            vec![
                InputEvent::Pass {
                    lane: 0,
                    at: ms(500)
                },
                InputEvent::Pass {
                    lane: 1,
                    at: ms(500)
                },
                InputEvent::ChaosPressed {
                    button: 0,
                    at: ms(500)
                },
            ]
        );
    }

    #[test]
    fn chaos_buttons_are_pressed_and_released() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 300, IDLE & !0b10_0000))),
            vec![InputEvent::ChaosPressed {
                button: 1,
                at: ms(300)
            }]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(2, 700, IDLE))),
            vec![InputEvent::ChaosReleased {
                button: 1,
                at: ms(700)
            }]
        );
    }

    /// The tracker of [`tracker`] with its chaos buttons debounced over
    /// 30 ms, after a first sample with nothing active.
    fn settling_tracker() -> Tracker {
        let mut tracker = tracker().settle_chaos(Duration::from_millis(30));
        tracker.sample(&record(0, 100, IDLE));
        tracker
    }

    const PRESSED: Inputs = IDLE & !0b1_0000;

    #[test]
    fn a_short_pulse_on_a_chaos_input_is_ignored() {
        let mut tracker = settling_tracker();
        let both = IDLE & !0b11_0000;
        for sample in [
            record(1, 200, both),
            record(2, 201, IDLE),
            record(0, 260, IDLE),
            record(0, 400, IDLE),
        ] {
            assert_eq!(without_raw(tracker.sample(&sample)), vec![]);
        }
    }

    #[test]
    fn a_bouncing_chaos_button_is_pressed_and_released_once() {
        let mut tracker = settling_tracker();
        let mut events = Vec::new();
        for sample in [
            record(1, 200, PRESSED),
            record(2, 201, IDLE),
            record(3, 210, PRESSED),
            record(0, 220, PRESSED),
            record(0, 280, PRESSED),
            record(0, 340, PRESSED),
            // The release comes after the level held: both are told apart.
            record(4, 900, IDLE),
            record(5, 902, PRESSED),
            record(6, 905, IDLE),
            record(0, 960, IDLE),
        ] {
            events.extend(without_raw(tracker.sample(&sample)));
        }
        let button = 0;
        assert_eq!(
            events,
            vec![
                InputEvent::ChaosPressed {
                    button,
                    at: ms(210)
                },
                InputEvent::ChaosReleased {
                    button,
                    at: ms(905)
                },
            ]
        );
    }

    #[test]
    fn a_chaos_press_counts_with_the_release_after_it_if_it_held() {
        let mut tracker = settling_tracker();
        let button = 0;
        assert_eq!(
            without_raw(tracker.sample(&record(1, 200, PRESSED))),
            vec![]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(2, 240, IDLE))),
            vec![InputEvent::ChaosPressed {
                button,
                at: ms(200)
            }]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(0, 270, IDLE))),
            vec![InputEvent::ChaosReleased {
                button,
                at: ms(240)
            }]
        );
    }

    #[test]
    fn a_chaos_release_lost_by_the_controller_still_counts() {
        let mut tracker = settling_tracker();
        tracker.sample(&record(1, 200, PRESSED));
        tracker.sample(&record(0, 300, PRESSED));
        // Bouncing filled the controller's buffer, and the last event it
        // kept has the button pressed.
        tracker.sample(&record(2, 900, IDLE));
        tracker.sample(&record(3, 901, PRESSED));
        assert_eq!(tracker.sample(&record(0, 920, IDLE)), vec![]);
        assert_eq!(
            tracker.sample(&record(0, 960, IDLE)),
            vec![InputEvent::ChaosReleased {
                button: 0,
                at: ms(920)
            }]
        );
        assert_eq!(tracker.sample(&record(0, 999, IDLE)), vec![]);
    }

    #[test]
    fn chaos_switches_on_at_the_first_sample_are_reported() {
        let mut config = WiringConfig::new(Vec::new());
        config.chaos_buttons = [(5, true), (6, false), (7, true)]
            .map(|(input, switch)| ChaosButton {
                input: low(input),
                lane: None,
                switch,
            })
            .to_vec();
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        // Inputs 5 and 6 active, 7 not: only the switch on input 5 is on.
        assert_eq!(
            tracker.sample(&record(0, 100, IDLE & !0b11_0000)),
            vec![InputEvent::ChaosPressed {
                button: 0,
                at: ms(102)
            }]
        );
        assert_eq!(tracker.sample(&record(0, 200, IDLE & !0b11_0000)), vec![]);
    }

    /// A start button on input 8, active low, held for 1 s to fire, after
    /// a first sample with nothing active.
    fn start_tracker() -> Tracker {
        let mut config = WiringConfig::new(vec![LaneConfig::new(low(1), None)]);
        config.start_buttons = vec![low(8)];
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        tracker.sample(&record(0, 100, IDLE));
        tracker
    }

    const START: Inputs = IDLE & !0b1000_0000;

    fn started(at: u64) -> Vec<InputEvent> {
        vec![InputEvent::StartPressed {
            button: 0,
            at: ms(at),
        }]
    }

    #[test]
    fn a_start_button_fires_once_held_for_the_hold_time() {
        assert_eq!(
            WiringConfig::new(Vec::new()).start_hold,
            Duration::from_secs(1)
        );
        let mut tracker = start_tracker();
        assert_eq!(without_raw(tracker.sample(&record(1, 200, START))), vec![]);
        assert_eq!(tracker.sample(&record(0, 700, START)), vec![]);
        assert_eq!(tracker.sample(&record(0, 1_199, START)), vec![]);
        assert_eq!(tracker.sample(&record(0, 1_250, START)), started(1_200));
        // Once per hold, however long it is held.
        assert_eq!(tracker.sample(&record(0, 5_000, START)), vec![]);
        assert_eq!(without_raw(tracker.sample(&record(2, 5_100, IDLE))), vec![]);
        // Released, it fires again on the next hold.
        assert_eq!(
            without_raw(tracker.sample(&record(3, 6_000, START))),
            vec![]
        );
        assert_eq!(tracker.sample(&record(0, 7_000, START)), started(7_000));
    }

    #[test]
    fn a_short_tap_on_a_start_button_does_nothing() {
        let mut tracker = start_tracker();
        for sample in [
            record(1, 200, START),
            record(0, 600, START),
            record(2, 900, IDLE),
            record(0, 3_000, IDLE),
            // Short taps do not add up.
            record(3, 3_100, START),
            record(4, 3_600, IDLE),
            record(5, 3_700, START),
            record(6, 4_200, IDLE),
            record(0, 6_000, IDLE),
        ] {
            assert_eq!(without_raw(tracker.sample(&sample)), vec![], "{sample:?}");
        }
    }

    #[test]
    fn the_hold_time_is_the_wirings() {
        let mut config = WiringConfig::new(Vec::new());
        config.start_buttons = vec![low(3), low(8)];
        config.start_hold = Duration::from_millis(2_500);
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        tracker.sample(&record(0, 100, IDLE));
        tracker.sample(&record(1, 200, START));
        assert_eq!(tracker.sample(&record(0, 2_000, START)), vec![]);
        assert_eq!(
            tracker.sample(&record(0, 2_700, START)),
            vec![InputEvent::StartPressed {
                button: 1,
                at: ms(2_700)
            }]
        );
    }

    #[test]
    fn a_bouncing_start_button_counts_from_its_last_press() {
        let mut tracker = start_tracker();
        for sample in [
            record(1, 200, START),
            record(2, 203, IDLE),
            record(3, 206, START),
        ] {
            assert_eq!(without_raw(tracker.sample(&sample)), vec![]);
        }
        assert_eq!(tracker.sample(&record(0, 1_205, START)), vec![]);
        assert_eq!(tracker.sample(&record(0, 1_206, START)), started(1_206));
    }

    #[test]
    fn a_start_button_held_when_connecting_fires_only_after_a_release() {
        let mut config = WiringConfig::new(Vec::new());
        config.start_buttons = vec![low(8)];
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        assert_eq!(tracker.sample(&record(0, 100, START)), vec![]);
        assert_eq!(tracker.sample(&record(0, 5_000, START)), vec![]);
        tracker.sample(&record(1, 5_100, IDLE));
        tracker.sample(&record(2, 5_200, START));
        assert_eq!(tracker.sample(&record(0, 6_200, START)), started(6_200));
    }

    #[test]
    fn a_start_button_hold_begins_again_after_lost_events() {
        let mut tracker = start_tracker();
        tracker.sample(&record(1, 200, START));
        // It may have been released and pressed again in between.
        let mut lost = record(5, 900, START);
        lost.lost = 3;
        assert_eq!(
            tracker.sample(&lost),
            vec![InputEvent::EventsLost { count: 3 }]
        );
        assert_eq!(tracker.sample(&record(0, 1_300, START)), vec![]);
        assert_eq!(tracker.sample(&record(0, 1_900, START)), started(1_900));
    }

    #[test]
    fn a_start_button_held_is_a_track_event() {
        let config = WiringConfig::new(Vec::new());
        assert_eq!(
            track_event(
                InputEvent::StartPressed {
                    button: 2,
                    at: ms(1_234)
                },
                &config
            ),
            Some(TrackEvent::StartButton {
                button: 2,
                at: ms(1_234)
            })
        );
    }

    /// Ready buttons of lanes 1 and 2 on inputs 8 and 9, active low, after
    /// a first sample with nothing active.
    fn ready_tracker() -> Tracker {
        let mut config = WiringConfig::new(vec![
            LaneConfig::new(low(1), None),
            LaneConfig::new(low(2), None),
        ]);
        config.ready_buttons = vec![
            ReadyButton {
                input: low(8),
                lane: 0,
            },
            ReadyButton {
                input: low(9),
                lane: 1,
            },
        ];
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        tracker.sample(&record(0, 100, IDLE));
        tracker
    }

    const READY: Inputs = IDLE & !0b1000_0000;

    fn ready(button: usize, at: u64) -> Vec<InputEvent> {
        vec![InputEvent::ReadyPressed { button, at: ms(at) }]
    }

    #[test]
    fn a_ready_button_reports_each_press_at_once() {
        let mut tracker = ready_tracker();
        assert_eq!(
            without_raw(tracker.sample(&record(1, 200, READY))),
            ready(0, 200)
        );
        // Held, it says nothing more; released, nothing either.
        assert_eq!(tracker.sample(&record(0, 5_000, READY)), vec![]);
        assert_eq!(without_raw(tracker.sample(&record(2, 5_100, IDLE))), vec![]);
        assert_eq!(
            without_raw(tracker.sample(&record(3, 5_400, READY))),
            ready(0, 5_400)
        );
        let other = IDLE & !0b1_0000_0000;
        tracker.sample(&record(4, 5_500, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(5, 6_000, other))),
            ready(1, 6_000)
        );
    }

    #[test]
    fn a_bouncing_ready_button_is_one_press() {
        let mut tracker = ready_tracker();
        assert_eq!(
            without_raw(tracker.sample(&record(1, 200, READY))),
            ready(0, 200)
        );
        // Its contact bounces when pressed and when released.
        for sample in [
            record(2, 203, IDLE),
            record(3, 206, READY),
            record(4, 400, IDLE),
            record(5, 420, READY),
            record(6, 425, IDLE),
            record(0, 1_000, IDLE),
        ] {
            assert_eq!(without_raw(tracker.sample(&sample)), vec![], "{sample:?}");
        }
        assert_eq!(
            without_raw(tracker.sample(&record(7, 1_100, READY))),
            ready(0, 1_100)
        );
    }

    #[test]
    fn a_ready_button_counts_once_released_for_a_while() {
        assert_eq!(READY_RELEASE, Duration::from_millis(50));
        let mut tracker = ready_tracker();
        tracker.sample(&record(1, 200, READY));
        tracker.sample(&record(2, 300, IDLE));
        assert_eq!(without_raw(tracker.sample(&record(3, 349, READY))), vec![]);
        tracker.sample(&record(4, 400, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(5, 450, READY))),
            ready(0, 450)
        );
    }

    #[test]
    fn a_ready_button_held_when_connecting_counts_only_after_a_release() {
        let mut config = WiringConfig::new(vec![LaneConfig::new(low(1), None)]);
        config.ready_buttons = vec![ReadyButton {
            input: low(8),
            lane: 0,
        }];
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        assert_eq!(tracker.sample(&record(0, 100, READY)), vec![]);
        assert_eq!(tracker.sample(&record(0, 5_000, READY)), vec![]);
        assert_eq!(without_raw(tracker.sample(&record(1, 5_100, IDLE))), vec![]);
        assert_eq!(
            without_raw(tracker.sample(&record(2, 5_200, READY))),
            ready(0, 5_200)
        );
    }

    #[test]
    fn a_ready_press_whose_release_got_lost_is_no_press() {
        let mut tracker = ready_tracker();
        tracker.sample(&record(1, 200, READY));
        // Released and pressed again in between, or held all along: unknown.
        let mut lost = record(5, 900, READY);
        lost.lost = 3;
        assert_eq!(
            tracker.sample(&lost),
            vec![InputEvent::EventsLost { count: 3 }]
        );
        // A press of which the tracker saw the start counts.
        let mut lost = record(6, 1_000, IDLE);
        lost.lost = 1;
        tracker.sample(&lost);
        assert_eq!(
            without_raw(tracker.sample(&record(7, 1_100, READY))),
            ready(0, 1_100)
        );
    }

    #[test]
    fn a_ready_press_is_a_track_event_of_its_lane() {
        let mut config = WiringConfig::new(vec![
            LaneConfig::new(low(1), None),
            LaneConfig::new(low(2), None),
        ]);
        config.ready_buttons = vec![ReadyButton {
            input: low(8),
            lane: 1,
        }];
        let press = |button| InputEvent::ReadyPressed {
            button,
            at: ms(1_234),
        };
        assert_eq!(
            track_event(press(0), &config),
            Some(TrackEvent::Ready {
                lane: 1,
                at: ms(1_234)
            })
        );
        assert_eq!(track_event(press(1), &config), None);
    }

    #[test]
    fn unconfigured_inputs_only_report_the_raw_state() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            tracker.sample(&record(1, 300, IDLE & !(1 << 20))),
            vec![InputEvent::InputsChanged {
                inputs: IDLE & !(1 << 20),
                at: ms(300)
            }]
        );
    }

    #[test]
    fn records_without_an_event_update_the_state_silently() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(tracker.sample(&record(0, 200, IDLE & !0b01)), vec![]);
        assert_eq!(tracker.now(), Some(ms(202)));
        // The sensor is already known to be active: no second pass.
        assert_eq!(tracker.sample(&record(3, 300, IDLE & !0b01)), vec![]);
    }

    #[test]
    fn lost_events_are_reported() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        let mut lost = record(9, 300, IDLE);
        lost.lost = 4;
        assert_eq!(
            tracker.sample(&lost),
            vec![InputEvent::EventsLost { count: 4 }]
        );
    }

    #[test]
    fn a_buffered_event_keeps_its_own_time() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        let mut late = record(1, 1_000, IDLE & !0b01);
        late.polled_at = 1_250;
        assert_eq!(
            without_raw(tracker.sample(&late)),
            vec![InputEvent::Pass {
                lane: 0,
                at: ms(1_000)
            }]
        );
        assert_eq!(tracker.now(), Some(ms(1_250)));
    }

    #[test]
    fn passes_across_the_clock_wraparound_keep_counting() {
        let mut tracker = tracker();
        tracker.sample(&record(0, u32::MAX - 1_000, IDLE));
        tracker.sample(&record(1, u32::MAX - 500, IDLE & !0b01));
        tracker.sample(&record(2, u32::MAX - 400, IDLE));
        let events = without_raw(tracker.sample(&record(3, 499, IDLE & !0b01)));
        assert_eq!(
            events,
            vec![InputEvent::Pass {
                lane: 0,
                at: ms(u64::from(u32::MAX) + 500)
            }]
        );
    }

    /// Lane 1 on input 1 with a refuel sensor on input 3, lane 2 on input
    /// 2 with a refuel zone from input 4 to input 7, all active low.
    fn refuel_tracker() -> Tracker {
        let config = WiringConfig::new(vec![
            LaneConfig {
                refuel: Some(RefuelInputs::Sensor(low(3))),
                ..LaneConfig::new(low(1), None)
            },
            LaneConfig {
                refuel: Some(RefuelInputs::Zone {
                    entry: low(4),
                    exit: low(7),
                }),
                ..LaneConfig::new(low(2), None)
            },
        ]);
        Tracker::new(&config, ControllerClock::new(config.tick))
    }

    #[test]
    fn a_refuel_sensor_is_entered_while_active_and_left_when_free() {
        let mut tracker = refuel_tracker();
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b100))),
            vec![InputEvent::RefuelEnter {
                lane: 0,
                at: ms(400)
            }]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(2, 3_400, IDLE))),
            vec![InputEvent::RefuelExit {
                lane: 0,
                at: ms(3_400)
            }]
        );
    }

    #[test]
    fn a_refuel_zone_is_entered_at_its_entry_and_left_at_its_exit() {
        let mut tracker = refuel_tracker();
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b1000))),
            vec![InputEvent::RefuelEnter {
                lane: 1,
                at: ms(400)
            }]
        );
        // The car moves on past the entry: still in the zone.
        assert_eq!(without_raw(tracker.sample(&record(2, 450, IDLE))), vec![]);
        assert_eq!(
            without_raw(tracker.sample(&record(3, 5_000, IDLE & !0b100_0000))),
            vec![InputEvent::RefuelExit {
                lane: 1,
                at: ms(5_000)
            }]
        );
        assert_eq!(without_raw(tracker.sample(&record(4, 5_050, IDLE))), vec![]);
    }

    /// Lane 1 on input 1 with timing points on inputs 3 and 4 and a speed
    /// trap on inputs 5 and 6.
    fn timing_tracker() -> Tracker {
        let config = WiringConfig::new(vec![LaneConfig {
            timing_points: vec![Some(low(3)), Some(low(4))],
            speed_trap: Some(SpeedTrapInputs {
                entry: low(5),
                exit: low(6),
            }),
            ..LaneConfig::new(low(1), None)
        }]);
        Tracker::new(&config, ControllerClock::new(config.tick))
    }

    #[test]
    fn timing_points_on_another_device_keep_the_numbers_of_the_rest() {
        // Point 1 and 3 are on another device; point 2 on input 4 here.
        let config = WiringConfig::new(vec![LaneConfig {
            timing_points: vec![None, Some(low(4)), None],
            ..LaneConfig::new(low(1), None)
        }]);
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b1000))),
            vec![InputEvent::TimingPoint {
                lane: 0,
                point: 2,
                at: ms(400)
            }]
        );
    }

    #[test]
    fn timing_points_report_when_they_become_active() {
        let mut tracker = timing_tracker();
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b1000))),
            vec![InputEvent::TimingPoint {
                lane: 0,
                point: 2,
                at: ms(400)
            }]
        );
        assert_eq!(without_raw(tracker.sample(&record(2, 420, IDLE))), vec![]);
    }

    #[test]
    fn a_speed_trap_pairs_its_two_sensors() {
        let mut tracker = timing_tracker();
        tracker.sample(&record(0, 100, IDLE));
        // The second sensor alone is no trap.
        tracker.sample(&record(1, 200, IDLE & !0b10_0000));
        tracker.sample(&record(2, 210, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(3, 400, IDLE & !0b1_0000))),
            vec![]
        );
        tracker.sample(&record(4, 410, IDLE));
        assert_eq!(
            without_raw(tracker.sample(&record(5, 445, IDLE & !0b10_0000))),
            vec![InputEvent::SpeedTrap {
                lane: 0,
                entered: ms(400),
                at: ms(445)
            }]
        );
        tracker.sample(&record(6, 450, IDLE));
        // Used up: the second sensor again reports nothing.
        assert_eq!(
            without_raw(tracker.sample(&record(7, 900, IDLE & !0b10_0000))),
            vec![]
        );
    }

    /// A tracker of one lane whose start/finish is input 1, wired further
    /// as `wire` says, after its first sample.
    fn sharing(wire: impl FnOnce(&mut WiringConfig)) -> Tracker {
        let mut config = WiringConfig::new(vec![LaneConfig::new(low(1), None)]);
        wire(&mut config);
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        tracker.sample(&record(0, 100, IDLE));
        tracker
    }

    fn zone(entry: Input, exit: Input) -> Option<RefuelInputs> {
        Some(RefuelInputs::Zone { entry, exit })
    }

    #[test]
    fn start_finish_may_be_the_exit_of_the_refuel_zone() {
        let mut tracker = sharing(|config| config.lanes[0].refuel = zone(low(2), low(1)));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b10))),
            [InputEvent::RefuelEnter {
                lane: 0,
                at: ms(400)
            }]
        );
        tracker.sample(&record(2, 450, IDLE));
        // The stop ends in the lap the pass completes.
        assert_eq!(
            without_raw(tracker.sample(&record(3, 5_000, IDLE & !0b1))),
            [
                InputEvent::RefuelExit {
                    lane: 0,
                    at: ms(5_000)
                },
                InputEvent::Pass {
                    lane: 0,
                    at: ms(5_000)
                },
            ]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(4, 5_050, IDLE))),
            [InputEvent::SensorFree {
                lane: 0,
                at: ms(5_050)
            }]
        );
    }

    #[test]
    fn start_finish_may_be_the_entry_of_the_refuel_zone() {
        let mut tracker = sharing(|config| config.lanes[0].refuel = zone(low(1), low(2)));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b1))),
            [
                InputEvent::Pass {
                    lane: 0,
                    at: ms(400)
                },
                InputEvent::RefuelEnter {
                    lane: 0,
                    at: ms(400)
                },
            ]
        );
    }

    #[test]
    fn a_zone_with_one_input_for_entry_and_exit_is_a_refuel_sensor() {
        let mut tracker = sharing(|config| config.lanes[0].refuel = zone(low(2), low(2)));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b10))),
            [InputEvent::RefuelEnter {
                lane: 0,
                at: ms(400)
            }]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(2, 3_400, IDLE))),
            [InputEvent::RefuelExit {
                lane: 0,
                at: ms(3_400)
            }]
        );
    }

    #[test]
    fn roles_on_one_input_may_be_active_at_different_levels() {
        let high = Input {
            number: 1,
            active: Level::High,
        };
        let mut tracker = sharing(|config| config.lanes[0].refuel = zone(low(1), high));
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b1))),
            [
                InputEvent::Pass {
                    lane: 0,
                    at: ms(400)
                },
                InputEvent::RefuelEnter {
                    lane: 0,
                    at: ms(400)
                },
            ]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(2, 3_400, IDLE))),
            [
                InputEvent::RefuelExit {
                    lane: 0,
                    at: ms(3_400)
                },
                InputEvent::SensorFree {
                    lane: 0,
                    at: ms(3_400)
                },
            ]
        );
    }

    #[test]
    fn start_finish_may_be_a_timing_point() {
        let point = |point: usize| InputEvent::TimingPoint {
            lane: 0,
            point,
            at: ms(400),
        };
        let pass = InputEvent::Pass {
            lane: 0,
            at: ms(400),
        };
        // The last one ends a sector of the lap the pass completes, any
        // other is passed in the next lap.
        for (points, expected) in [
            (vec![low(1)], [point(1), pass]),
            (vec![low(3), low(1)], [point(2), pass]),
            (vec![low(1), low(3)], [pass, point(1)]),
        ] {
            let mut tracker = sharing(|config| {
                config.lanes[0].timing_points = points.into_iter().map(Some).collect();
            });
            assert_eq!(
                without_raw(tracker.sample(&record(1, 400, IDLE & !0b1))),
                expected
            );
        }
    }

    #[test]
    fn a_speed_trap_may_end_at_start_finish() {
        let mut tracker = sharing(|config| {
            config.lanes[0].speed_trap = Some(SpeedTrapInputs {
                entry: low(2),
                exit: low(1),
            });
        });
        tracker.sample(&record(1, 360, IDLE & !0b10));
        assert_eq!(
            without_raw(tracker.sample(&record(2, 400, IDLE & !0b11))),
            [
                InputEvent::SpeedTrap {
                    lane: 0,
                    entered: ms(360),
                    at: ms(400)
                },
                InputEvent::Pass {
                    lane: 0,
                    at: ms(400)
                },
            ]
        );
    }

    #[test]
    fn two_lanes_may_share_a_start_finish_sensor() {
        let mut tracker = sharing(|config| config.lanes.push(config.lanes[0].clone()));
        let passes = [0, 1].map(|lane| InputEvent::Pass { lane, at: ms(400) });
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b1))),
            passes
        );
    }

    #[test]
    fn a_chaos_button_may_belong_to_two_lanes() {
        let chaos = |lane| ChaosButton {
            input: low(5),
            lane: Some(lane),
            switch: false,
        };
        let mut config = WiringConfig::new(vec![
            LaneConfig::new(low(1), None),
            LaneConfig::new(low(2), None),
        ]);
        config.chaos_buttons = vec![chaos(0), chaos(1)];
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            track_events(&mut tracker, &config, &record(1, 400, IDLE & !0b1_0000)),
            [TrackEvent::Chaos {
                lanes: Lanes::from([0, 1]),
                at: ms(400)
            }]
        );
    }

    /// What the service hears of `sample`.
    fn track_events(
        tracker: &mut Tracker,
        config: &WiringConfig,
        sample: &Sample,
    ) -> Vec<TrackEvent> {
        let events = tracker.sample(sample).into_iter();
        events
            .filter_map(|event| track_event(event, config))
            .collect()
    }

    /// Three lanes on inputs 1 to 3 with these chaos entries: input, lane
    /// and whether it is a switch.
    fn with_chaos(entries: &[(Input, Option<usize>, bool)]) -> WiringConfig {
        let lanes = [1, 2, 3].map(|input| LaneConfig::new(low(input), None));
        let mut config = WiringConfig::new(lanes.to_vec());
        config.chaos_buttons = entries
            .iter()
            .map(|&(input, lane, switch)| ChaosButton {
                input,
                lane,
                switch,
            })
            .collect();
        config
    }

    #[test]
    fn a_press_of_a_shared_chaos_button_names_all_its_lanes_once() {
        // Lane 2 has a button of its own beside the shared one.
        let config = with_chaos(&[
            (low(6), Some(1), false),
            (low(5), Some(2), false),
            (low(5), None, false),
            (low(5), Some(0), false),
            (low(5), Some(1), false),
            (low(5), Some(1), false),
        ]);
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        tracker.sample(&record(0, 100, IDLE));
        let chaos = |lanes: Lanes, at| TrackEvent::Chaos { lanes, at: ms(at) };
        let shared = track_events(&mut tracker, &config, &record(1, 400, IDLE & !0b1_0000));
        assert_eq!(shared, [chaos([0, 1, 2].into(), 400)]);
        assert_eq!(
            track_events(&mut tracker, &config, &record(2, 500, IDLE)),
            []
        );
        let own = track_events(&mut tracker, &config, &record(3, 600, IDLE & !0b10_0000));
        assert_eq!(own, [chaos(1.into(), 600)]);
    }

    #[test]
    fn two_chaos_buttons_pressed_at_once_stay_two() {
        // The second is pressed while its input is high: another button.
        let high = Input {
            number: 5,
            active: Level::High,
        };
        let config = with_chaos(&[
            (low(5), Some(0), false),
            (high, Some(1), false),
            (low(6), Some(2), false),
        ]);
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        tracker.sample(&record(0, 100, IDLE));
        let mut lanes = |sequence, at, inputs| -> Vec<Lanes> {
            track_events(&mut tracker, &config, &record(sequence, at, inputs))
                .iter()
                .map(|event| match event {
                    TrackEvent::Chaos { lanes, .. } => *lanes,
                    other => panic!("not expected: {other:?}"),
                })
                .collect()
        };
        assert_eq!(
            lanes(1, 400, IDLE & !0b11_0000),
            [Lanes::from(0), Lanes::from(2)]
        );
        assert_eq!(lanes(2, 500, IDLE), [Lanes::from(1)]);
    }

    #[test]
    fn a_shared_chaos_switch_is_one_switch_from_the_first_sample_on() {
        // A button on the same input stays a button.
        let config = with_chaos(&[
            (low(5), Some(2), true),
            (low(5), Some(0), true),
            (low(5), Some(1), false),
        ]);
        let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
        let switch = |on, at| TrackEvent::ChaosSwitch {
            lanes: Lanes::from([0, 2]),
            on,
            at: ms(at),
        };
        let on = IDLE & !0b1_0000;
        let first = Sample {
            polled_at: 100,
            ..record(0, 100, on)
        };
        assert_eq!(
            track_events(&mut tracker, &config, &first),
            [switch(true, 100)]
        );
        assert_eq!(
            track_events(&mut tracker, &config, &record(1, 400, IDLE)),
            [switch(false, 400)]
        );
        let button = TrackEvent::Chaos {
            lanes: 1.into(),
            at: ms(500),
        };
        assert_eq!(
            track_events(&mut tracker, &config, &record(2, 500, on)),
            [switch(true, 500), button]
        );
    }

    #[test]
    fn a_button_may_be_chaos_start_and_ready_in_one() {
        let mut tracker = sharing(|config| {
            config.chaos_buttons = vec![ChaosButton {
                input: low(5),
                lane: None,
                switch: false,
            }];
            config.start_buttons = vec![low(5)];
            config.ready_buttons = vec![ReadyButton {
                input: low(5),
                lane: 0,
            }];
        });
        let pressed = IDLE & !0b1_0000;
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, pressed))),
            [
                InputEvent::ChaosPressed {
                    button: 0,
                    at: ms(400)
                },
                InputEvent::ReadyPressed {
                    button: 0,
                    at: ms(400)
                },
            ]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(0, 1_400, pressed))),
            [InputEvent::StartPressed {
                button: 0,
                at: ms(1_400)
            }]
        );
    }

    #[test]
    fn a_ready_button_listed_twice_for_a_lane_is_pressed_once() {
        let mut tracker = sharing(|config| {
            config.lanes.push(LaneConfig::new(low(2), None));
            config.ready_buttons = [0, 0, 1]
                .map(|lane| ReadyButton {
                    input: low(5),
                    lane,
                })
                .to_vec();
        });
        assert_eq!(
            without_raw(tracker.sample(&record(1, 400, IDLE & !0b1_0000))),
            [ready(0, 400), ready(2, 400)].concat()
        );
    }

    #[test]
    fn an_untimed_change_makes_no_pass_but_ends_the_stop() {
        let mut tracker = sharing(|config| {
            config.lanes[0].refuel = zone(low(2), low(1));
            config.lanes[0].timing_points = vec![Some(low(1))];
        });
        assert_eq!(
            without_raw(tracker.untimed(&record(1, 400, IDLE & !0b1))),
            [InputEvent::RefuelExit {
                lane: 0,
                at: ms(400)
            }]
        );
        assert_eq!(tracker.inputs(), Some(IDLE & !0b1));
    }
}
