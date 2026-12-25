//! The connection to a box on a byte stream: a thread of its own runs the
//! [`Host`], and the service holds the controller.

use std::io::{self, ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serialport::SerialPort;
use slotpilot_cc::{Connection, Controller, ControllerInfo, Io, Lights, PinName, TrackEvent};
use slotpilot_cc_wiring::{ConfigError, Ended, InputEvent, WiringConfig, serial, track_event};
use slotpilot_core::{LockExt, Timestamp};

use crate::clock::BoxClock;
use crate::codec::MAX_PINS;
use crate::host::{self, BoxInfo, Host, Notice, Opening, Report, Timing, Unsupported};
use crate::outputs::{RelayVariant, StartLight, Wanted};

/// The box's name in the log.
pub(crate) const NAME: &str = "Bepfe-Impulselektronik";

const BAUD_RATE: u32 = 9_600;

/// How long a read waits for bytes at most: how late a relay or the start
/// light may be sent.
const READ_WAIT: Duration = Duration::from_millis(5);

/// How long a write may take: many times what the longest takes at this
/// speed.
const WRITE_LIMIT: Duration = Duration::from_secs(1);

/// How long an input shows as active after a pass, so that a page that
/// asks for the levels now and then sees it.
const PASS_SHOWN: Duration = Duration::from_millis(500);

/// How long closing waits for the thread to let go of the port.
const CLOSE_WAIT: Duration = Duration::from_secs(3);

/// How a connection is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    /// How the box's relays are switched, which it does not say.
    pub relays: RelayVariant,
    /// The start light at the box's own connectors for one.
    pub start_light: StartLight,
    pub timing: Timing,
}

/// Why the box could not be opened.
#[derive(Debug)]
pub enum OpenError {
    /// The serial port could not be opened.
    Port(serialport::Error),
    /// Reading or writing failed.
    Io(io::Error),
    /// Nothing answered as the box does in time.
    NoAnswer,
    /// The wiring uses inputs or relays the box does not have.
    Config(ConfigError),
    /// The wiring asks for what no such box can do.
    Unsupported(Unsupported),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Port(e) => write!(f, "cannot open the serial port: {e}"),
            OpenError::Io(e) => write!(f, "serial I/O failed: {e}"),
            OpenError::NoAnswer => write!(f, "the box does not answer"),
            OpenError::Config(e) => write!(f, "{e}"),
            OpenError::Unsupported(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for OpenError {}

impl From<io::Error> for OpenError {
    fn from(e: io::Error) -> OpenError {
        OpenError::Io(e)
    }
}

/// An open connection to a box.
pub struct Bepfe {
    /// What every connector hands the service.
    pub connection: Connection,
    /// The same controller as in `connection`, with its extra controls.
    pub controller: Arc<BepfeController>,
    /// The input changes and what else the tracker reports but passes, as
    /// the other wired connectors give them. Nobody has to read this; it
    /// may be dropped.
    pub inputs: Receiver<InputEvent>,
    /// What the box said besides: messages SlotPilot does not know,
    /// commands refused, changes of its chaos button and its bridge.
    /// Nobody has to read this; it may be dropped.
    pub notices: Receiver<Notice>,
}

/// How the service tells the box on the serial port `path` apart from
/// others: `bepfe:<path>`.
pub fn device_id(path: &str) -> String {
    format!("bepfe:{path}")
}

/// Opens the serial port `path` (e.g. `/dev/ttyUSB0` or `COM3`) with the
/// box's settings, e.g. to wrap it in a [`Tap`](slotpilot_cc_wiring::Tap)
/// before handing it to [`start_at`].
pub fn open_port(path: &str) -> Result<Box<dyn SerialPort>, OpenError> {
    let mut port = serial::open(path, BAUD_RATE, true).map_err(OpenError::Port)?;
    // Whether the box needs the line is not known; a port without it
    // keeps going.
    let _ = port.write_request_to_send(true);
    port.set_timeout(READ_WAIT).map_err(OpenError::Port)?;
    Ok(port)
}

/// Opens the box on the serial port `path`. Blocks until it answered, for
/// [`Timing::answer`] at most.
pub fn open(path: &str, config: WiringConfig, options: Options) -> Result<Bepfe, OpenError> {
    // A wiring that cannot work leaves the port alone.
    let config = host::wiring(config).map_err(OpenError::Unsupported)?;
    start_at(path, open_port(path)?, config, options)
}

/// Talks to the box over `port`, the byte stream of the serial port
/// `path`, so that it is told apart by its port ([`device_id`]).
pub fn start_at<P>(
    path: &str,
    port: P,
    config: WiringConfig,
    options: Options,
) -> Result<Bepfe, OpenError>
where
    P: Read + Write + Send + 'static,
{
    start_with_id(Some(device_id(path)), port, config, options)
}

/// Talks to the box over any byte stream: asks what it has, checks
/// `config` against it, switches every relay off and starts reading on a
/// thread of its own. Knowing no port, the controller has no device id;
/// see [`start_at`].
///
/// When the connection ends, nothing more is sent: the relays and the
/// start light stay as they are.
pub fn start<P>(port: P, config: WiringConfig, options: Options) -> Result<Bepfe, OpenError>
where
    P: Read + Write + Send + 'static,
{
    start_with_id(None, port, config, options)
}

fn start_with_id<P>(
    device_id: Option<String>,
    mut port: P,
    config: WiringConfig,
    options: Options,
) -> Result<Bepfe, OpenError>
where
    P: Read + Write + Send + 'static,
{
    let config = host::wiring(config).map_err(OpenError::Unsupported)?;
    let mut host = Host::new(&config, options.timing, Instant::now());
    let mut early = Vec::new();
    let info = loop {
        let request = host.to_send(Wanted::default(), Instant::now());
        send(&mut port, &request)?;
        early.extend(receive(&mut port, &mut host)?);
        match host.opening(Instant::now()) {
            Opening::Waiting => {}
            Opening::Answered(info) => break info,
            Opening::NoAnswer => return Err(OpenError::NoAnswer),
        }
    };
    host::check(&config, &info).map_err(OpenError::Config)?;
    let count = |count: Option<u8>| count.map_or("unknown".to_owned(), |n| n.to_string());
    tracing::info!(
        "{NAME}: inputs {}, relays {}, chaos {}",
        count(info.inputs),
        count(info.relays),
        info.chaos
    );
    host.opened(options.relays, options.start_light);

    let shared = Arc::new(Shared {
        clock: host.clock(),
        power: Mutex::new(vec![false; config.lanes.len()]),
        direct: Mutex::new(None),
        lights: Mutex::new(None),
        relays_on: AtomicU16::new(0),
        bridged: AtomicBool::new(info.bridged),
        passed: Mutex::new([None; MAX_PINS as usize]),
        closing: AtomicBool::new(false),
        ended: Mutex::new(None),
    });
    let controller = Arc::new(BepfeController {
        shared: shared.clone(),
        info: controller_info(&config, &info, options.start_light, device_id),
        pins: info,
    });
    let (events, events_rx) = mpsc::channel();
    let (inputs, inputs_rx) = mpsc::channel();
    let (notices, notices_rx) = mpsc::channel();
    let mut worker = Worker {
        port,
        host,
        config,
        shared,
        events,
        inputs,
        notices,
    };
    // The relays are off before the service asks for anything, and a port
    // that fails now fails the opening.
    worker.send()?;
    thread::Builder::new()
        .name("bepfe".into())
        .spawn(move || worker.run(early))?;
    Ok(Bepfe {
        connection: Connection {
            controller: controller.clone(),
            events: events_rx,
        },
        controller,
        inputs: inputs_rx,
        notices: notices_rx,
    })
}

/// What the service is told of a box that said `info`.
fn controller_info(
    config: &WiringConfig,
    info: &BoxInfo,
    start_light: StartLight,
    device_id: Option<String>,
) -> ControllerInfo {
    let (inputs, relays) = (
        info.inputs.unwrap_or(MAX_PINS),
        info.relays.unwrap_or(MAX_PINS),
    );
    let mut features = config.features();
    features.start_lights = start_light != StartLight::None;
    ControllerInfo {
        firmware: None,
        inputs: info.inputs.map(usize::from),
        outputs: info.relays.map(usize::from),
        features,
        device_id,
        // Input `n` and relay `n` are different connectors of the box, but
        // a track profile names them by the same number.
        pins: (1..=inputs.max(relays))
            .map(|number| PinName {
                number,
                label: String::new(),
                input: number <= inputs,
                output: number <= relays,
                pull_up: false,
                pull_down: false,
            })
            .collect(),
    }
}

/// Whether an error only says that nothing could be read or written yet.
fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
    )
}

/// Writes all of `bytes`. The port gives up after the short time a read
/// may wait, which on some systems is less than a write takes, having
/// written a part or nothing; so it goes on until [`WRITE_LIMIT`].
fn send(port: &mut impl Write, mut bytes: &[u8]) -> io::Result<()> {
    let until = Instant::now() + WRITE_LIMIT;
    while !bytes.is_empty() {
        match port.write(bytes) {
            Ok(0) => thread::sleep(Duration::from_millis(1)),
            Ok(n) => bytes = &bytes[n..],
            Err(e) if is_timeout(&e) => {}
            Err(e) => return Err(e),
        }
        if !bytes.is_empty() && Instant::now() >= until {
            return Err(io::Error::new(
                ErrorKind::TimedOut,
                "the serial port takes no more bytes",
            ));
        }
    }
    Ok(())
}

/// Reads once, for as long as the port waits, and hands it to `host`.
fn receive(port: &mut impl Read, host: &mut Host) -> io::Result<Vec<Report>> {
    let mut chunk = [0u8; 256];
    match port.read(&mut chunk) {
        Ok(0) => thread::sleep(Duration::from_millis(1)),
        Ok(n) => return Ok(host.receive(&chunk[..n], Instant::now())),
        Err(e) if is_timeout(&e) => {}
        Err(e) => return Err(e),
    }
    Ok(Vec::new())
}

/// State shared by the controller handles and the thread.
struct Shared {
    clock: Arc<Mutex<BoxClock>>,
    /// The power wanted per lane: none until the service asks for it.
    power: Mutex<Vec<bool>>,
    /// Relays set directly, which win over the lanes' power.
    direct: Mutex<Option<u16>>,
    /// The start lights to show, once the service said so.
    lights: Mutex<Option<Lights>>,
    /// The relays on as the box was told.
    relays_on: AtomicU16,
    bridged: AtomicBool,
    /// By input: when a car last passed it.
    passed: Mutex<[Option<Instant>; MAX_PINS as usize]>,
    closing: AtomicBool,
    ended: Mutex<Option<Ended>>,
}

impl Shared {
    /// Whether the thread, which holds one reference itself, is to go on:
    /// until it is told to stop or no controller handle is left.
    fn in_use(self: &Arc<Shared>) -> bool {
        Arc::strong_count(self) > 1 && !self.closing.load(Ordering::Relaxed)
    }

    fn wanted(&self, config: &WiringConfig) -> Wanted {
        let direct = *self.direct.lock_or_recover();
        Wanted {
            relays: direct.unwrap_or_else(|| {
                config.output_mask(&self.power.lock_or_recover(), Lights::default())
            }),
            lights: *self.lights.lock_or_recover(),
        }
    }
}

/// The controller of a box: its clock, its relays and its start light.
pub struct BepfeController {
    shared: Arc<Shared>,
    info: ControllerInfo,
    /// What the box said it has when it was opened.
    pins: BoxInfo,
}

impl BepfeController {
    /// The relays on as the box was told: relay `n` is bit `n - 1`.
    pub fn outputs(&self) -> u16 {
        self.shared.relays_on.load(Ordering::Relaxed)
    }

    /// Switches the relays directly (relay `n` is bit `n - 1`, set for
    /// on), e.g. to hear which one clicks, until `None` hands them back to
    /// the lanes' power.
    pub fn set_outputs(&self, mask: Option<u16>) {
        *self.shared.direct.lock_or_recover() = mask;
    }

    /// Why the connection ended, once it has.
    pub fn ended(&self) -> Option<Ended> {
        self.shared.ended.lock_or_recover().clone()
    }

    /// Ends the connection, also while others still hold this controller;
    /// waits a moment for it, so that the port is free for the next one.
    /// The relays stay as they are.
    pub fn close(&self) {
        self.shared.closing.store(true, Ordering::Relaxed);
        let until = Instant::now() + CLOSE_WAIT;
        while self.ended().is_none() && Instant::now() < until {
            thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Controller for BepfeController {
    /// The box's latest stamp plus the time since it arrived.
    fn now(&self) -> Timestamp {
        self.shared.clock.lock_or_recover().now(Instant::now())
    }

    fn set_power(&self, power: &[bool]) {
        let mut wanted = self.shared.power.lock_or_recover();
        for (wanted, on) in wanted.iter_mut().zip(power) {
            *wanted = *on;
        }
    }

    fn set_lights(&self, lights: Lights) {
        *self.shared.lights.lock_or_recover() = Some(lights);
    }

    /// An input is high for a moment after each pass, since the box
    /// reports no levels; a relay is high while it is on.
    fn io(&self) -> Option<Io> {
        let passed = self.shared.passed.lock_or_recover();
        let inputs = self.pins.inputs.unwrap_or(MAX_PINS);
        let relays = self.pins.relays.unwrap_or(MAX_PINS);
        Some(Io {
            inputs: passed
                .iter()
                .take(usize::from(inputs))
                .map(|passed| passed.is_some_and(|at| at.elapsed() < PASS_SHOWN))
                .collect(),
            outputs: (0..relays)
                .map(|bit| self.outputs() >> bit & 1 == 1)
                .collect(),
        })
    }

    fn info(&self) -> ControllerInfo {
        self.info.clone()
    }

    fn power_bypassed(&self) -> bool {
        self.shared.bridged.load(Ordering::Relaxed)
    }
}

/// The thread's state.
struct Worker<P> {
    port: P,
    host: Host,
    config: WiringConfig,
    shared: Arc<Shared>,
    events: Sender<TrackEvent>,
    inputs: Sender<InputEvent>,
    notices: Sender<Notice>,
}

impl<P: Read + Write> Worker<P> {
    /// Talks to the box until the end and notes why it ended. It lets go
    /// of the port first, so that the box can be opened again, and ends
    /// the event stream last, so that whoever stops at its end finds why.
    fn run(mut self, early: Vec<Report>) {
        let ended = self.talk(early);
        let Worker {
            port,
            shared,
            events,
            ..
        } = self;
        drop(port);
        ended.log(NAME);
        *shared.ended.lock_or_recover() = Some(ended);
        drop(events);
    }

    fn talk(&mut self, early: Vec<Report>) -> Ended {
        if !self.hand_on(early) {
            return Ended::Closed;
        }
        while self.shared.in_use() {
            let reports = match self.exchange() {
                Ok(reports) => reports,
                Err(e) => return e.into(),
            };
            if !self.hand_on(reports) {
                return Ended::Closed;
            }
            if let Some(missed) = self.host.lost(Instant::now()) {
                return Ended::NoAnswer { missed };
            }
        }
        Ended::Closed
    }

    fn exchange(&mut self) -> io::Result<Vec<Report>> {
        self.send()?;
        receive(&mut self.port, &mut self.host)
    }

    /// Sends what is due.
    fn send(&mut self) -> io::Result<()> {
        let wanted = self.shared.wanted(&self.config);
        let bytes = self.host.to_send(wanted, Instant::now());
        send(&mut self.port, &bytes)?;
        self.shared
            .relays_on
            .store(self.host.relays_on(), Ordering::Relaxed);
        Ok(())
    }

    /// Hands on what the box reported; `false` once nobody listens to the
    /// track events any more.
    fn hand_on(&self, reports: Vec<Report>) -> bool {
        for report in reports {
            match report {
                Report::Input(event) => {
                    if let InputEvent::InputsChanged { inputs, at } = event {
                        tracing::trace!("inputs {inputs:#x} at {at:?}");
                        let mut passed = self.shared.passed.lock_or_recover();
                        for (bit, passed) in passed.iter_mut().enumerate() {
                            if inputs >> bit & 1 == 1 {
                                *passed = Some(Instant::now());
                            }
                        }
                    }
                    if let Some(event) = track_event(event, &self.config)
                        && self.events.send(event).is_err()
                    {
                        return false;
                    }
                    if !matches!(event, InputEvent::Pass { .. }) {
                        // Nobody may be listening.
                        let _ = self.inputs.send(event);
                    }
                }
                Report::Notice(notice) => {
                    if let Notice::Bridged(bridged) = notice {
                        self.shared.bridged.store(bridged, Ordering::Relaxed);
                    }
                    let _ = self.notices.send(notice);
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
