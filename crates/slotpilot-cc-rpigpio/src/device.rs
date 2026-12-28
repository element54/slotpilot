//! The connection: a thread that reads the inputs, and the handle that
//! switches the outputs.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{ClockSample, Connection, Controller, ControllerInfo, Io, Lights, TrackEvent};
use slotpilot_cc_wiring::clock::ControllerClock;
use slotpilot_cc_wiring::tracker::{Sample, Tracker};
use slotpilot_cc_wiring::{
    ConfigError, Ended, InputEvent, Inputs, Level, PinMode, PinSetup, Pull, WiringConfig,
    track_event,
};
use slotpilot_core::{LockExt, Timestamp};

use crate::debounce::{Change, Debouncer};
use crate::header::{
    CONSUMER, Clock, Edge, Header, InputLine, InputLines, OutputLine, OutputLines,
};
use crate::{DEVICE_ID, OpenError, PINS, PULLED_UP, SECOND_JOB, pin_names};

const NAME: &str = "Raspberry Pi GPIO";

/// How long a sensor must hold its level, as on an OSRP device.
const SENSOR_DEBOUNCE: Duration = Duration::from_micros(500);
/// How long a chaos button must hold its level, as on an OSRP device.
const BUTTON_DEBOUNCE: Duration = Duration::from_millis(20);
/// How long an edge may take from the kernel's interrupt handler, which
/// stamps it, until it can be read.
const ON_ITS_WAY: Duration = Duration::from_millis(1);
/// How long the reader waits for edges at most, before it looks whether
/// the connection is still wanted.
const IDLE: Duration = Duration::from_millis(50);
/// About the most edges taken in at once, so that the reader stays in
/// charge while an input never rests.
const EDGES_AT_ONCE: usize = 2048;
/// How long closing waits for the reader to let go of the inputs.
const CLOSE_WAIT: Duration = Duration::from_secs(1);

/// The GPIO pins of this Raspberry Pi, taken.
pub struct RpiGpio {
    /// The clock, the outputs and what happens on the track, as every
    /// connector delivers them.
    pub connection: Connection,
    /// The same controller as in `connection`, with its extra controls.
    pub controller: Arc<RpiGpioController>,
    /// Everything else the inputs report: sensors freed, refuel points,
    /// chaos buttons, raw input changes and lost edges. Nobody has to read
    /// this; it may be dropped.
    pub inputs: Receiver<InputEvent>,
}

/// What the pins are set up as, worked out from the wiring.
struct Plan {
    /// By pin, with the debounce time.
    inputs: BTreeMap<u8, (Pull, Duration)>,
    /// By pin, with the level at which the load is off.
    outputs: BTreeMap<u8, bool>,
}

impl Plan {
    /// The plan for `config`, with the pins `used` by something else.
    fn new(config: &WiringConfig, used: &BTreeMap<u8, String>) -> Result<Plan, OpenError> {
        config
            .validate(*PINS.end(), *PINS.end())
            .map_err(OpenError::Config)?;
        let mut inputs = BTreeMap::new();
        let sensors = config.lanes.iter().flat_map(|lane| lane.inputs());
        let buttons = config
            .chaos_buttons
            .iter()
            .map(|button| button.input)
            .chain(config.start_buttons.iter().copied())
            .chain(config.ready_buttons.iter().map(|button| button.input));
        let wired = sensors
            .map(|input| (input, SENSOR_DEBOUNCE))
            .chain(buttons.map(|input| (input, BUTTON_DEBOUNCE)));
        for (input, debounce) in wired {
            if !PINS.contains(&input.number) {
                return Err(OpenError::Config(ConfigError::NoSuchInput(input.number)));
            }
            // An open input then reads as inactive; one with several roles
            // for its first.
            let pull = match input.active {
                Level::Low => Pull::Up,
                Level::High if PULLED_UP.contains(&input.number) => Pull::None,
                Level::High => Pull::Down,
            };
            // A sensor that is a button too is debounced as a sensor: a
            // button's longer time would lose passes.
            inputs
                .entry(input.number)
                .and_modify(|(_, known): &mut (Pull, Duration)| *known = debounce.min(*known))
                .or_insert((pull, debounce));
        }
        let mut outputs = BTreeMap::new();
        for (&pin, &high) in &levels(config, &[], Lights::default()) {
            if !PINS.contains(&pin) {
                return Err(OpenError::Config(ConfigError::NoSuchOutput(pin)));
            }
            outputs.insert(pin, high);
        }
        let mut plan = Plan { inputs, outputs };
        match &config.pin_setup {
            PinSetup::Wiring => {}
            PinSetup::Every => {
                // Not left off: the service itself still has them, as the
                // race's connection is closing for this test.
                if let Some((&pin, by)) = used.iter().find(|(_, by)| *by == CONSUMER) {
                    let by = by.clone();
                    return Err(OpenError::InUse { pin, by });
                }
                for pin in PINS {
                    if !plan.has(pin) && !used.contains_key(&pin) && !SECOND_JOB.contains(&pin) {
                        plan.inputs.insert(pin, (Pull::Up, SENSOR_DEBOUNCE));
                    }
                }
            }
            PinSetup::Chosen(chosen) => {
                for (&pin, mode) in chosen {
                    if plan.has(pin) {
                        continue;
                    }
                    let offered = PINS.contains(&pin);
                    match mode {
                        PinMode::Off => {}
                        PinMode::Input(_) if !offered => {
                            return Err(OpenError::Config(ConfigError::NoSuchInput(pin)));
                        }
                        PinMode::Output if !offered => {
                            return Err(OpenError::Config(ConfigError::NoSuchOutput(pin)));
                        }
                        PinMode::Input(Pull::Down) if PULLED_UP.contains(&pin) => {
                            return Err(OpenError::NoPullDown(pin));
                        }
                        PinMode::Input(pull) => {
                            plan.inputs.insert(pin, (*pull, SENSOR_DEBOUNCE));
                        }
                        PinMode::Output => {
                            plan.outputs.insert(pin, false);
                        }
                    }
                }
            }
        }
        if let Some(&pin) = plan
            .inputs
            .keys()
            .find(|pin| plan.outputs.contains_key(pin))
        {
            return Err(OpenError::Twice(pin));
        }
        if let Some((&pin, by)) = used.iter().find(|(pin, _)| plan.has(**pin)) {
            return Err(OpenError::InUse {
                pin,
                by: by.clone(),
            });
        }
        Ok(plan)
    }

    fn has(&self, pin: u8) -> bool {
        self.inputs.contains_key(&pin) || self.outputs.contains_key(&pin)
    }

    fn input_lines(&self) -> Vec<InputLine> {
        let inputs = self.inputs.iter();
        inputs
            .map(|(&pin, &(pull, _))| InputLine { pin, pull })
            .collect()
    }

    fn output_lines(&self) -> Vec<OutputLine> {
        let outputs = self.outputs.iter();
        outputs
            .map(|(&pin, &high)| OutputLine {
                pin,
                high,
                pull: if high { Pull::Up } else { Pull::Down },
            })
            .collect()
    }

    fn setup(&self) -> BTreeMap<u8, PinMode> {
        let inputs = self.inputs.iter();
        inputs
            .map(|(&pin, &(pull, _))| (pin, PinMode::Input(pull)))
            .chain(self.outputs.keys().map(|&pin| (pin, PinMode::Output)))
            .collect()
    }
}

/// Every wired output with its level (high or not) for `power` and
/// `lights`.
fn levels(config: &WiringConfig, power: &[bool], lights: Lights) -> BTreeMap<u8, bool> {
    config
        .switched_outputs(power, lights)
        .into_iter()
        .map(|(output, on)| (output.number, on == (output.on == Level::High)))
        .collect()
}

/// The outputs, and what they are to show.
struct Outputs {
    /// `None` once let go of.
    lines: Option<Box<dyn OutputLines>>,
    /// The level of each at which its load is off.
    safe: BTreeMap<u8, bool>,
    power: Vec<bool>,
    lights: Lights,
    /// Levels set directly, which win over the lane power and the lights.
    direct: Option<BTreeMap<u8, bool>>,
    /// The levels set last.
    levels: BTreeMap<u8, bool>,
    /// Why they could not be set.
    failed: Option<String>,
}

impl Outputs {
    /// Sets what `config` makes of the power and the lights.
    fn switch(&mut self, config: &WiringConfig) {
        // Outputs set up beside the wiring stay at their safe level.
        let mut wanted = self.safe.clone();
        wanted.extend(levels(config, &self.power, self.lights));
        for (pin, high) in self.direct.iter().flatten() {
            if let Some(level) = wanted.get_mut(pin) {
                *level = *high;
            }
        }
        if wanted != self.levels {
            self.set(wanted);
        }
    }

    fn set(&mut self, wanted: BTreeMap<u8, bool>) {
        let Some(lines) = &mut self.lines else {
            return;
        };
        match lines.set(&wanted) {
            Ok(()) => {
                tracing::trace!("{NAME}: outputs {wanted:?}");
                self.levels = wanted;
            }
            Err(error) => self.failed = Some(error.to_string()),
        }
    }

    /// Switches every load off and lets go of the outputs.
    fn release(&mut self) {
        if self.lines.is_none() {
            return;
        }
        self.failed = None;
        self.set(self.safe.clone());
        if let Some(error) = &self.failed {
            tracing::error!("{NAME}: cannot switch the outputs off: {error}");
        }
        self.lines = None;
    }
}

/// What the handle and the reader share.
struct Shared {
    clock: Arc<dyn Clock>,
    /// When the connection opened, on `clock`: the zero of its own time.
    origin: Duration,
    outputs: Mutex<Outputs>,
    inputs: Mutex<Inputs>,
    closing: AtomicBool,
    ended: Mutex<Option<Ended>>,
}

impl Shared {
    /// `at`, a time of `clock`, in whole microseconds since the connection
    /// opened.
    fn micros(&self, at: Duration) -> u64 {
        let since = at.saturating_sub(self.origin).as_micros();
        u64::try_from(since).unwrap_or(u64::MAX)
    }

    /// The same as the tracker takes it: it reads a count that wrapped as
    /// the one nearest to the time it knows.
    fn ticks(&self, at: Duration) -> u32 {
        self.micros(at) as u32
    }

    fn now(&self) -> Timestamp {
        Timestamp::from_duration(Duration::from_micros(self.micros(self.clock.now())))
    }
}

/// Every connection of this process that has outputs.
static OPEN: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());

/// Switches off whatever any connection has on and lets go of its outputs:
/// for a process about to end without closing its connections first.
pub fn make_safe() {
    let open = std::mem::take(&mut *OPEN.lock_or_recover());
    for shared in open.iter().filter_map(Weak::upgrade) {
        shared.outputs.lock_or_recover().release();
    }
}

/// Takes the pins of `header` that `config` wires, every output at its safe
/// level, and starts reading the inputs on a thread of its own.
pub fn start(header: &dyn Header, config: WiringConfig) -> Result<RpiGpio, OpenError> {
    let plan = Plan::new(&config, &header.in_use()?)?;
    let clock = header.clock();
    let origin = clock.now();
    let (mut lines, outputs) = header.request(&plan.input_lines(), &plan.output_lines())?;
    // Edges from before are in the levels read now.
    let since = clock.now();
    let inputs = lines.levels().map_err(OpenError::Io)?;

    let shared = Arc::new(Shared {
        clock,
        origin,
        outputs: Mutex::new(Outputs {
            lines: Some(outputs),
            safe: plan.outputs.clone(),
            power: vec![false; config.lanes.len()],
            lights: Lights::default(),
            direct: None,
            levels: plan.outputs.clone(),
            failed: None,
        }),
        inputs: Mutex::new(inputs),
        closing: AtomicBool::new(false),
        ended: Mutex::new(None),
    });
    let highest = usize::from(*PINS.end());
    let handle = Arc::new(());
    let controller = Arc::new(RpiGpioController {
        shared: shared.clone(),
        info: ControllerInfo {
            firmware: None,
            inputs: Some(highest),
            outputs: Some(highest),
            features: config.features(),
            device_id: Some(DEVICE_ID.into()),
            pins: pin_names(),
        },
        setup: plan.setup(),
        config: config.clone(),
        _handle: handle.clone(),
    });
    let mut debouncer = Debouncer::default();
    for (&pin, &(_, debounce)) in &plan.inputs {
        debouncer.add(pin, is_high(inputs, pin), debounce);
    }
    let reader = Reader {
        lines,
        pins: plan.inputs.keys().copied().collect(),
        since,
        seq: 0,
        pin_seq: BTreeMap::new(),
        debouncer,
        tracker: Tracker::new(&config, ControllerClock::new(Duration::from_micros(1))),
        inputs,
        config,
        shared: shared.clone(),
        handle: Arc::downgrade(&handle),
    };
    drop(handle);

    let (passes, passes_rx) = mpsc::channel();
    let (changes, changes_rx) = mpsc::channel();
    let finish = Finish {
        shared: shared.clone(),
        ended: Ended::Failed("the reader stopped unexpectedly".into()),
    };
    {
        let mut open = OPEN.lock_or_recover();
        open.retain(|other| other.strong_count() > 0);
        open.push(Arc::downgrade(&shared));
    }
    thread::Builder::new()
        .name("rpi-gpio".into())
        .spawn(move || {
            // Dropped in reverse, also by a panic: first the inputs, then
            // the outputs are let go of, and only then do the events end,
            // which says that the pins are free again.
            let events = (passes, changes);
            let mut finish = finish;
            let mut reader = reader;
            finish.ended = reader.run(&events.0, &events.1);
        })
        .map_err(OpenError::Io)?;
    tracing::info!(
        "{NAME}: {} inputs, {} outputs",
        plan.inputs.len(),
        plan.outputs.len()
    );
    Ok(RpiGpio {
        connection: Connection {
            controller: controller.clone(),
            events: passes_rx,
        },
        controller,
        inputs: changes_rx,
    })
}

fn is_high(inputs: Inputs, pin: u8) -> bool {
    inputs >> (pin - 1) & 1 == 1
}

/// Switches the outputs off and says why the reader ended, when dropped.
struct Finish {
    shared: Arc<Shared>,
    ended: Ended,
}

impl Drop for Finish {
    fn drop(&mut self) {
        self.shared.outputs.lock_or_recover().release();
        self.ended.log(NAME);
        *self.shared.ended.lock_or_recover() = Some(self.ended.clone());
    }
}

/// The reader thread's state.
struct Reader {
    lines: Box<dyn InputLines>,
    pins: Vec<u8>,
    /// Edges before this are in the first levels read.
    since: Duration,
    /// The number of the last edge, of all inputs and by pin.
    seq: u32,
    pin_seq: BTreeMap<u8, u32>,
    debouncer: Debouncer,
    tracker: Tracker,
    /// The debounced levels.
    inputs: Inputs,
    config: WiringConfig,
    shared: Arc<Shared>,
    /// Held by the controller handle.
    handle: Weak<()>,
}

impl Reader {
    /// Reads until nobody uses the connection any more or the pins fail.
    fn run(&mut self, passes: &Sender<TrackEvent>, changes: &Sender<InputEvent>) -> Ended {
        let now = self.shared.clock.now();
        let mut events = self.sample(now, now, false, 0);
        loop {
            if !self.forward(&events, passes, changes) {
                return Ended::Closed;
            }
            if self.handle.strong_count() == 0 || self.shared.closing.load(Ordering::Relaxed) {
                return Ended::Closed;
            }
            if let Some(error) = self.shared.outputs.lock_or_recover().failed.clone() {
                return Ended::Failed(format!("cannot set the outputs: {error}"));
            }
            events = match self.read() {
                Ok(events) => events,
                Err(error) => return error.into(),
            };
        }
    }

    /// Waits for what comes next and takes it in.
    fn read(&mut self) -> io::Result<Vec<InputEvent>> {
        let now = self.shared.clock.now();
        let timeout = self
            .debouncer
            .next_due()
            .map_or(IDLE, |due| (due + ON_ITS_WAY).saturating_sub(now))
            .min(IDLE);
        self.lines.wait(timeout)?;
        // Before the edges are read: all up to a moment ago are among them.
        let now = self.shared.clock.now();
        let edges = self.lines.edges(EDGES_AT_ONCE)?;
        let settled = match edges.last() {
            Some(last) if edges.len() >= EDGES_AT_ONCE => last.at,
            _ => now.saturating_sub(ON_ITS_WAY),
        };
        let mut changes = Vec::new();
        let mut missing = false;
        let mut lost = 0u32;
        for edge in edges {
            let (gap, pin_gap) = self.count(&edge);
            missing |= gap;
            lost = lost.saturating_add(pin_gap);
            if edge.at >= self.since {
                changes.extend(self.debouncer.edge(edge.pin, edge.high, edge.at));
            }
        }
        if missing {
            // Any input may have changed without its edge: without this, a
            // chaos button would stay pressed until pressed again.
            let levels = self.lines.levels()?;
            let at = self.shared.clock.now();
            for &pin in &self.pins {
                self.debouncer.read(pin, is_high(levels, pin), at);
            }
        }
        changes.extend(self.debouncer.settle(settled));
        changes.sort_by_key(|change| change.at);

        let mut events = Vec::new();
        if lost > 0 {
            let lost = u8::try_from(lost).unwrap_or(u8::MAX);
            events.extend(self.sample(now, now, false, lost));
        }
        for change in changes {
            let bit = 1 << (change.pin - 1);
            if change.high {
                self.inputs |= bit;
            } else {
                self.inputs &= !bit;
            }
            events.extend(if self.untimed(&change) {
                self.tracker.untimed(&self.record(now, change.at, false, 0))
            } else {
                self.sample(now, change.at, true, 0)
            });
        }
        *self.shared.inputs.lock_or_recover() = self.inputs;
        // Also without news, so that the tracker's clock never falls behind
        // by more than it can count.
        events.extend(self.sample(now, now, false, 0));
        Ok(events)
    }

    /// Counts `edge`: whether edges before it are missing, and how many of
    /// its own input are known to be lost. Edges of one input so close that
    /// the kernel made one of them are missing but not lost.
    fn count(&mut self, edge: &Edge) -> (bool, u32) {
        let missing = edge.seq != self.seq.wrapping_add(1);
        self.seq = edge.seq;
        let last = self.pin_seq.insert(edge.pin, edge.pin_seq).unwrap_or(0);
        let lost = edge.pin_seq.wrapping_sub(last).wrapping_sub(1);
        (missing, lost)
    }

    /// Whether `change` is a car reaching a sensor that times it, at a
    /// time nobody knows: that is no pass. A car leaving a sensor and all
    /// else, also what shares the sensor's input, counts from when it was
    /// seen.
    fn untimed(&self, change: &Change) -> bool {
        change.unsure
            && self.config.lanes.iter().any(|lane| {
                let trap = lane.speed_trap.into_iter().flat_map(|t| [t.entry, t.exit]);
                lane.sensor
                    .into_iter()
                    .chain(lane.timing_points.iter().flatten().copied())
                    .chain(trap)
                    .any(|input| input.number == change.pin && input.is_active(self.inputs))
            })
    }

    /// Hands the debounced levels to the tracker.
    fn sample(&mut self, now: Duration, at: Duration, event: bool, lost: u8) -> Vec<InputEvent> {
        self.tracker.sample(&self.record(now, at, event, lost))
    }

    /// The debounced levels as the tracker takes them.
    fn record(&self, now: Duration, at: Duration, event: bool, lost: u8) -> Sample {
        Sample {
            polled_at: self.shared.ticks(now),
            happened_at: self.shared.ticks(at),
            inputs: self.inputs,
            event,
            lost,
        }
    }

    /// Hands on what the tracker reported; `false` once nobody listens for
    /// track events any more.
    fn forward(
        &self,
        events: &[InputEvent],
        passes: &Sender<TrackEvent>,
        changes: &Sender<InputEvent>,
    ) -> bool {
        for &event in events {
            if let InputEvent::EventsLost { count } = event {
                tracing::warn!("{NAME}: lost {count} edges or more");
            }
            if let Some(track_event) = track_event(event, &self.config)
                && passes.send(track_event).is_err()
            {
                return false;
            }
            if !matches!(event, InputEvent::Pass { .. }) {
                // Nobody may be listening.
                let _ = changes.send(event);
            }
        }
        true
    }
}

/// The handle of the pins: their clock, their outputs and the levels of
/// the inputs.
pub struct RpiGpioController {
    shared: Arc<Shared>,
    info: ControllerInfo,
    setup: BTreeMap<u8, PinMode>,
    config: WiringConfig,
    /// Tells the reader that the handle is still there.
    _handle: Arc<()>,
}

impl RpiGpioController {
    /// What each pin taken is set up as.
    pub fn setup(&self) -> &BTreeMap<u8, PinMode> {
        &self.setup
    }

    /// The debounced levels of the inputs: pin `n` is bit `n - 1`.
    pub fn inputs(&self) -> Inputs {
        *self.shared.inputs.lock_or_recover()
    }

    /// Sets outputs directly (pin, high), e.g. to find out where a relay
    /// is wired, until `None` hands them back to the lane power and the
    /// start lights. Pins that are no outputs are ignored.
    pub fn set_outputs(&self, levels: Option<BTreeMap<u8, bool>>) {
        self.switch(|outputs| outputs.direct = levels);
    }

    /// Why the connection ended, once it has.
    pub fn ended(&self) -> Option<Ended> {
        self.shared.ended.lock_or_recover().clone()
    }

    /// Switches the outputs off and ends the connection, also while others
    /// still hold this controller; waits a moment until the pins are free
    /// for the next connection.
    pub fn close(&self) {
        self.shared.closing.store(true, Ordering::Relaxed);
        self.shared.outputs.lock_or_recover().release();
        let until = Instant::now() + CLOSE_WAIT;
        while self.ended().is_none() && Instant::now() < until {
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn switch(&self, change: impl FnOnce(&mut Outputs)) {
        let mut outputs = self.shared.outputs.lock_or_recover();
        change(&mut outputs);
        outputs.switch(&self.config);
    }
}

impl Controller for RpiGpioController {
    /// The clock of the edges, read now.
    fn now(&self) -> Timestamp {
        self.shared.now()
    }

    /// Switches the relays at once: setting a pin takes a few microseconds.
    fn set_power(&self, power: &[bool]) {
        self.switch(|outputs| {
            for (wanted, on) in outputs.power.iter_mut().zip(power) {
                *wanted = *on;
            }
        });
    }

    fn set_lights(&self, lights: Lights) {
        self.switch(|outputs| outputs.lights = lights);
    }

    fn io(&self) -> Option<Io> {
        let inputs = self.inputs();
        let outputs = self.shared.outputs.lock_or_recover();
        let pins = 1..=*PINS.end();
        Some(Io {
            inputs: pins.clone().map(|pin| is_high(inputs, pin)).collect(),
            outputs: pins
                .map(|pin| outputs.levels.get(&pin) == Some(&true))
                .collect(),
        })
    }

    fn info(&self) -> ControllerInfo {
        self.info.clone()
    }

    /// Read when asked: the clock is the machine's own, so that takes no
    /// time worth mentioning.
    fn clock_sample(&self) -> Option<ClockSample> {
        let sent = Instant::now();
        let device = self.now();
        Some(ClockSample {
            sent,
            device,
            received: Instant::now(),
        })
    }
}

#[cfg(test)]
mod tests;
