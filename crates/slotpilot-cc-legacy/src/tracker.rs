//! Turns input samples into lane passes and button presses.
//!
//! The legacy controllers report changes of their input state, not passes.
//! Each connector turns what its controller reports into [`Sample`]s; the
//! tracker compares each sample's input state with the previous one and
//! reports what changed on the configured inputs.

use slotpilot_core::Timestamp;

use crate::clock::ControllerClock;
#[cfg(test)]
use crate::config::ChaosButton;
use crate::config::{Input, LegacyConfig, RefuelInputs};

/// One report of a controller's inputs, on its own clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// The controller clock when it answered, in ticks.
    pub polled_at: u32,
    /// The controller clock when the inputs changed, in ticks; for a
    /// sample without an event, when they were read.
    pub happened_at: u32,
    /// The state of all inputs: input `n` is bit `n - 1`.
    pub inputs: u64,
    /// Whether the inputs changed to this state (an event), or this is
    /// only the current state with nothing new buffered.
    pub event: bool,
    /// Events the controller dropped before this one.
    pub lost: u8,
}

/// Something a legacy controller reported, on the controller clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyEvent {
    /// A car reached the start/finish sensor of `lane` (counting from 0).
    Pass { lane: usize, at: Timestamp },
    /// The start/finish sensor of `lane` is free again. Between
    /// [`LegacyEvent::Pass`] and this, a car stands on the sensor, which is
    /// also the refuel point.
    SensorFree { lane: usize, at: Timestamp },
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
    /// The raw state of all inputs changed: input `n` is bit `n - 1`.
    /// Meant for showing inputs live while wiring a track.
    InputsChanged { inputs: u64, at: Timestamp },
    /// The controller dropped `count` events because its buffer was full.
    EventsLost { count: u8 },
}

/// Keeps the last known input state and the controller clock.
#[derive(Debug, Clone)]
pub struct Tracker {
    sensors: Vec<Input>,
    /// By lane.
    refuel: Vec<Option<RefuelInputs>>,
    chaos_buttons: Vec<Input>,
    /// By chaos button: whether it is a switch.
    chaos_switches: Vec<bool>,
    clock: ControllerClock,
    inputs: Option<u64>,
}

impl Tracker {
    /// A tracker for the inputs in `config`, with a clock that counts as
    /// the controller's does.
    pub fn new(config: &LegacyConfig, clock: ControllerClock) -> Tracker {
        Tracker {
            sensors: config.lanes.iter().map(|lane| lane.sensor).collect(),
            refuel: config.lanes.iter().map(|lane| lane.refuel).collect(),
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
            clock,
            inputs: None,
        }
    }

    /// The controller time of the latest record, if any.
    pub fn now(&self) -> Option<Timestamp> {
        self.clock.now()
    }

    /// The input state after the latest record, if any.
    pub fn inputs(&self) -> Option<u64> {
        self.inputs
    }

    /// Takes in one sample and returns what it reports.
    ///
    /// The first sample only sets the input state, because nothing is
    /// known about the state before it; but it reports the chaos switches
    /// that are on, as pressed at the time it was polled. A sample without a new event
    /// updates the state silently: all events have been fetched by then,
    /// so it can only differ after lost events, whose time is unknown.
    pub fn sample(&mut self, record: &Sample) -> Vec<LegacyEvent> {
        self.clock.observe(record.polled_at);
        let mut events = Vec::new();
        if record.lost > 0 {
            events.push(LegacyEvent::EventsLost { count: record.lost });
        }
        let previous = self.inputs.replace(record.inputs);
        if previous.is_none()
            && let Some(at) = self.clock.now()
        {
            for (button, input) in self.chaos_buttons.iter().enumerate() {
                if self.chaos_switches[button] && input.is_active(record.inputs) {
                    events.push(LegacyEvent::ChaosPressed { button, at });
                }
            }
        }
        let Some(previous) = previous.filter(|_| record.event) else {
            return events;
        };
        if previous == record.inputs {
            return events;
        }
        let at = self.clock.timestamp(record.happened_at);
        let changed = |input: Input| {
            let now = input.is_active(record.inputs);
            (input.is_active(previous) != now).then_some(now)
        };
        let edges = |inputs: &[Input]| -> Vec<(usize, bool)> {
            inputs
                .iter()
                .enumerate()
                .filter_map(|(i, &input)| changed(input).map(|now| (i, now)))
                .collect()
        };
        for (lane, active) in edges(&self.sensors) {
            events.push(if active {
                LegacyEvent::Pass { lane, at }
            } else {
                LegacyEvent::SensorFree { lane, at }
            });
        }
        for (lane, refuel) in self.refuel.iter().enumerate() {
            let event = match *refuel {
                Some(RefuelInputs::Sensor(input)) => changed(input).map(|active| {
                    if active {
                        LegacyEvent::RefuelEnter { lane, at }
                    } else {
                        LegacyEvent::RefuelExit { lane, at }
                    }
                }),
                Some(RefuelInputs::Zone { entry, exit }) => {
                    if changed(entry) == Some(true) {
                        Some(LegacyEvent::RefuelEnter { lane, at })
                    } else if changed(exit) == Some(true) {
                        Some(LegacyEvent::RefuelExit { lane, at })
                    } else {
                        None
                    }
                }
                None => None,
            };
            events.extend(event);
        }
        for (button, active) in edges(&self.chaos_buttons) {
            events.push(if active {
                LegacyEvent::ChaosPressed { button, at }
            } else {
                LegacyEvent::ChaosReleased { button, at }
            });
        }
        events.push(LegacyEvent::InputsChanged {
            inputs: record.inputs,
            at,
        });
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{LaneConfig, Level};

    const IDLE: u64 = u64::MAX;

    fn low(number: u8) -> Input {
        Input {
            number,
            active: Level::Low,
        }
    }

    /// Two lanes on inputs 1 and 2, chaos buttons on inputs 5 and 6, all
    /// active low.
    fn tracker() -> Tracker {
        let mut config = LegacyConfig::new(vec![
            LaneConfig {
                sensor: low(1),
                power: None,
                refuel: None,
            },
            LaneConfig {
                sensor: low(2),
                power: None,
                refuel: None,
            },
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

    fn record(sequence: u8, happened_at: u32, inputs: u64) -> Sample {
        Sample {
            polled_at: happened_at + 2,
            happened_at,
            inputs,
            event: sequence != 0,
            lost: 0,
        }
    }

    fn without_raw(events: Vec<LegacyEvent>) -> Vec<LegacyEvent> {
        events
            .into_iter()
            .filter(|e| !matches!(e, LegacyEvent::InputsChanged { .. }))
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
                LegacyEvent::Pass {
                    lane: 1,
                    at: ms(1_234)
                },
                LegacyEvent::InputsChanged {
                    inputs: IDLE & !0b10,
                    at: ms(1_234)
                },
            ]
        );
        assert_eq!(tracker.now(), Some(ms(1_236)));
    }

    #[test]
    fn sensor_going_inactive_frees_the_lane() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        tracker.sample(&record(1, 200, IDLE & !0b01));
        assert_eq!(
            without_raw(tracker.sample(&record(2, 900, IDLE))),
            vec![LegacyEvent::SensorFree {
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
                LegacyEvent::Pass {
                    lane: 0,
                    at: ms(500)
                },
                LegacyEvent::Pass {
                    lane: 1,
                    at: ms(500)
                },
                LegacyEvent::ChaosPressed {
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
            vec![LegacyEvent::ChaosPressed {
                button: 1,
                at: ms(300)
            }]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(2, 700, IDLE))),
            vec![LegacyEvent::ChaosReleased {
                button: 1,
                at: ms(700)
            }]
        );
    }

    #[test]
    fn chaos_switches_on_at_the_first_sample_are_reported() {
        let mut config = LegacyConfig::new(Vec::new());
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
            vec![LegacyEvent::ChaosPressed {
                button: 0,
                at: ms(102)
            }]
        );
        assert_eq!(tracker.sample(&record(0, 200, IDLE & !0b11_0000)), vec![]);
    }

    #[test]
    fn unconfigured_inputs_only_report_the_raw_state() {
        let mut tracker = tracker();
        tracker.sample(&record(0, 100, IDLE));
        assert_eq!(
            tracker.sample(&record(1, 300, IDLE & !(1 << 20))),
            vec![LegacyEvent::InputsChanged {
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
            vec![LegacyEvent::EventsLost { count: 4 }]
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
            vec![LegacyEvent::Pass {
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
            vec![LegacyEvent::Pass {
                lane: 0,
                at: ms(u64::from(u32::MAX) + 500)
            }]
        );
    }

    /// Lane 1 on input 1 with a refuel sensor on input 3, lane 2 on input
    /// 2 with a refuel zone from input 4 to input 7, all active low.
    fn refuel_tracker() -> Tracker {
        let config = LegacyConfig::new(vec![
            LaneConfig {
                sensor: low(1),
                power: None,
                refuel: Some(RefuelInputs::Sensor(low(3))),
            },
            LaneConfig {
                sensor: low(2),
                power: None,
                refuel: Some(RefuelInputs::Zone {
                    entry: low(4),
                    exit: low(7),
                }),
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
            vec![LegacyEvent::RefuelEnter {
                lane: 0,
                at: ms(400)
            }]
        );
        assert_eq!(
            without_raw(tracker.sample(&record(2, 3_400, IDLE))),
            vec![LegacyEvent::RefuelExit {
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
            vec![LegacyEvent::RefuelEnter {
                lane: 1,
                at: ms(400)
            }]
        );
        // The car moves on past the entry: still in the zone.
        assert_eq!(without_raw(tracker.sample(&record(2, 450, IDLE))), vec![]);
        assert_eq!(
            without_raw(tracker.sample(&record(3, 5_000, IDLE & !0b100_0000))),
            vec![LegacyEvent::RefuelExit {
                lane: 1,
                at: ms(5_000)
            }]
        );
        assert_eq!(without_raw(tracker.sample(&record(4, 5_050, IDLE))), vec![]);
    }
}
