//! What every legacy connector keeps between its controller handle and its
//! reader thread, and how it hands on what the tracker reports.

use std::fmt;
use std::io;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use slotpilot_cc::{Lights, TrackEvent};
use slotpilot_core::Timestamp;

use crate::{LaneConfig, LegacyConfig, LegacyEvent, PowerError};

/// Why a reader thread stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// Nobody uses the connection any more.
    Closed,
    /// The controller left this many requests in a row unanswered.
    NoAnswer { missed: u32 },
    /// Reading or writing failed, or an answer made no sense; the system's
    /// own words.
    Failed(String),
}

impl From<io::Error> for Ended {
    fn from(error: io::Error) -> Ended {
        Ended::Failed(error.to_string())
    }
}

impl fmt::Display for Ended {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ended::Closed => write!(f, "closed"),
            Ended::NoAnswer { missed } => write!(f, "no answer to {missed} requests in a row"),
            Ended::Failed(message) => write!(f, "{message}"),
        }
    }
}

impl Ended {
    /// Logs why the connection to `controller` ended: a warning unless it
    /// was closed on purpose.
    pub(crate) fn log(&self, controller: &str) {
        match self {
            Ended::Closed => tracing::debug!("{controller}: connection closed"),
            ended => tracing::warn!("{controller}: connection ended: {ended}"),
        }
    }
}

/// State shared between a controller handle and its reader thread.
pub(crate) struct Shared {
    /// Latest controller time in nanoseconds.
    now_nanos: AtomicU64,
    /// Latest input state.
    inputs: AtomicU64,
    /// The output mask last sent.
    outputs: AtomicU64,
    /// Requested power per lane.
    power: Mutex<Vec<bool>>,
    /// The start lights to show.
    lights: Mutex<Lights>,
    /// An output mask set directly, which wins over the lane power.
    direct_outputs: Mutex<Option<u16>>,
    /// Why the reader thread stopped, once it has.
    ended: Mutex<Option<Ended>>,
}

impl Shared {
    /// State for `lanes` lanes, all with power on.
    pub(crate) fn new(lanes: usize, now: Timestamp, inputs: u64) -> Shared {
        let shared = Shared {
            now_nanos: AtomicU64::new(0),
            inputs: AtomicU64::new(inputs),
            outputs: AtomicU64::new(0),
            power: Mutex::new(vec![true; lanes]),
            lights: Mutex::new(Lights::default()),
            direct_outputs: Mutex::new(None),
            ended: Mutex::new(None),
        };
        shared.set_now(now);
        shared
    }

    pub(crate) fn set_now(&self, now: Timestamp) {
        let nanos = now.since(Timestamp::from_millis(0)).unwrap_or_default();
        let nanos = u64::try_from(nanos.as_nanos()).unwrap_or(u64::MAX);
        self.now_nanos.store(nanos, Ordering::Relaxed);
    }

    pub(crate) fn now(&self) -> Timestamp {
        Timestamp::from_duration(Duration::from_nanos(self.now_nanos.load(Ordering::Relaxed)))
    }

    pub(crate) fn set_inputs(&self, inputs: u64) {
        self.inputs.store(inputs, Ordering::Relaxed);
    }

    pub(crate) fn inputs(&self) -> u64 {
        self.inputs.load(Ordering::Relaxed)
    }

    /// Notes the output mask just sent.
    pub(crate) fn sent_outputs(&self, mask: u16) {
        let before = self.outputs.swap(u64::from(mask), Ordering::Relaxed);
        if before != u64::from(mask) {
            tracing::trace!("outputs set to {mask:#06x}");
        }
    }

    /// Notes and logs why the reader thread of `controller` stops.
    pub(crate) fn set_ended(&self, controller: &str, ended: Ended) {
        ended.log(controller);
        *self.ended.lock().unwrap() = Some(ended);
    }

    /// Why the reader thread stopped, if it has.
    pub(crate) fn ended(&self) -> Option<Ended> {
        self.ended.lock().unwrap().clone()
    }

    pub(crate) fn outputs(&self) -> u16 {
        self.outputs.load(Ordering::Relaxed) as u16
    }

    /// Takes the requested power per lane; entries past the last lane are
    /// ignored.
    pub(crate) fn request_power(&self, power: &[bool]) {
        let mut requested = self.power.lock().unwrap();
        for (requested, on) in requested.iter_mut().zip(power) {
            *requested = *on;
        }
    }

    /// Takes the start lights to show.
    pub(crate) fn request_lights(&self, lights: Lights) {
        *self.lights.lock().unwrap() = lights;
    }

    /// Switches the power of `lane`, if it has a relay in `lanes`.
    pub(crate) fn set_lane_power(
        &self,
        lanes: &[LaneConfig],
        lane: usize,
        on: bool,
    ) -> Result<(), PowerError> {
        let config = lanes.get(lane).ok_or(PowerError::UnknownLane)?;
        if config.power.is_none() {
            return Err(PowerError::NoRelay);
        }
        self.power.lock().unwrap()[lane] = on;
        Ok(())
    }

    pub(crate) fn set_all_power(&self, on: bool) {
        self.power.lock().unwrap().fill(on);
    }

    /// Whether the power of `lane` is requested on; `None` without relay.
    pub(crate) fn power(&self, lanes: &[LaneConfig], lane: usize) -> Option<bool> {
        let power = self.power.lock().unwrap();
        power
            .get(lane)
            .copied()
            .filter(|_| lanes[lane].power.is_some())
    }

    pub(crate) fn set_direct_outputs(&self, mask: Option<u16>) {
        *self.direct_outputs.lock().unwrap() = mask;
    }

    /// The output mask to send now: the one set directly, else the one
    /// that switches the lanes' power and the start lights as requested.
    pub(crate) fn wanted_outputs(&self, config: &LegacyConfig) -> u16 {
        let direct = *self.direct_outputs.lock().unwrap();
        direct.unwrap_or_else(|| {
            let lights = *self.lights.lock().unwrap();
            config.output_mask(&self.power.lock().unwrap(), lights)
        })
    }
}

/// The levels of the first `count` bits of `mask`, for showing them.
pub(crate) fn levels(mask: u64, count: u8) -> Vec<bool> {
    (0..count).map(|bit| mask >> bit & 1 == 1).collect()
}

/// Hands on what the tracker reported: passes, freed sensors, timing
/// points, speed traps, refuel points and pressed chaos buttons as track events on `passes`; all but
/// passes on the optional `inputs`. Returns `false` once nobody listens
/// for passes any more.
pub(crate) fn forward(
    events: Vec<LegacyEvent>,
    config: &LegacyConfig,
    passes: &Sender<TrackEvent>,
    inputs: &Sender<LegacyEvent>,
) -> bool {
    for event in events {
        match event {
            LegacyEvent::EventsLost { count } => {
                tracing::warn!("the controller lost {count} events");
            }
            LegacyEvent::InputsChanged { inputs, at } => {
                tracing::trace!("inputs {inputs:#x} at {at:?}");
            }
            _ => {}
        }
        if let Some(track_event) = track_event(event, config)
            && passes.send(track_event).is_err()
        {
            return false;
        }
        if !matches!(event, LegacyEvent::Pass { .. }) {
            // The extra stream is optional; nobody may be listening.
            let _ = inputs.send(event);
        }
    }
    true
}

/// The track event that `event` is for the service, if any: passes, freed
/// sensors, timing points, speed traps, refuel points and chaos buttons and
/// switches as `config` wires them.
pub fn track_event(event: LegacyEvent, config: &LegacyConfig) -> Option<TrackEvent> {
    match event {
        LegacyEvent::Pass { lane, at } => Some(TrackEvent::Pass { lane, at }),
        LegacyEvent::SensorFree { lane, at } => Some(TrackEvent::Leave { lane, at }),
        LegacyEvent::TimingPoint { lane, point, at } => Some(TrackEvent::Sector {
            lane,
            sector: point,
            at,
        }),
        LegacyEvent::SpeedTrap { lane, entered, at } => {
            Some(TrackEvent::SpeedTrap { lane, entered, at })
        }
        LegacyEvent::RefuelEnter { lane, at } => Some(TrackEvent::RefuelEnter { lane, at }),
        LegacyEvent::RefuelExit { lane, at } => Some(TrackEvent::RefuelExit { lane, at }),
        LegacyEvent::ChaosPressed { button, at } => {
            config.chaos_buttons.get(button).map(|button| {
                if button.switch {
                    TrackEvent::ChaosSwitch {
                        lane: button.lane,
                        on: true,
                        at,
                    }
                } else {
                    TrackEvent::Chaos {
                        lane: button.lane,
                        at,
                    }
                }
            })
        }
        LegacyEvent::ChaosReleased { button, at } => config
            .chaos_buttons
            .get(button)
            .filter(|button| button.switch)
            .map(|button| TrackEvent::ChaosSwitch {
                lane: button.lane,
                on: false,
                at,
            }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;
    use crate::{ChaosButton, Input, Level};

    #[test]
    fn chaos_switches_are_handed_on_and_off_buttons_only_pressed() {
        let mut config = LegacyConfig::new(Vec::new());
        config.chaos_buttons = [(Some(1), false), (None, true)]
            .map(|(lane, switch)| ChaosButton {
                input: Input {
                    number: 5,
                    active: Level::Low,
                },
                lane,
                switch,
            })
            .to_vec();
        let (passes, events) = channel();
        let (inputs, _raw) = channel();
        let at = Timestamp::from_millis(500);
        let reported = [
            LegacyEvent::ChaosPressed { button: 0, at },
            LegacyEvent::ChaosReleased { button: 0, at },
            LegacyEvent::ChaosPressed { button: 1, at },
            LegacyEvent::ChaosReleased { button: 1, at },
        ];
        assert!(forward(reported.to_vec(), &config, &passes, &inputs));
        drop(passes);
        assert_eq!(
            events.iter().collect::<Vec<_>>(),
            [
                TrackEvent::Chaos { lane: Some(1), at },
                TrackEvent::ChaosSwitch {
                    lane: None,
                    on: true,
                    at
                },
                TrackEvent::ChaosSwitch {
                    lane: None,
                    on: false,
                    at
                },
            ]
        );
    }
}
