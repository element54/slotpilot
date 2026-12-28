//! What every Cockpit-XP connector keeps between its controller handle and its
//! reader thread, and how it hands on what the tracker reports.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{
    BestSample, ClockSample, Controller, ControllerInfo, Features, Io, Lights, PinName, TrackEvent,
};
use slotpilot_cc_wiring::{Ended, InputEvent, Inputs, LaneConfig, WiringConfig, track_event};
use slotpilot_core::Timestamp;

use crate::PowerError;

/// How long a chaos button must hold its level to count as pressed or
/// released. The controllers report every edge: a switch bounces for up to
/// some 25 ms, and interference from the track comes as pulses far below
/// 1 ms.
pub(crate) const CHAOS_SETTLE: Duration = Duration::from_millis(30);

/// How long closing waits for the reader thread to let go of the
/// controller: longer than a poll takes at most. One of the Cockpit-XP Arduino
/// Due sends two requests, each waiting up to six answer times of 200 ms
/// (emptying the port while in doubt, the answer's own time, and up to
/// four more for a late answer); one of the Cockpit-XP USB-Box takes two
/// transfers of 200 ms, after a timeout also emptying its endpoint.
const CLOSE_WAIT: Duration = Duration::from_secs(3);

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
    /// Whether the reader thread is to stop.
    closing: AtomicBool,
    /// Why the reader thread stopped, once it has.
    ended: Mutex<Option<Ended>>,
    /// The narrowest clock sample since the service last took one.
    samples: BestSample,
}

impl Shared {
    /// State for `lanes` lanes, all without power until the service asks
    /// for it, so a connection made during a pause switches no relay on.
    pub(crate) fn new(lanes: usize, now: Timestamp, inputs: u64) -> Shared {
        let shared = Shared {
            now_nanos: AtomicU64::new(0),
            inputs: AtomicU64::new(inputs),
            outputs: AtomicU64::new(0),
            power: Mutex::new(vec![false; lanes]),
            lights: Mutex::new(Lights::default()),
            direct_outputs: Mutex::new(None),
            closing: AtomicBool::new(false),
            ended: Mutex::new(None),
            samples: BestSample::new(),
        };
        shared.set_now(now);
        shared
    }

    pub(crate) fn set_now(&self, now: Timestamp) {
        let nanos = u64::try_from(now.since_origin().as_nanos()).unwrap_or(u64::MAX);
        self.now_nanos.store(nanos, Ordering::Relaxed);
    }

    pub(crate) fn now(&self) -> Timestamp {
        Timestamp::from_duration(Duration::from_nanos(self.now_nanos.load(Ordering::Relaxed)))
    }

    /// Keeps `sample` if it is the narrowest since the service last took
    /// one.
    pub(crate) fn sampled(&self, sample: ClockSample) {
        tracing::trace!(
            "clock sample: {:?} within {:?}",
            sample.device,
            sample.round_trip()
        );
        self.samples.offer(sample);
    }

    pub(crate) fn take_sample(&self) -> Option<ClockSample> {
        self.samples.take()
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

    /// Whether the reader thread, which holds one reference itself, is to
    /// go on: until it is told to stop or no controller handle is left.
    pub(crate) fn in_use(self: &Arc<Shared>) -> bool {
        Arc::strong_count(self) > 1 && !self.closing.load(Ordering::Relaxed)
    }

    /// Notes and logs why the reader thread of `controller` stopped. The
    /// thread has let go of the controller by then, so that it can be
    /// opened again.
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
    pub(crate) fn wanted_outputs(&self, config: &WiringConfig) -> u16 {
        let direct = *self.direct_outputs.lock().unwrap();
        direct.unwrap_or_else(|| {
            let lights = *self.lights.lock().unwrap();
            config.output_mask(&self.power.lock().unwrap(), lights)
        })
    }
}

/// The pins of a Cockpit-XP controller with `inputs` inputs and `outputs`
/// outputs, numbered from 1 without names: number `n` is an input up to
/// `inputs` and an output up to `outputs` (input `n` and output `n` are
/// different lines of the controller, but a track profile names them by
/// the same number).
pub(crate) fn numbered_pins(inputs: u8, outputs: u8) -> Vec<PinName> {
    (1..=inputs.max(outputs))
        .map(|number| PinName {
            number,
            label: String::new(),
            output_label: None,
            input: number <= inputs,
            output: number <= outputs,
            pull_up: false,
            pull_down: false,
        })
        .collect()
}

/// What a Cockpit-XP controller says about itself, as far as its handle needs
/// it.
pub trait CockpitXpDevice: Copy + Send + Sync + 'static {
    /// How many inputs it has; input `n` is bit `n - 1` of the input state.
    fn inputs(&self) -> u8;
    /// Number of outputs; output `n` is bit `n - 1` of the output mask.
    fn outputs(&self) -> u8;
    /// Its pins: every number up to its inputs and outputs, unless it
    /// leaves some out.
    fn pins(&self) -> Vec<PinName> {
        numbered_pins(self.inputs(), self.outputs())
    }
    /// The firmware version reported, as shown to the user.
    fn firmware(&self) -> Option<String>;
}

/// What `device` is, with the `features` its wiring gives it (none while
/// it has no wiring); `device_id` is how the service tells it apart (see
/// [`ControllerInfo::device_id`]), if it can.
pub(crate) fn controller_info(
    device: &impl CockpitXpDevice,
    features: Features,
    device_id: Option<String>,
) -> ControllerInfo {
    ControllerInfo {
        firmware: device.firmware(),
        inputs: Some(usize::from(device.inputs())),
        outputs: Some(usize::from(device.outputs())),
        features,
        device_id,
        pins: device.pins(),
    }
}

/// The handle of a Cockpit-XP controller: its clock, its lane power relays,
/// its outputs and the latest state of its inputs, kept up to date by the
/// connection's reader thread. `D` is what the controller said about
/// itself; [`CockpitXpDueController`](crate::due::CockpitXpDueController) and
/// [`CockpitXpUsbBoxController`](crate::usbbox::CockpitXpUsbBoxController) name the two
/// kinds and add their own getters and how soon their outputs switch.
pub struct CockpitXpHandle<D> {
    shared: Arc<Shared>,
    device: D,
    lanes: Vec<LaneConfig>,
    info: ControllerInfo,
    /// The number of the last input, up to which `io` gives the levels.
    last_input: u8,
}

impl<D: CockpitXpDevice> CockpitXpHandle<D> {
    /// The handle for `device` wired as `config`, sharing `shared` with the
    /// reader thread; `device_id` is how the service tells it apart (see
    /// [`ControllerInfo::device_id`]), if it can.
    pub(crate) fn new(
        shared: Arc<Shared>,
        device: D,
        config: &WiringConfig,
        device_id: Option<String>,
    ) -> CockpitXpHandle<D> {
        let info = controller_info(&device, config.features(), device_id);
        let inputs = info.pins.iter().filter(|pin| pin.input);
        CockpitXpHandle {
            shared,
            device,
            last_input: inputs.map(|pin| pin.number).max().unwrap_or(0),
            lanes: config.lanes.clone(),
            info,
        }
    }

    /// What the controller said about itself.
    pub(crate) fn device(&self) -> D {
        self.device
    }

    /// Why the connection ended, once it has; `None` while it runs.
    pub fn ended(&self) -> Option<Ended> {
        self.shared.ended()
    }

    /// Ends the connection, also while others still hold this controller,
    /// e.g. a race that has not got its next one yet; waits a moment for
    /// it, so that the controller is free for the next connection.
    pub fn close(&self) {
        self.shared.closing.store(true, Ordering::Relaxed);
        let until = Instant::now() + CLOSE_WAIT;
        while self.shared.ended().is_none() && Instant::now() < until {
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// The latest state of all inputs: input `n` is bit `n - 1`. For
    /// showing the inputs live while wiring a track.
    pub fn inputs(&self) -> u64 {
        self.shared.inputs()
    }

    /// Switches the track power of `lane` (counting from 0) on or off with
    /// the controller's next poll.
    pub fn set_power(&self, lane: usize, on: bool) -> Result<(), PowerError> {
        self.shared.set_lane_power(&self.lanes, lane, on)
    }

    /// Switches the track power of all lanes with a relay on or off.
    pub fn set_all_power(&self, on: bool) {
        self.shared.set_all_power(on);
    }

    /// The output mask last sent: output `n` is bit `n - 1`, set for on.
    pub fn outputs(&self) -> u16 {
        self.shared.outputs()
    }

    /// Sets every output directly to `mask` (output `n` is bit `n - 1`,
    /// set for on), e.g. to find out where a relay or light is wired,
    /// until `None` hands the outputs back to the lane power.
    pub fn set_outputs(&self, mask: Option<u16>) {
        self.shared.set_direct_outputs(mask);
    }

    /// Whether the power of `lane` is requested on; `None` without relay.
    pub fn power(&self, lane: usize) -> Option<bool> {
        self.shared.power(&self.lanes, lane)
    }
}

impl<D: CockpitXpDevice> Controller for CockpitXpHandle<D> {
    /// The controller time of the latest answer. It advances with every
    /// poll, a few milliseconds apart, and never reads the host clock.
    fn now(&self) -> Timestamp {
        self.shared.now()
    }

    /// Switches the relays of the lanes that have one; the rest of `power`
    /// is ignored.
    fn set_power(&self, power: &[bool]) {
        self.shared.request_power(power);
    }

    /// Switches the outputs of the start lights the wiring has.
    fn set_lights(&self, lights: Lights) {
        self.shared.request_lights(lights);
    }

    fn io(&self) -> Option<Io> {
        Some(Io {
            inputs: levels(self.inputs(), self.last_input),
            outputs: levels(u64::from(self.outputs()), self.device.outputs()),
        })
    }

    fn info(&self) -> ControllerInfo {
        self.info.clone()
    }

    /// The narrowest of the polls since the last call that told the
    /// controller's time.
    fn clock_sample(&self) -> Option<ClockSample> {
        self.shared.take_sample()
    }
}

/// The first 64 inputs of `inputs`: no Cockpit-XP controller has one above
/// (the Arduino Due's last is 48, a USB box's 16).
pub(crate) fn cockpitxp_inputs(inputs: Inputs) -> u64 {
    inputs as u64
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
    events: Vec<InputEvent>,
    config: &WiringConfig,
    passes: &Sender<TrackEvent>,
    inputs: &Sender<InputEvent>,
) -> bool {
    for event in events {
        match event {
            InputEvent::EventsLost { count } => {
                tracing::warn!("the controller lost {count} events");
            }
            InputEvent::InputsChanged { inputs, at } => {
                tracing::trace!("inputs {inputs:#x} at {at:?}");
            }
            _ => {}
        }
        if let Some(track_event) = track_event(event, config)
            && passes.send(track_event).is_err()
        {
            return false;
        }
        if !matches!(event, InputEvent::Pass { .. }) {
            // The extra stream is optional; nobody may be listening.
            let _ = inputs.send(event);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;
    use slotpilot_cc::Lanes;
    use slotpilot_cc_wiring::{ChaosButton, Input, Level};

    #[test]
    fn chaos_switches_are_handed_on_and_off_buttons_only_pressed() {
        let mut config = WiringConfig::new(Vec::new());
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
            InputEvent::ChaosPressed { button: 0, at },
            InputEvent::ChaosReleased { button: 0, at },
            InputEvent::ChaosPressed { button: 1, at },
            InputEvent::ChaosReleased { button: 1, at },
        ];
        assert!(forward(reported.to_vec(), &config, &passes, &inputs));
        drop(passes);
        assert_eq!(
            events.iter().collect::<Vec<_>>(),
            [
                TrackEvent::Chaos {
                    lanes: Lanes::from(1),
                    at
                },
                TrackEvent::ChaosSwitch {
                    lanes: Lanes::NONE,
                    on: true,
                    at
                },
                TrackEvent::ChaosSwitch {
                    lanes: Lanes::NONE,
                    on: false,
                    at
                },
            ]
        );
    }
}
