//! A connection to an OSRP device: setting it up, then reading it on a
//! thread of its own.
//!
//! [`start`] asks the device what it is (`INFO`), greets it unless
//! another host holds it, checks its capabilities and pins against the
//! wiring, configures it if its configuration differs, and starts its
//! events. The thread then turns input changes into passes and button
//! presses with the tracker of `slotpilot-cc-wiring`, acknowledges
//! events and asks for missing ones again, switches the outputs and keeps
//! the connection alive.
//!
//! Started with a way to open the byte stream again ([`start_resuming`]),
//! the thread goes on after a short break: it resumes its session
//! (`HELLO 1 resume=`) and, if the device did not restart meanwhile and
//! nobody else greeted it, takes in every event up to the device's last
//! one before it sets the outputs again, so no pass is lost and the break
//! is not seen outside. Only when that is not possible in time does the
//! connection end.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, ErrorKind, Read, Write};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{
    BestSample, ClockSample, Connection, Controller, ControllerInfo, Io, Lights, PinName,
    TrackEvent,
};
use slotpilot_cc_wiring::clock::ControllerClock;
use slotpilot_cc_wiring::serial;
use slotpilot_cc_wiring::tracker::{Sample, Tracker};
use slotpilot_cc_wiring::{
    Ended, Input, InputEvent, Inputs, Level, PinMode, PinSetup, WiringConfig, track_event,
};
use slotpilot_core::{LockExt, Timestamp};

use crate::auth::{self, Action, Key};
use crate::cfg::{DEFAULT_WATCHDOG_MS, MAX_WATCHDOG_MS, MIN_WATCHDOG_MS, cfg_id};
use crate::line::{Kind, Line, LineError, MAX_LINE};
use crate::message::{
    Command, Event, FromDevice, Hello, Info, MAJOR, MAX_PIN, Pin, Pull, Reply, field, level_line,
};
use crate::settings::{Setting, ValueError};

/// The connector's name in the log.
const NAME: &str = "OSRP";
/// UART speed; USB serial ignores it.
pub const BAUD_RATE: u32 = 115_200;
/// Debounce of sensors, in µs.
pub const SENSOR_DEBOUNCE_US: u32 = 500;
/// Debounce of chaos buttons and switches, in µs.
pub const BUTTON_DEBOUNCE_US: u32 = 20_000;
/// How long the host waits after the device entered the safe state before
/// it sets the outputs again, so the race can stop first.
const SAFE_SETTLE: Duration = Duration::from_millis(500);
/// How long a sign asking for an event again counts before the host asks
/// once more (section 4.4).
const NACK_AGAIN: Duration = Duration::from_secs(1);

/// Timeouts and intervals of the connection. The host clock is used only
/// for these, never for race timing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// How long to wait for a response before sending the command again.
    pub response_timeout: Duration,
    /// How often a command is sent before the device counts as gone.
    pub tries: u32,
    /// How long to keep greeting a device that does not answer yet, e.g.
    /// while it starts.
    pub startup_timeout: Duration,
    /// How long without any line before the connection counts as broken.
    pub silence: Duration,
    /// How long without sending before a `PING`.
    pub keepalive: Duration,
    /// How long after a `PING` another goes out, also while other lines
    /// keep the session, so its answer gives a clock sample.
    pub clock_sample: Duration,
    /// How long an output held by a link stays held while the race still
    /// wants it on, e.g. after chaos in setup, which pauses nothing.
    pub release_after: Duration,
    /// How long to try to go on after a break before the connection ends.
    pub resume_within: Duration,
    /// How long the device waits without a line from the host before it
    /// switches its outputs to the safe state (whole milliseconds, part of
    /// its configuration).
    pub watchdog: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            response_timeout: Duration::from_secs(1),
            tries: 3,
            startup_timeout: Duration::from_secs(5),
            silence: Duration::from_millis(1_500),
            keepalive: Duration::from_millis(500),
            clock_sample: Duration::from_secs(1),
            release_after: Duration::from_secs(1),
            resume_within: Duration::from_secs(5),
            watchdog: Duration::from_millis(u64::from(DEFAULT_WATCHDOG_MS)),
        }
    }
}

/// Why a pin of the wiring does not fit the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinProblem {
    /// The device has no such pin.
    NoSuchPin,
    /// The pin cannot be an input.
    NotInput,
    /// The pin cannot be an output.
    NotOutput,
    /// The wiring uses the pin as an input and an output.
    Twice,
    /// The pin cannot be pulled as asked.
    NoPull,
}

/// A session this host had with a device and may go on with, e.g. after
/// it restarted: used only with the device of that uid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorSession {
    /// The device's uid, as it gave it.
    pub uid: String,
    /// The session's id.
    pub session: String,
}

/// How a firmware update goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateProgress {
    /// Bytes of the image sent so far, and in all.
    Sent { sent: usize, total: usize },
    /// `END` was answered: `APPLY` is about to go out, after which the
    /// device may restart with the image at any moment.
    Applying,
}

/// Why the device could not be set up.
#[derive(Debug)]
pub enum OpenError {
    /// The serial port could not be opened.
    Port(serialport::Error),
    /// No TCP connection to the device could be made.
    Connect(io::Error),
    /// No device with this uid was found on the network.
    NotFound(String),
    /// The device could not be reached over Bluetooth LE.
    Ble(crate::ble::BleError),
    /// Another device answered than the one asked for.
    WrongDevice { expected: String, found: String },
    /// Reading or writing failed.
    Io(io::Error),
    /// The device did not answer in time.
    NoAnswer,
    /// The device speaks another major version of the protocol.
    Incompatible(String),
    /// The device lacks a capability the wiring needs.
    Missing(&'static str),
    /// A pin of the wiring does not fit the device.
    Pin(u8, PinProblem),
    /// The device has a session of another host (`ERR held` to `HELLO`,
    /// or `INFO` says `held=1`): another computer, or a session this
    /// host lost, which the device ends 60 s after its last line that
    /// counts. Never forced; tried again later.
    Held,
    /// The device refused a command: its error code and text.
    Refused(String, Option<String>),
    /// Setting up broke off for a reason that may pass (no answer, the
    /// connection broke) after a resume the device accepted: the session
    /// goes on under `session`, which the host keeps to resume next time
    /// rather than being refused as held.
    Unfinished {
        session: PriorSession,
        error: Box<OpenError>,
    },
    /// An answer made no sense.
    Malformed(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Port(e) => write!(f, "cannot open the serial port: {e}"),
            OpenError::Connect(e) => write!(f, "cannot connect: {e}"),
            OpenError::NotFound(uid) => write!(f, "no device with uid {uid} found on the network"),
            OpenError::Ble(e) => e.fmt(f),
            OpenError::WrongDevice { expected, found } => {
                write!(f, "device {found} answered instead of {expected}")
            }
            OpenError::Io(e) => write!(f, "I/O failed: {e}"),
            OpenError::NoAnswer => write!(f, "the device does not answer"),
            OpenError::Incompatible(proto) => {
                write!(f, "the device speaks OSRP {proto}, not {MAJOR}.x")
            }
            OpenError::Missing(cap) => write!(f, "the device lacks the capability {cap}"),
            OpenError::Pin(pin, problem) => {
                let why = match problem {
                    PinProblem::NoSuchPin => "does not exist",
                    PinProblem::NotInput => "cannot be an input",
                    PinProblem::NotOutput => "cannot be an output",
                    PinProblem::Twice => "is wired as an input and an output",
                    PinProblem::NoPull => "cannot be pulled so",
                };
                write!(f, "pin {pin} {why}")
            }
            OpenError::Held => write!(f, "another host holds the device"),
            OpenError::Unfinished { error, .. } => error.fmt(f),
            OpenError::Refused(code, text) => match text {
                Some(text) => write!(f, "the device refused: {code} ({text})"),
                None => write!(f, "the device refused: {code}"),
            },
            OpenError::Malformed(what) => write!(f, "the device answered nonsense: {what}"),
        }
    }
}

impl std::error::Error for OpenError {}

impl From<io::Error> for OpenError {
    fn from(e: io::Error) -> OpenError {
        OpenError::Io(e)
    }
}

/// An open connection to an OSRP device.
pub struct Osrp {
    /// Passes and other track events on the device clock, as every
    /// connector delivers them.
    pub connection: Connection,
    /// The same controller as in `connection`, with its extra controls.
    pub controller: Arc<OsrpController>,
    /// Everything else the device reports (input changes, chaos buttons,
    /// lost events), as the legacy connectors do. May be dropped.
    pub inputs: Receiver<InputEvent>,
}

/// Opens the byte stream to the device again, to go on after a break.
pub type Reopen<P> = Box<dyn FnMut() -> Result<P, OpenError> + Send>;

/// Opens the device on the serial port `path` (e.g. `/dev/ttyACM0` or
/// `COM3`) and sets it up for `config`. After a break it opens the port
/// again and goes on.
pub fn open(path: &str, config: WiringConfig) -> Result<Osrp, OpenError> {
    let again = path.to_owned();
    let osrp = start_resuming(
        open_port(path)?,
        Box::new(move || open_port(&again)),
        config,
        Timing::default(),
        None,
    )?;
    osrp.controller.set_transport(Transport::Serial);
    Ok(osrp)
}

/// An open serial port.
pub type SerialPort = Box<dyn serialport::SerialPort>;

/// Opens the serial port `path`, e.g. to wrap it in a
/// [`Tap`](slotpilot_cc_wiring::Tap) before handing it to [`start`]. DTR
/// and RTS stay low, since many boards restart when they change.
pub fn open_port(path: &str) -> Result<SerialPort, OpenError> {
    serial::open(path, BAUD_RATE, false).map_err(OpenError::Port)
}

/// Sets up the device on an already open byte stream and starts reading
/// it on a thread of its own. A break ends the connection.
pub fn start<P>(port: P, config: WiringConfig, timing: Timing) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    start_expecting(port, config, timing, None)
}

/// As [`start`], but only with the device whose uid is `uid` (any case):
/// another one that answers is left alone.
pub fn start_expecting<P>(
    port: P,
    config: WiringConfig,
    timing: Timing,
    uid: Option<&str>,
) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    begin(port, None, config, timing, uid, None)
}

/// As [`start_expecting`], but after a break the stream is opened again
/// with `reopen` and the session goes on, for up to
/// [`Timing::resume_within`]; the connection ends only if the device
/// restarted, lost events meanwhile or cannot be reached in time.
pub fn start_resuming<P>(
    port: P,
    reopen: Reopen<P>,
    config: WiringConfig,
    timing: Timing,
    uid: Option<&str>,
) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    begin(port, Some(reopen), config, timing, uid, None)
}

/// As [`start_resuming`], but first tries to go on with the session
/// `prior` this host had with the device before (e.g. before the
/// service restarted, its id kept with [`OsrpController::session`]):
/// `HELLO 1 resume=<session>`, so a session lost without `BYE` does not
/// lock this host out until it expires. If the device no longer has it
/// (`no_session`), the session begins anew.
pub fn start_resuming_session<P>(
    port: P,
    reopen: Reopen<P>,
    config: WiringConfig,
    timing: Timing,
    uid: Option<&str>,
    prior: Option<&PriorSession>,
) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    let mode = Mode {
        manage: false,
        prior: prior.cloned(),
    };
    begin_in(port, Some(reopen), config, timing, uid, None, mode)
}

/// As [`start_expecting`], going on with the session `prior` first, as
/// [`start_resuming_session`] does; a break ends the connection.
pub fn start_session<P>(
    port: P,
    config: WiringConfig,
    timing: Timing,
    uid: Option<&str>,
    prior: Option<&PriorSession>,
) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    let mode = Mode {
        manage: false,
        prior: prior.cloned(),
    };
    begin_in(port, None, config, timing, uid, None, mode)
}

/// Opens a session with the device on `port` only to manage it: its
/// settings, key, firmware and restarts through the controller, nothing
/// of a race. The device is not configured (its configuration stays as
/// it is), no events are started and no output is set, so a spare device
/// set up this way keeps what its own track needs; it stays in the safe
/// state it is in without a session. A break ends the connection; with
/// `session`, the id of such a session lost without `BYE`, it goes on with
/// that one first, so the device does not refuse it as held.
pub fn manage<P>(
    port: P,
    timing: Timing,
    uid: Option<&str>,
    prior: Option<&PriorSession>,
) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    let mode = Mode {
        manage: true,
        prior: prior.cloned(),
    };
    begin_in(
        port,
        None,
        WiringConfig::new(Vec::new()),
        timing,
        uid,
        None,
        mode,
    )
}

/// How a session begins.
#[derive(Debug, Clone, Default)]
struct Mode {
    /// A session this host had, to go on with first.
    prior: Option<PriorSession>,
    /// Only to manage the device: no configuration, no events, no
    /// outputs.
    manage: bool,
}

/// Asks the device on `port` what it is (`INFO`, which disturbs no race)
/// and hands the stream back with its answer, e.g. to learn which device a
/// Bluetooth LE link reached before setting it up. Waits up to `wait`.
pub fn identify<P: Read + Write>(port: P, wait: Duration) -> Result<(Info, P), OpenError> {
    let mut wire = Wire::new(port, Timing::default());
    let info = wire.info_until(Instant::now() + wait)?;
    let port = wire
        .port
        .take()
        .ok_or_else(|| OpenError::Io(io::Error::new(ErrorKind::NotConnected, "closed")))?;
    Ok((info, port))
}

/// Sets up the device and starts the reader; `taken` (for tests) hears the
/// number of every event taken in.
pub(crate) fn begin<P>(
    port: P,
    reopen: Option<Reopen<P>>,
    config: WiringConfig,
    timing: Timing,
    uid: Option<&str>,
    taken: Option<Sender<u32>>,
) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    begin_in(port, reopen, config, timing, uid, taken, Mode::default())
}

/// As [`begin`], in `mode`.
fn begin_in<P>(
    port: P,
    reopen: Option<Reopen<P>>,
    config: WiringConfig,
    timing: Timing,
    uid: Option<&str>,
    taken: Option<Sender<u32>>,
    mode: Mode,
) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    let mut wire = Wire::new(port, timing);
    // INFO first, to know the device and whether it has a session; the
    // device's answer to HELLO decides (`ERR held`, section 4.1).
    let info = wire.info_until(Instant::now() + timing.startup_timeout)?;
    let wrong = |found: &str| match uid {
        Some(expected) if !found.eq_ignore_ascii_case(expected) => Some(OpenError::WrongDevice {
            expected: expected.to_owned(),
            found: found.to_owned(),
        }),
        _ => None,
    };
    if let Some(wrong) = wrong(&info.uid) {
        return Err(wrong);
    }
    let prior = mode.prior.as_ref().filter(|prior| {
        let same = prior.uid.eq_ignore_ascii_case(&info.uid);
        if !same {
            tracing::info!(
                "{NAME}: the session kept was with {}, not {}: not used",
                prior.uid,
                info.uid
            );
        }
        same
    });
    let resumed = match prior {
        Some(prior) => match wire.hello(Some(&prior.session)) {
            Ok(hello) => {
                tracing::info!("{NAME}: went on with the session it had before");
                Some(hello)
            }
            Err(OpenError::Refused(code, _)) if code == "no_session" => {
                tracing::info!("{NAME}: the session it had before is over");
                None
            }
            Err(e) => return Err(e),
        },
        None => None,
    };
    let resumed_session = resumed.is_some();
    let hello = match resumed {
        Some(hello) => hello,
        // Another session exists: the device would answer `ERR held`.
        None if info.held => return Err(OpenError::Held),
        None => wire.hello(None)?,
    };
    // Set up within the session: anything refused now leaves the session
    // with BYE, so the device is free at once rather than held for 60 s.
    let set_up = |wire: &mut Wire<P>| -> Result<_, OpenError> {
        if let Some(wrong) = wrong(&hello.uid) {
            return Err(wrong);
        }
        let caps = wire.request(&Command::Caps)?.data;
        let has = |cap: &str| {
            caps.iter().any(|words| {
                words.first().is_some_and(|w| w == "CAP") && words.get(1).is_some_and(|c| c == cap)
            })
        };
        if !has("io") && !mode.manage {
            return Err(OpenError::Missing("io"));
        }
        let persist = has("persist");
        let mut pins: Vec<Pin> = if has("io") {
            wire.request(&Command::Pins)?
                .data
                .iter()
                .filter_map(|words| Pin::from_words(words))
                .collect()
        } else {
            Vec::new()
        };
        pins.sort_by_key(|pin| pin.id);
        let watchdog_ms = u32::try_from(timing.watchdog.as_millis())
            .unwrap_or(u32::MAX)
            .clamp(MIN_WATCHDOG_MS, MAX_WATCHDOG_MS);
        let mut plan = Plan::new(&config, &pins, watchdog_ms)?;
        let mut cfg = hello.cfg.clone();
        if mode.manage {
            tracing::debug!("{NAME}: a session to manage the device; its configuration stays");
        } else if cfg.as_deref() != Some(plan.id().as_str()) {
            cfg = match configure(wire, &plan, persist) {
                // More links than the device takes (section 4.3): set up
                // without them, from CFG BEGIN, as the refused line
                // spoiled the collection. Chaos then cuts the power only
                // through the host.
                Err(OpenError::Refused(code, _))
                    if code == "too_long" && !plan.links.is_empty() =>
                {
                    tracing::warn!(
                        "{NAME}: the device does not take the {} links from chaos inputs to \
                         relays; set up without them, so chaos cuts the power only through \
                         the race",
                        plan.links.len()
                    );
                    plan.links.clear();
                    configure(wire, &plan, persist)?
                }
                other => other?,
            };
        } else {
            tracing::debug!("{NAME}: the device keeps its configuration");
        }
        let link_levels: BTreeMap<u8, Level> = plan
            .links
            .iter()
            .filter_map(|link| match link {
                Command::CfgLink { output, set, .. } => Some((*output, *set)),
                _ => None,
            })
            .collect();
        let now = wire.time()?;
        let mut mask: Inputs = 0;
        if !mode.manage {
            let started = wire.request(&Command::Start {
                from: hello.last.wrapping_add(1).max(1),
            })?;
            for (pin, level) in started.data.iter().filter_map(|words| level_line(words)) {
                set_bit(&mut mask, pin, level);
            }
        }
        Ok((caps, pins, link_levels, cfg, now, mask, plan.setup()))
    };
    let (caps, pins, link_levels, cfg, now, mask, setup) = match set_up(&mut wire) {
        Ok(done) => done,
        // After a resume, a break or silence may pass: the session goes on
        // under its new id, kept for the next try.
        Err(e @ (OpenError::NoAnswer | OpenError::Io(_))) if resumed_session => {
            return Err(OpenError::Unfinished {
                session: PriorSession {
                    uid: hello.uid.clone(),
                    session: hello.session.clone(),
                },
                error: Box::new(e),
            });
        }
        Err(e) => {
            bye(&mut wire);
            return Err(e);
        }
    };
    tracing::info!(
        "{NAME}: {} {:?} (uid {}), firmware {}, protocol {}.{}",
        hello.board,
        hello.name,
        hello.uid,
        hello.firmware,
        hello.proto.0,
        hello.proto.1
    );

    let mut tracker = Tracker::new(&config, ControllerClock::new(Duration::from_micros(1)));
    let first = tracker.sample(&Sample {
        polled_at: now as u32,
        happened_at: now as u32,
        inputs: mask,
        event: false,
        lost: 0,
    });
    let set_outputs: Vec<u8> = setup
        .iter()
        .filter(|(_, mode)| **mode == PinMode::Output)
        .map(|(&pin, _)| pin)
        .collect();
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            power: vec![true; config.lanes.len()],
            lights: Lights::default(),
            direct: None,
            outputs: BTreeMap::new(),
            inputs: mask,
            now: tracker.now().unwrap_or(Timestamp::from_millis(0)),
            ended: None,
            // With the configuration as it is now in force.
            hello: Hello {
                cfg: cfg.clone(),
                ..hello.clone()
            },
            safe: hello.safe,
            jobs: VecDeque::new(),
            settings_changed: 0,
            resumes: 0,
            left: false,
            closing: false,
            next_job: 0,
            settings: None,
            transport: None,
        }),
        samples: BestSample::new(),
    });
    let max_pin = |pick: fn(&Pin) -> bool| {
        pins.iter()
            .filter(|pin| pick(pin))
            .map(|pin| pin.id)
            .max()
            .unwrap_or(0)
    };
    let controller = Arc::new(OsrpController {
        shared: shared.clone(),
        info: ControllerInfo {
            firmware: Some(format!("{} ({})", hello.firmware, hello.board)),
            inputs: Some(usize::from(max_pin(|pin| pin.input))),
            outputs: Some(usize::from(max_pin(|pin| pin.output))),
            features: config.features(),
            device_id: Some(hello.uid.clone()),
            pins: pins
                .iter()
                .map(|pin| PinName {
                    number: pin.id,
                    label: pin.label.clone(),
                    input: pin.input,
                    output: pin.output,
                    pull_up: pin.pull_up,
                    pull_down: pin.pull_down,
                })
                .collect(),
        },
        input_pins: max_pin(|pin| pin.input),
        output_pins: max_pin(|pin| pin.output),
        caps,
        proving: Mutex::new(()),
        pins,
        config: config.clone(),
        setup,
    });
    let (passes, passes_rx) = mpsc::channel();
    let (inputs, inputs_rx) = mpsc::channel();
    let worker = Worker {
        expected: started_from(&hello),
        acked: started_from(&hello) - 1,
        wire,
        reopen,
        uid: hello.uid.clone(),
        boot: hello.boot.clone(),
        session: hello.session.clone(),
        cfg,
        catch_up_to: None,
        safe_at: None,
        tracker,
        set_outputs,
        config,
        shared,
        latest: now,
        mask,
        pending: None,
        in_flight: Vec::new(),
        sent: None,
        nacked: None,
        want_nack: false,
        gap: false,
        link_levels,
        held: BTreeMap::new(),
        taken,
        last_ping: None,
        read_at: Instant::now(),
    };
    forward(first, &worker.config, &passes, &inputs);
    thread::Builder::new()
        .name("osrp-device".into())
        .spawn(move || worker.run(&passes, &inputs))
        .map_err(OpenError::Io)?;
    Ok(Osrp {
        connection: Connection {
            controller: controller.clone(),
            events: passes_rx,
        },
        controller,
        inputs: inputs_rx,
    })
}

fn started_from(hello: &Hello) -> u32 {
    hello.last.wrapping_add(1).max(1)
}

fn set_bit(mask: &mut Inputs, pin: u8, level: Level) {
    if !(1..=MAX_PIN).contains(&pin) {
        return;
    }
    let bit: Inputs = 1 << (pin - 1);
    match level {
        Level::High => *mask |= bit,
        Level::Low => *mask &= !bit,
    }
}

/// The pins set up beside the wiring, as it asks (`WiringConfig::pin_setup`),
/// leaving out those the wiring uses itself.
fn extra_pins(
    config: &WiringConfig,
    pins: &[Pin],
    used: &BTreeMap<u8, PinMode>,
) -> Result<BTreeMap<u8, PinMode>, OpenError> {
    let free = |pin: &u8| !used.contains_key(pin);
    match &config.pin_setup {
        PinSetup::Wiring => Ok(BTreeMap::new()),
        PinSetup::Every => Ok(pins
            .iter()
            .filter(|pin| free(&pin.id))
            .filter_map(|pin| {
                let mode = if pin.input {
                    PinMode::Input(if pin.pull_up { Pull::Up } else { Pull::None })
                } else if pin.output {
                    PinMode::Output
                } else {
                    return None;
                };
                Some((pin.id, mode))
            })
            .collect()),
        PinSetup::Chosen(chosen) => {
            let mut extra = BTreeMap::new();
            for (&number, &mode) in chosen.iter().filter(|(number, _)| free(number)) {
                let problem = |problem| Err(OpenError::Pin(number, problem));
                let Some(pin) = pins.iter().find(|pin| pin.id == number) else {
                    return problem(PinProblem::NoSuchPin);
                };
                match mode {
                    PinMode::Off => continue,
                    PinMode::Input(_) if !pin.input => return problem(PinProblem::NotInput),
                    PinMode::Input(Pull::Up) if !pin.pull_up => return problem(PinProblem::NoPull),
                    PinMode::Input(Pull::Down) if !pin.pull_down => {
                        return problem(PinProblem::NoPull);
                    }
                    PinMode::Output if !pin.output => return problem(PinProblem::NotOutput),
                    PinMode::Input(_) | PinMode::Output => {}
                }
                extra.insert(number, mode);
            }
            Ok(extra)
        }
    }
}

/// Whether a device takes `name` (section 4.1): at most 32 bytes of UTF-8,
/// without `"`, `\` and control characters.
pub fn valid_name(name: &str) -> bool {
    name.len() <= 32
        && !name
            .chars()
            .any(|c| c == '"' || c == '\\' || c.is_control())
}

/// The configuration the wiring asks of the device.
struct Plan {
    /// Inputs by pin, with pull and debounce.
    inputs: BTreeMap<u8, (Pull, u32)>,
    /// Outputs by pin, with the level after configuring and the safe one.
    outputs: BTreeMap<u8, (Level, Level)>,
    /// Links that cut the track power right in the device: each chaos
    /// input to each lane's relay.
    links: Vec<Command>,
    watchdog_ms: u32,
}

impl Plan {
    fn new(config: &WiringConfig, pins: &[Pin], watchdog_ms: u32) -> Result<Plan, OpenError> {
        let pin = |id: u8| {
            pins.iter()
                .find(|pin| pin.id == id)
                .ok_or(OpenError::Pin(id, PinProblem::NoSuchPin))
        };
        let mut inputs = BTreeMap::new();
        let sensors = config.lanes.iter().flat_map(|lane| lane.inputs());
        let buttons = config.chaos_buttons.iter().map(|button| button.input);
        let debounced = sensors
            .map(|input| (input, SENSOR_DEBOUNCE_US))
            .chain(buttons.map(|input| (input, BUTTON_DEBOUNCE_US)));
        for (Input { number, active }, debounce) in debounced {
            let found = pin(number)?;
            if !found.input {
                return Err(OpenError::Pin(number, PinProblem::NotInput));
            }
            // An open input then reads as inactive.
            let pull = match active {
                Level::Low if found.pull_up => Pull::Up,
                Level::High if found.pull_down => Pull::Down,
                _ => Pull::None,
            };
            inputs.insert(number, (pull, debounce));
        }
        let levels = |power: &[bool]| {
            config
                .switched_outputs(power, Lights::default())
                .into_iter()
                .map(|(output, on)| (output.number, output_level(output.on, on)))
                .collect::<BTreeMap<u8, Level>>()
        };
        let init = levels(&vec![true; config.lanes.len()]);
        let safe = levels(&[]);
        let mut outputs = BTreeMap::new();
        for (&number, &level) in &init {
            let found = pin(number)?;
            if !found.output {
                return Err(OpenError::Pin(number, PinProblem::NotOutput));
            }
            if inputs.contains_key(&number) {
                return Err(OpenError::Pin(number, PinProblem::Twice));
            }
            outputs.insert(number, (level, safe[&number]));
        }
        let used: BTreeMap<u8, PinMode> = inputs
            .iter()
            .map(|(&pin, &(pull, _))| (pin, PinMode::Input(pull)))
            .chain(outputs.keys().map(|&pin| (pin, PinMode::Output)))
            .collect();
        for (number, mode) in extra_pins(config, pins, &used)? {
            match mode {
                PinMode::Input(pull) => {
                    inputs.insert(number, (pull, SENSOR_DEBOUNCE_US));
                }
                PinMode::Output => {
                    outputs.insert(number, (Level::Low, Level::Low));
                }
                PinMode::Off => {}
            }
        }
        // Every chaos input holds every relay off: a button until the race
        // releases it, a switch while it is on. A link sets its output's
        // safe level, which for a relay is off; each relay once, as a
        // device refuses two links of one input to one output.
        let relays: BTreeMap<u8, Level> = config
            .lanes
            .iter()
            .filter_map(|lane| lane.power)
            .map(|relay| (relay.number, outputs[&relay.number].1))
            .collect();
        let mut links = Vec::new();
        for button in &config.chaos_buttons {
            for (&output, &safe) in &relays {
                let link = Command::CfgLink {
                    input: button.input.number,
                    output,
                    when: button.input.active,
                    set: safe,
                    latch: !button.switch,
                };
                if !links.contains(&link) {
                    links.push(link);
                }
            }
        }
        Ok(Plan {
            inputs,
            outputs,
            links,
            watchdog_ms,
        })
    }

    /// What each pin set up is.
    fn setup(&self) -> BTreeMap<u8, PinMode> {
        self.inputs
            .iter()
            .map(|(&pin, &(pull, _))| (pin, PinMode::Input(pull)))
            .chain(self.outputs.keys().map(|&pin| (pin, PinMode::Output)))
            .collect()
    }

    /// The configuration lines between `CFG BEGIN` and `CFG END`.
    fn lines(&self) -> Vec<Command> {
        let inputs = self
            .inputs
            .iter()
            .map(|(&pin, &(pull, debounce_us))| Command::CfgIn {
                pin,
                pull,
                debounce_us,
            });
        let outputs = self
            .outputs
            .iter()
            .map(|(&pin, &(init, safe))| Command::CfgOut { pin, init, safe });
        inputs
            .chain(outputs)
            .chain(self.links.iter().cloned())
            .chain([Command::CfgWatchdog {
                ms: self.watchdog_ms,
            }])
            .collect()
    }

    /// The id the device reports for this configuration (section 4.3).
    fn id(&self) -> String {
        let lines: Vec<Vec<String>> = self
            .lines()
            .iter()
            .map(|command| command.words()[1..].to_vec())
            .collect();
        cfg_id(&lines).expect("the lines this connector writes are readable")
    }

    fn commands(&self, save: bool) -> Vec<Command> {
        std::iter::once(Command::CfgBegin)
            .chain(self.lines())
            .chain([Command::CfgEnd { save }])
            .collect()
    }
}

/// Sends `plan` from `CFG BEGIN` to `CFG END`; the `cfg` the device
/// reports then.
fn configure<P: Read + Write>(
    wire: &mut Wire<P>,
    plan: &Plan,
    save: bool,
) -> Result<Option<String>, OpenError> {
    let mut cfg = None;
    for command in plan.commands(save) {
        let response = wire.request(&command)?;
        if matches!(command, Command::CfgEnd { .. }) {
            cfg = crate::message::field(&response.fields, "cfg").map(str::to_owned);
            if cfg.as_deref() != Some(plan.id().as_str()) {
                tracing::warn!(
                    "{NAME}: the device reports the configuration {cfg:?}, not {}",
                    plan.id()
                );
            }
        }
    }
    Ok(cfg)
}

/// The level that switches an output's load on (`on`) or off.
fn output_level(load_on: Level, on: bool) -> Level {
    match (load_on, on) {
        (level, true) => level,
        (Level::High, false) => Level::Low,
        (Level::Low, false) => Level::High,
    }
}

/// A response: its data lines and the fields of its final `OK`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// The words of each data line.
    pub data: Vec<Vec<String>>,
    /// The fields after `OK`.
    pub fields: Vec<String>,
}

/// Which way the bytes go to the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Serial,
    Tcp,
    Ble,
}

/// Why settings could not be read or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// The device has no settings (capability `settings`).
    Unsupported,
    /// The device has no setting with this key.
    NoSuchSetting(String),
    /// Changing this setting needs a proof, which this host cannot give
    /// yet.
    Protected(String),
    /// A secret is never sent over this transport (TCP, or one not known).
    InsecureLink(String),
    /// The value is not one the setting takes.
    Value(String, ValueError),
    /// The action needs a proof with the device's key, which is not known.
    NoKey,
    /// The device has a key this host does not know: it must be cleared
    /// at the device first (section 7.2).
    DeviceHasKey,
    /// Only over a serial link, not over TCP or Bluetooth LE (`KEY`).
    NotSerial,
    /// The device has no key: a protected action needs one set first.
    DeviceHasNoKey,
    /// `UPDATE APPLY` went out but its answer did not come: the device may
    /// be restarting with the new image already.
    ApplyUnanswered,
    /// The device lacks the capability for this (`update`, `bootloader`).
    Missing(&'static str),
    /// The firmware image is larger than the device takes.
    TooLarge { size: usize, max: usize },
    /// A name the device would not take: longer than 32 bytes, or with
    /// `"`, `\` or a control character.
    InvalidName,
    /// The device refused, or did not answer.
    Request(RequestError),
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingsError::Unsupported => write!(f, "the device has no settings"),
            SettingsError::NoSuchSetting(key) => write!(f, "the device has no setting {key}"),
            SettingsError::Protected(key) => {
                write!(f, "changing {key} needs a proof this host cannot give yet")
            }
            SettingsError::InsecureLink(key) => {
                write!(f, "the secret {key} is not sent over this connection")
            }
            SettingsError::Value(key, e) => write!(f, "{key}: {e}"),
            SettingsError::NoKey => write!(f, "no key of the device is known"),
            SettingsError::DeviceHasKey => {
                write!(f, "the device has a key this host does not know")
            }
            SettingsError::NotSerial => write!(f, "only over a serial link"),
            SettingsError::DeviceHasNoKey => write!(f, "the device has no key"),
            SettingsError::ApplyUnanswered => {
                write!(f, "UPDATE APPLY went out without an answer")
            }
            SettingsError::Missing(cap) => write!(f, "the device lacks the capability {cap}"),
            SettingsError::TooLarge { size, max } => {
                write!(f, "the image has {size} bytes; the device takes {max}")
            }
            SettingsError::InvalidName => write!(
                f,
                "a name has at most 32 bytes and no quote, backslash or control character"
            ),
            SettingsError::Request(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for SettingsError {}

impl From<RequestError> for SettingsError {
    fn from(e: RequestError) -> SettingsError {
        SettingsError::Request(e)
    }
}

/// How long closing waits for the session to end.
const CLOSE_WAIT: Duration = Duration::from_secs(1);

/// How long the device is busy after a failed proof, and a little more.
const BUSY_WAIT: Duration = Duration::from_millis(1_100);

/// How long the device may take to check an image (`UPDATE END`, `APPLY`).
const UPDATE_PATIENCE: Duration = Duration::from_secs(120);

/// How many blocks of an update may be in flight at once (section 8).
pub const DATA_WINDOW: usize = 8;

/// How long a command about settings may take.
const SETTINGS_WAIT: Duration = Duration::from_secs(5);

/// Why a command given through [`OsrpController::request`] got no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestError {
    /// The device answered `ERR`: its code and text.
    Refused(String, Option<String>),
    /// No answer in time.
    NoAnswer,
    /// The connection has ended, or broke while waiting.
    Closed,
    /// The command's guard said no right before it was sent.
    NotNow,
}

impl std::fmt::Display for RequestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RequestError::Refused(code, Some(text)) => {
                write!(f, "the device refused: {code} ({text})")
            }
            RequestError::Refused(code, None) => write!(f, "the device refused: {code}"),
            RequestError::NoAnswer => write!(f, "the device did not answer in time"),
            RequestError::Closed => write!(f, "the connection has ended"),
            RequestError::NotNow => write!(f, "not now"),
        }
    }
}

impl std::error::Error for RequestError {}

/// The data lines of a response so far. A command is sent again once no
/// line came for it for a while (section 2). If the device was still
/// answering (e.g. paused on a slow link), it drops the command sent again
/// and goes on; if it had finished (its final line lost), it answers
/// afresh. So after sending again a line already kept is not kept twice,
/// and any other is added; at the end, if the lines since the last sending
/// again hold every line kept, they were a whole answer afresh and give the
/// order, else the order of arrival does.
#[derive(Default)]
struct DataLines {
    /// Every line, once, in the order it first came.
    lines: Vec<Vec<String>>,
    /// The lines since the command was last sent again, if it was.
    since_resent: Option<Vec<Vec<String>>>,
}

impl DataLines {
    fn sent_again(&mut self) {
        self.since_resent = Some(Vec::new());
    }

    fn push(&mut self, words: Vec<String>) {
        if let Some(pass) = &mut self.since_resent {
            pass.push(words.clone());
            if self.lines.contains(&words) {
                return;
            }
        }
        self.lines.push(words);
    }

    fn take(&mut self) -> Vec<Vec<String>> {
        let lines = std::mem::take(&mut self.lines);
        match self.since_resent.take() {
            Some(pass) if lines.iter().all(|line| pass.contains(line)) => {
                let mut afresh: Vec<Vec<String>> = Vec::new();
                for line in pass {
                    if !afresh.contains(&line) {
                        afresh.push(line);
                    }
                }
                afresh
            }
            _ => lines,
        }
    }
}

/// The byte stream to the device, read line by line.
struct Wire<P> {
    /// `None` once closed.
    port: Option<P>,
    timing: Timing,
    buffer: Vec<u8>,
    /// Bytes of a line too long to keep are being dropped.
    dropping: bool,
    /// Lines read while waiting for a response, for the worker.
    backlog: VecDeque<Result<Line, LineError>>,
    next_id: u16,
}

impl<P: Read + Write> Wire<P> {
    fn new(port: P, timing: Timing) -> Wire<P> {
        Wire {
            port: Some(port),
            timing,
            buffer: Vec::new(),
            dropping: false,
            backlog: VecDeque::new(),
            next_id: 1,
        }
    }

    fn take_id(&mut self) -> u16 {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).unwrap_or(1);
        id
    }

    fn port(&mut self) -> io::Result<&mut P> {
        self.port
            .as_mut()
            .ok_or_else(|| io::Error::new(ErrorKind::NotConnected, "closed"))
    }

    /// Lets go of the byte stream, e.g. so a serial port can be opened
    /// again.
    fn close(&mut self) {
        self.port = None;
        self.buffer.clear();
        self.dropping = false;
        self.backlog.clear();
    }

    fn send(&mut self, line: &Line) -> io::Result<()> {
        let mut bytes = line.encode().into_bytes();
        bytes.push(b'\n');
        let port = self.port()?;
        port.write_all(&bytes)?;
        port.flush()
    }

    /// Reads once and returns the lines completed; none after a timeout.
    fn read(&mut self) -> io::Result<Vec<Result<Line, LineError>>> {
        let mut chunk = [0u8; 512];
        let n = match self.port()?.read(&mut chunk) {
            Ok(0) => return Err(io::Error::new(ErrorKind::UnexpectedEof, "port closed")),
            Ok(n) => n,
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                return Ok(Vec::new());
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut lines = Vec::new();
        for &byte in &chunk[..n] {
            if byte == b'\n' {
                let raw = std::mem::take(&mut self.buffer);
                if std::mem::take(&mut self.dropping) {
                    lines.push(Err(LineError::TooLong));
                    continue;
                }
                let raw = raw.strip_suffix(b"\r").unwrap_or(&raw);
                // A host drops every line from the device without a
                // checksum (section 2).
                lines.push(match std::str::from_utf8(raw) {
                    Ok(text) => match Line::parse_signed(text) {
                        Ok((line, true)) => Ok(line),
                        Ok((_, false)) => Err(LineError::Unsigned),
                        Err(e) => Err(e),
                    },
                    Err(_) => Err(LineError::BadField),
                });
            } else if self.buffer.len() > MAX_LINE + 1 {
                self.dropping = true;
                self.buffer.clear();
            } else if !self.dropping {
                self.buffer.push(byte);
            }
        }
        Ok(lines)
    }

    /// Sends `command` and waits for its final response, sending it again
    /// after each timeout up to `tries` times, or until `until` if given.
    fn request_until(
        &mut self,
        command: &Command,
        until: Option<Instant>,
    ) -> Result<Response, OpenError> {
        let id = self.take_id();
        let line = command.line(id);
        let mut tries = 0;
        let mut data = DataLines::default();
        loop {
            self.send(&line)?;
            tries += 1;
            if tries > 1 {
                data.sent_again();
            }
            // Counted from the last line for the command (section 2).
            let mut deadline = Instant::now() + self.timing.response_timeout;
            while Instant::now() < deadline {
                let mut lines = self.read()?.into_iter();
                while let Some(read) = lines.next() {
                    let ours = matches!(&read, Ok(line)
                        if line.kind == Kind::Response && line.number == Some(u32::from(id)));
                    if !ours {
                        self.backlog.push_back(read);
                        continue;
                    }
                    deadline = Instant::now() + self.timing.response_timeout;
                    let Ok(Ok(FromDevice::Reply { reply, .. })) = read.map(FromDevice::from_line)
                    else {
                        continue;
                    };
                    let done = match reply {
                        Reply::Data(words) => {
                            data.push(words);
                            continue;
                        }
                        Reply::Ok(fields) => Ok(Response {
                            data: data.take(),
                            fields,
                        }),
                        Reply::Err { code, text } => Err(OpenError::Refused(code, text)),
                    };
                    // What came after the response, e.g. the events after
                    // START, is read later.
                    self.backlog.extend(lines);
                    return done;
                }
            }
            let again = match until {
                Some(until) => Instant::now() < until,
                None => tries < self.timing.tries,
            };
            if !again {
                return Err(OpenError::NoAnswer);
            }
        }
    }

    fn request(&mut self, command: &Command) -> Result<Response, OpenError> {
        self.request_until(command, None)
    }

    /// Asks `INFO` until the device answers or `until`, e.g. while it
    /// starts.
    fn info_until(&mut self, until: Instant) -> Result<Info, OpenError> {
        let fields = self.request_until(&Command::Info, Some(until))?.fields;
        let info = Info::from_fields(&fields).map_err(|e| OpenError::Malformed(e.0))?;
        if info.proto.0 != MAJOR {
            return Err(OpenError::Incompatible(format!(
                "{}.{}",
                info.proto.0, info.proto.1
            )));
        }
        Ok(info)
    }

    /// Greets the device, resuming `resume` if given, right after `INFO`.
    fn hello(&mut self, resume: Option<&str>) -> Result<Hello, OpenError> {
        let command = Command::Hello {
            major: MAJOR,
            resume: resume.map(str::to_owned),
        };
        let fields = match self.request(&command) {
            Ok(response) => response.fields,
            Err(OpenError::Refused(code, _)) if code == "unsupported" => {
                return Err(OpenError::Incompatible("of another major version".into()));
            }
            // Another session exists (section 4.1): the device decides, never
            // this side; the host tries again later.
            Err(OpenError::Refused(code, _)) if code == "held" => return Err(OpenError::Held),
            Err(e) => return Err(e),
        };
        let hello = Hello::from_fields(&fields).map_err(|e| OpenError::Malformed(e.0))?;
        if hello.proto.0 != MAJOR {
            return Err(OpenError::Incompatible(format!(
                "{}.{}",
                hello.proto.0, hello.proto.1
            )));
        }
        // Nothing read before the greeting belongs to this session.
        self.backlog.clear();
        Ok(hello)
    }

    /// The device clock now.
    fn time(&mut self) -> Result<u64, OpenError> {
        let fields = self.request(&Command::Time)?.fields;
        fields
            .first()
            .and_then(|time| time.parse().ok())
            .ok_or_else(|| OpenError::Malformed(format!("TIME answered {fields:?}")))
    }
}

/// What the controller handle and the reader thread share.
struct Shared {
    state: Mutex<State>,
    /// The narrowest clock sample since the service last took one.
    samples: BestSample,
}

struct State {
    /// Requested power per lane.
    power: Vec<bool>,
    lights: Lights,
    /// Output levels set directly, which win over power and lights.
    direct: Option<BTreeMap<u8, Level>>,
    /// The output levels last confirmed by the device.
    outputs: BTreeMap<u8, Level>,
    /// The latest input levels: pin `n` is bit `n - 1`, set for high.
    inputs: Inputs,
    now: Timestamp,
    ended: Option<Ended>,
    /// The device's answer to the `HELLO` of the session now.
    hello: Hello,
    /// Whether the device is in the safe state, as far as this side knows:
    /// from `HELLO` and `SAFE` until the first `OUT` answered `OK`.
    safe: bool,
    /// Commands given through the controller, waiting to be sent.
    jobs: VecDeque<Job>,
    /// Counts the `SETTING` events taken in.
    settings_changed: u64,
    /// Counts the breaks bridged by resuming the session.
    resumes: u64,
    /// The session was left with `BYE`.
    left: bool,
    /// The controller was closed: the session ends with `BYE`.
    closing: bool,
    /// Numbers the jobs.
    next_job: u64,
    /// The settings read last, for when they may not be read now.
    settings: Option<Vec<Setting>>,
    /// Which way the bytes go, once the opener said so.
    transport: Option<Transport>,
}

/// A command given through the controller, with where its answer goes.
struct Job {
    /// To take it out of the queue when its asker gives up.
    id: u64,
    /// `QUEUED`, then `SENT` by the worker or `CANCELLED` by the asker,
    /// whichever comes first: a command given up on is never sent.
    fate: Arc<AtomicU8>,
    command: Command,
    reply: Sender<Result<Response, RequestError>>,
    /// Checked right before it is sent; if it says no, it is not.
    guard: Option<Guard>,
    /// How long the device may take to answer, sent again each second.
    patience: Option<Duration>,
}

const QUEUED: u8 = 0;
const SENT: u8 = 1;
const CANCELLED: u8 = 2;

/// What waits for the answer to a command given through the controller.
struct Ticket {
    id: u64,
    fate: Arc<AtomicU8>,
    answer: Receiver<Result<Response, RequestError>>,
    shared: Arc<Shared>,
}

impl Ticket {
    /// The answer, waiting up to `wait`; a command not sent by then is
    /// never sent.
    fn wait(self, wait: Duration) -> Result<Response, RequestError> {
        let answered = |result| match result {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(RequestError::NoAnswer),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(RequestError::Closed),
        };
        match self.answer.recv_timeout(wait) {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if self
                    .fate
                    .compare_exchange(QUEUED, CANCELLED, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    // Given up before it went: never sent, e.g. after a break.
                    let id = self.id;
                    self.shared.lock().jobs.retain(|job| job.id != id);
                    return Err(RequestError::NoAnswer);
                }
                // It went out meanwhile: its answer decides.
                answered(self.answer.recv_timeout(wait))
            }
            result => answered(result),
        }
    }
}

/// A command whose answer nobody waits for any more is not sent, e.g. the
/// blocks still queued when an update ends early.
impl Drop for Ticket {
    fn drop(&mut self) {
        if self
            .fate
            .compare_exchange(QUEUED, CANCELLED, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            let id = self.id;
            self.shared.lock().jobs.retain(|job| job.id != id);
        }
    }
}

/// Says whether a command may go to the device now, e.g. only while no run
/// is under way.
pub type Guard = Arc<dyn Fn() -> bool + Send + Sync>;

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock_or_recover()
    }
}

/// A connected OSRP device: its clock, outputs and what it said about
/// itself.
pub struct OsrpController {
    shared: Arc<Shared>,
    info: ControllerInfo,
    input_pins: u8,
    output_pins: u8,
    /// The words of each `CAP` line.
    caps: Vec<Vec<String>>,
    /// Held from `AUTH` until the command with the proof is answered: the
    /// device keeps one nonce at a time, so protected actions go one by
    /// one.
    proving: Mutex<()>,
    pins: Vec<Pin>,
    config: WiringConfig,
    /// What each pin set up is (`setup`).
    setup: BTreeMap<u8, PinMode>,
}

impl Controller for OsrpController {
    /// The device time of the latest tick or event; it never goes back.
    fn now(&self) -> Timestamp {
        self.shared.lock().now
    }

    fn set_power(&self, power: &[bool]) {
        let mut state = self.shared.lock();
        for (requested, on) in state.power.iter_mut().zip(power) {
            *requested = *on;
        }
    }

    fn set_lights(&self, lights: Lights) {
        self.shared.lock().lights = lights;
    }

    fn io(&self) -> Option<Io> {
        let state = self.shared.lock();
        let inputs = (0..self.input_pins)
            .map(|bit| state.inputs >> bit & 1 == 1)
            .collect();
        let outputs = (1..=self.output_pins)
            .map(|pin| state.outputs.get(&pin) == Some(&Level::High))
            .collect();
        Some(Io { inputs, outputs })
    }

    fn info(&self) -> ControllerInfo {
        self.info.clone()
    }

    /// The narrowest `PING` since the last call: sent at least once a
    /// second, answered with the device time when it read the command.
    fn clock_sample(&self) -> Option<ClockSample> {
        self.shared.samples.take()
    }
}

impl OsrpController {
    /// The session this host has with the device, to go on with after a
    /// restart of the host ([`start_resuming_session`]): the id of the
    /// last `HELLO` or resume answered; `None` once the session was left
    /// with `BYE`.
    pub fn session(&self) -> Option<String> {
        let state = self.shared.lock();
        (!state.left).then(|| state.hello.session.clone())
    }

    /// Why the connection ended, once it has; `None` while it runs.
    pub fn ended(&self) -> Option<Ended> {
        self.shared.lock().ended.clone()
    }

    /// What the device said about itself when the session began, or when
    /// it was last resumed.
    pub fn hello(&self) -> Hello {
        self.shared.lock().hello.clone()
    }

    /// Whether the device is in the safe state, as far as this side knows.
    pub fn safe(&self) -> bool {
        self.shared.lock().safe
    }

    /// The words of each `CAP` line the device sent, e.g. `["CAP", "io"]`.
    pub fn caps(&self) -> &[Vec<String>] {
        &self.caps
    }

    /// Whether the device has the capability `name`.
    pub fn has(&self, name: &str) -> bool {
        self.caps.iter().any(|words| {
            words.first().is_some_and(|w| w == "CAP") && words.get(1).is_some_and(|c| c == name)
        })
    }

    /// How many `SETTING` events the device reported in this connection.
    pub fn settings_changed(&self) -> u64 {
        self.shared.lock().settings_changed
    }

    /// How many breaks of the connection were bridged so far by resuming
    /// the session (`HELLO 1 resume=`): unseen by the race, but the device
    /// counts each as a new beginning, e.g. of the time a new firmware
    /// must be held before it is kept.
    pub fn resumes(&self) -> u64 {
        self.shared.lock().resumes
    }

    /// Ends the session with `BYE` (the device's outputs go to their safe
    /// level) and the connection, also while others still hold this
    /// controller, e.g. a race that has not got its next one yet; waits a
    /// moment for it, so that the device is free for the next connection.
    pub fn close(&self) {
        self.shared.lock().closing = true;
        let until = Instant::now() + CLOSE_WAIT;
        while self.shared.lock().ended.is_none() && Instant::now() < until {
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Notes which way the bytes go, which decides whether secrets may be
    /// sent (never over TCP, section 7.3).
    pub fn set_transport(&self, transport: Transport) {
        self.shared.lock().transport = Some(transport);
    }

    /// Which way the bytes go, if the opener said so.
    pub fn transport(&self) -> Option<Transport> {
        self.shared.lock().transport
    }

    /// The device's settings, read afresh (section 4.8), in the order it
    /// shows them.
    pub fn settings(&self) -> Result<Vec<Setting>, SettingsError> {
        if !self.has("settings") {
            return Err(SettingsError::Unsupported);
        }
        let response = self.request(Command::Settings { key: None }, SETTINGS_WAIT)?;
        let settings: Vec<Setting> = response
            .data
            .iter()
            .filter_map(|words| Setting::from_words(words))
            .collect();
        self.shared.lock().settings = Some(settings.clone());
        Ok(settings)
    }

    /// The settings as read last in this connection, without asking the
    /// device, e.g. while a run is under way.
    pub fn known_settings(&self) -> Option<Vec<Setting>> {
        self.shared.lock().settings.clone()
    }

    /// Changes settings together (`key`, value as typed); whether a
    /// restart is needed for them to take effect. Each value is checked
    /// against the settings read afresh first. Settings marked `auth=1`
    /// need a proof, which this host does not give yet; secrets go only
    /// over a serial link or Bluetooth LE. `guard`, if given, is asked
    /// right before each command goes out, e.g. whether a run began
    /// meanwhile.
    pub fn change_settings(
        &self,
        changes: &[(String, String)],
        guard: Option<Guard>,
    ) -> Result<bool, SettingsError> {
        self.change_settings_with(changes, guard, None)
    }

    /// As [`change_settings`](Self::change_settings), with the device's
    /// `key` to prove changes of settings marked `auth=1` (section 7.1);
    /// without it those are refused (`Protected`).
    pub fn change_settings_with(
        &self,
        changes: &[(String, String)],
        guard: Option<Guard>,
        key: Option<&Key>,
    ) -> Result<bool, SettingsError> {
        let settings = self.settings()?;
        let mut protected = false;
        let secure = matches!(self.transport(), Some(Transport::Serial | Transport::Ble));
        let mut checked = Vec::new();
        for (name, value) in changes {
            let setting = settings
                .iter()
                .find(|setting| setting.key == *name)
                .ok_or_else(|| SettingsError::NoSuchSetting(name.clone()))?;
            if setting.auth && key.is_none() {
                return Err(SettingsError::Protected(name.clone()));
            }
            protected |= setting.auth;
            if setting.is_secret() && !secure {
                return Err(SettingsError::InsecureLink(name.clone()));
            }
            let value = setting
                .check(value)
                .map_err(|e| SettingsError::Value(name.clone(), e))?;
            checked.push((name.clone(), value));
        }
        if checked.is_empty() {
            return Ok(settings.iter().any(|setting| setting.pending));
        }
        let send = |command| self.request_guarded(command, SETTINGS_WAIT, guard.clone());
        // The whole collection each time: a refused SET END ends it.
        let mut collect = |proof: Option<String>| {
            send(Command::SetBegin)?;
            for (name, value) in &checked {
                // After a refused line nothing is committed: no SET END, and
                // the next SET BEGIN (or HELLO, BYE, the end of the
                // connection) drops what was collected (section 4.8).
                send(Command::Set {
                    key: name.clone(),
                    value: value.clone(),
                })?;
            }
            send(Command::SetEnd { proof })
        };
        let done = match (protected, key) {
            // The proof covers every change collected, by key.
            (true, Some(key)) => {
                let action = Action::Set(checked.clone());
                self.proved(key, &action, guard.clone(), &mut collect)?
            }
            _ => collect(None)?,
        };
        Ok(field(&done.fields, "restart") == Some("1"))
    }

    /// The value of `key=` on the device's `CAP <name>` line, if any.
    pub fn cap_field(&self, name: &str, key: &str) -> Option<String> {
        self.caps
            .iter()
            .find(|words| {
                words.first().is_some_and(|w| w == "CAP") && words.get(1).is_some_and(|c| c == name)
            })
            .and_then(|words| field(&words[2..], key).map(str::to_owned))
    }

    /// Whether the device offers proofs (`auth=hmac` in `HELLO`).
    #[cfg(test)]
    pub fn offers_hmac(&self) -> bool {
        self.hello()
            .auth
            .is_some_and(|auth| auth.split(',').any(|method| method == "hmac"))
    }

    /// A fresh nonce (`AUTH hmac`); right after a failed proof the device
    /// is busy for a second, so it asks once more after that.
    fn nonce(&self, guard: Option<Guard>) -> Result<Vec<u8>, SettingsError> {
        let mut busy_once = false;
        loop {
            match self.request_guarded(Command::Auth, SETTINGS_WAIT, guard.clone()) {
                Ok(answer) => {
                    return field(&answer.fields, "nonce")
                        .and_then(auth::from_hex)
                        .filter(|nonce| nonce.len() == auth::NONCE_LEN)
                        .ok_or(SettingsError::Request(RequestError::Refused(
                            "internal".into(),
                            Some("AUTH answered without a nonce".into()),
                        )));
                }
                Err(RequestError::Refused(code, _)) if code == "busy" && !busy_once => {
                    busy_once = true;
                    thread::sleep(BUSY_WAIT);
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Whether the device has a key (section 7.2): `None` if it offers
    /// no proofs at all (no `auth=hmac` in `HELLO`). Asked with `AUTH
    /// hmac`, which a device without a key answers `auth_required`; the
    /// nonce it gives otherwise goes unused, and nothing else changes. Not
    /// while a proof is under way, whose nonce it would drop. `guard`, if
    /// given, is asked right before `AUTH` goes out.
    pub fn has_key(&self, guard: Option<Guard>) -> Result<Option<bool>, SettingsError> {
        if self.hello().auth.as_deref() != Some("hmac") {
            return Ok(None);
        }
        let _one_by_one = self.proving.lock_or_recover();
        match self.nonce(guard) {
            Ok(_) => Ok(Some(true)),
            Err(SettingsError::Request(RequestError::Refused(code, _)))
                if code == "auth_required" =>
            {
                Ok(Some(false))
            }
            Err(e) => Err(e),
        }
    }

    fn proof(&self, key: &Key, nonce: &[u8], action: &Action) -> String {
        auth::proof(key, nonce, &self.hello().uid, action)
    }

    /// Carries out a protected action: a nonce (`AUTH hmac`), then `send`
    /// with the proof of `action`, one protected action at a time. A proof
    /// refused (`auth_failed`) is tried once more with a fresh nonce, since
    /// the nonce may have been used up or run out meanwhile; refused again,
    /// the device has another key. A device without a key gives
    /// `DeviceHasNoKey`.
    fn proved(
        &self,
        key: &Key,
        action: &Action,
        guard: Option<Guard>,
        send: &mut dyn FnMut(Option<String>) -> Result<Response, RequestError>,
    ) -> Result<Response, SettingsError> {
        let _one_by_one = self.proving.lock_or_recover();
        let mut again = true;
        loop {
            let nonce = match self.nonce(guard.clone()) {
                Err(SettingsError::Request(RequestError::Refused(code, _)))
                    if code == "auth_required" =>
                {
                    return Err(SettingsError::DeviceHasNoKey);
                }
                nonce => nonce?,
            };
            match send(Some(self.proof(key, &nonce, action))) {
                Err(RequestError::Refused(code, _)) if code == "auth_failed" && again => {
                    again = false;
                }
                Err(RequestError::Refused(code, _)) if code == "auth_failed" => {
                    return Err(SettingsError::DeviceHasKey);
                }
                answer => return answer.map_err(SettingsError::from),
            }
        }
    }

    /// Sets the device's key to `new` with `KEY set`, only over a serial
    /// link (section 7.2). While the device has a key, `current` proves
    /// it; a device whose key is not known answers `DeviceHasKey`, and its
    /// key has to be cleared at the device or entered.
    pub fn set_key(&self, new: &Key, current: Option<&Key>) -> Result<(), SettingsError> {
        if self.transport() != Some(Transport::Serial) {
            return Err(SettingsError::NotSerial);
        }
        let plain = || match self.request(
            Command::KeySet {
                key: new.to_hex(),
                proof: None,
            },
            SETTINGS_WAIT,
        ) {
            Ok(_) => Ok(()),
            // It has a key, which proves the change.
            Err(RequestError::Refused(code, _)) if code == "auth_required" => {
                Err(SettingsError::DeviceHasKey)
            }
            Err(e) => Err(e.into()),
        };
        let Some(current) = current else {
            return plain();
        };
        let mut send = |proof| {
            self.request(
                Command::KeySet {
                    key: new.to_hex(),
                    proof,
                },
                SETTINGS_WAIT,
            )
        };
        match self.proved(current, &Action::KeySet(new.clone()), None, &mut send) {
            Ok(_) => Ok(()),
            // No key on the device: none to prove.
            Err(SettingsError::DeviceHasNoKey) => plain(),
            Err(e) => Err(e),
        }
    }

    /// Clears the device's key with `KEY clear`, proved with `key`, only
    /// over a serial link. A device without a key is fine as it is.
    pub fn clear_key(&self, key: &Key) -> Result<(), SettingsError> {
        if self.transport() != Some(Transport::Serial) {
            return Err(SettingsError::NotSerial);
        }
        let mut send = |proof| self.request(Command::KeyClear { proof }, SETTINGS_WAIT);
        match self.proved(key, &Action::KeyClear, None, &mut send) {
            Ok(_) | Err(SettingsError::DeviceHasNoKey) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// The most bytes of a firmware image the device takes (`CAP update
    /// max=`), if it can be updated.
    pub fn update_max(&self) -> Option<usize> {
        self.cap_field("update", "max")
            .and_then(|max| max.parse().ok())
    }

    /// Updates the device's firmware with `image` (section 8): `UPDATE
    /// BEGIN` proved with `key` over the image's SHA-256, the blocks of
    /// the size the device asks for, `END` and `APPLY`, after which the
    /// device restarts with it and the connection ends. `progress` hears
    /// the bytes sent so far and in all, and when `APPLY` is about to go
    /// out; `guard` is asked before each command. On any failure the update is over; a new one begins with
    /// `BEGIN` again.
    pub fn update(
        &self,
        image: &[u8],
        version: Option<&str>,
        key: &Key,
        guard: Option<Guard>,
        progress: &mut dyn FnMut(UpdateProgress),
    ) -> Result<(), SettingsError> {
        use base64::Engine;
        use base64::engine::general_purpose::STANDARD as BASE64;

        if !self.has("update") {
            return Err(SettingsError::Missing("update"));
        }
        if let Some(max) = self.update_max()
            && image.len() > max
        {
            return Err(SettingsError::TooLarge {
                size: image.len(),
                max,
            });
        }
        let sha256 = auth::sha256_hex(image);
        // A version that is no plain token is left out; it is for people.
        let version = version
            .filter(|v| {
                !v.is_empty()
                    && v.len() <= 32
                    && v.bytes()
                        .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'*')
            })
            .map(str::to_owned);
        let action = Action::Update {
            sha256: sha256.clone(),
        };
        let mut begin = |proof: Option<String>| {
            self.request_guarded(
                Command::UpdateBegin {
                    size: image.len(),
                    sha256: sha256.clone(),
                    version: version.clone(),
                    proof: proof.unwrap_or_default(),
                },
                SETTINGS_WAIT,
                guard.clone(),
            )
        };
        let begun = self.proved(key, &action, guard.clone(), &mut begin)?;
        let chunk: usize = field(&begun.fields, "chunk")
            .and_then(|chunk| chunk.parse().ok())
            .filter(|&chunk| chunk > 0)
            .ok_or(SettingsError::Request(RequestError::Refused(
                "internal".into(),
                Some("UPDATE BEGIN answered without a chunk size".into()),
            )))?;
        progress(UpdateProgress::Sent {
            sent: 0,
            total: image.len(),
        });
        // Up to DATA_WINDOW blocks in flight; each answer waited for in
        // order, then the next block queued.
        let mut waiting: VecDeque<(usize, Ticket)> = VecDeque::new();
        let mut sent = 0;
        let mut blocks = image.chunks(chunk).enumerate();
        loop {
            while waiting.len() < DATA_WINDOW {
                let Some((index, block)) = blocks.next() else {
                    break;
                };
                let offset = index * chunk;
                let command = Command::UpdateData {
                    offset,
                    data: BASE64.encode(block),
                };
                waiting.push_back((block.len(), self.submit(command, guard.clone(), None)?));
            }
            let Some((length, ticket)) = waiting.pop_front() else {
                break;
            };
            ticket.wait(SETTINGS_WAIT)?;
            sent += length;
            progress(UpdateProgress::Sent {
                sent,
                total: image.len(),
            });
        }
        // The device checks the image, which may take a while; it drops
        // the command sent again meanwhile.
        let slow = |command| {
            self.request_patient(
                command,
                UPDATE_PATIENCE,
                guard.clone(),
                Some(UPDATE_PATIENCE),
            )
        };
        drop(waiting);
        slow(Command::UpdateEnd)?;
        progress(UpdateProgress::Applying);
        let apply = self.submit(Command::UpdateApply, guard.clone(), Some(UPDATE_PATIENCE))?;
        let fate = apply.fate.clone();
        let answer = apply.wait(UPDATE_PATIENCE);
        let went_out = fate.load(Ordering::SeqCst) == SENT;
        match answer {
            // Gone out: the device may be restarting with the image. One
            // that never went out is lost like any other command.
            Err(RequestError::NoAnswer | RequestError::Closed) if went_out => {
                Err(SettingsError::ApplyUnanswered)
            }
            answer => answer.map(|_| ()).map_err(SettingsError::from),
        }
    }

    /// Restarts the device into its maker's bootloader (`BOOTLOADER`,
    /// capability `bootloader`), proved with `key`; the connection ends.
    pub fn bootloader(&self, key: &Key, guard: Option<Guard>) -> Result<(), SettingsError> {
        if !self.has("bootloader") {
            return Err(SettingsError::Missing("bootloader"));
        }
        let mut send = |proof: Option<String>| {
            self.request_guarded(
                Command::Bootloader {
                    proof: proof.unwrap_or_default(),
                },
                SETTINGS_WAIT,
                guard.clone(),
            )
        };
        self.proved(key, &Action::Bootloader, guard.clone(), &mut send)?;
        Ok(())
    }

    /// Restarts the device (`RESTART`): it enters the safe state, starts
    /// anew and the connection ends; the service connects again.
    /// `guard`, if given, is asked right before `RESTART` goes out.
    pub fn restart(&self, guard: Option<Guard>) -> Result<(), SettingsError> {
        if !self.has("settings") {
            return Err(SettingsError::Unsupported);
        }
        self.request_guarded(Command::Restart, SETTINGS_WAIT, guard)?;
        Ok(())
    }

    /// Gives the device a name and has it stored (`NAME`, capability
    /// `persist`; empty for none): at most 32 bytes of UTF-8, without `"`,
    /// `\` and control characters. The device advertises it from then on.
    /// `guard`, if given, is asked right before `NAME` goes out.
    pub fn set_name(&self, name: &str, guard: Option<Guard>) -> Result<(), SettingsError> {
        if !self.has("persist") {
            return Err(SettingsError::Missing("persist"));
        }
        if !valid_name(name) {
            return Err(SettingsError::InvalidName);
        }
        self.request_guarded(
            Command::Name {
                name: name.to_owned(),
            },
            SETTINGS_WAIT,
            guard,
        )?;
        self.shared.lock().hello.name = name.to_owned();
        Ok(())
    }

    /// Sends `command` to the device in the running session and waits up
    /// to `wait` for its answer. Commands go one at a time, after setting
    /// the outputs.
    pub fn request(&self, command: Command, wait: Duration) -> Result<Response, RequestError> {
        self.request_guarded(command, wait, None)
    }

    /// As [`request`](Self::request), but the command goes out only if
    /// `guard` still says yes right before; else `RequestError::NotNow`. A
    /// command not sent when the wait is over is never sent.
    pub fn request_guarded(
        &self,
        command: Command,
        wait: Duration,
        guard: Option<Guard>,
    ) -> Result<Response, RequestError> {
        self.request_patient(command, wait, guard, None)
    }

    /// As [`request_guarded`](Self::request_guarded); with `patience` the
    /// device may take that long to answer (sent again each second, which
    /// it drops while it works) before the connection counts as broken.
    pub fn request_patient(
        &self,
        command: Command,
        wait: Duration,
        guard: Option<Guard>,
        patience: Option<Duration>,
    ) -> Result<Response, RequestError> {
        self.submit(command, guard, patience)?.wait(wait)
    }

    /// Queues `command` and hands back what waits for its answer, so that
    /// several can be on their way (blocks of an update).
    fn submit(
        &self,
        command: Command,
        guard: Option<Guard>,
        patience: Option<Duration>,
    ) -> Result<Ticket, RequestError> {
        let (reply, answer) = mpsc::channel();
        let fate = Arc::new(AtomicU8::new(QUEUED));
        let id = {
            let mut state = self.shared.lock();
            if state.ended.is_some() {
                return Err(RequestError::Closed);
            }
            state.next_job += 1;
            let id = state.next_job;
            state.jobs.push_back(Job {
                id,
                fate: fate.clone(),
                command,
                reply,
                guard,
                patience,
            });
            id
        };
        Ok(Ticket {
            id,
            fate,
            answer,
            shared: self.shared.clone(),
        })
    }

    /// The pins the device offers.
    pub fn pins(&self) -> &[Pin] {
        &self.pins
    }

    /// What each pin set up on the device is: those the wiring uses and
    /// the extra ones it asks for (`WiringConfig::pin_setup`); a pin not
    /// listed is not set up. Empty in a session to manage the device.
    pub fn setup(&self) -> &BTreeMap<u8, PinMode> {
        &self.setup
    }

    /// Sets outputs directly (`pin`, high), e.g. to find out where a relay
    /// is wired, until `None` hands them back to the lane power and the
    /// start lights. Only configured outputs can be set.
    pub fn set_outputs(&self, levels: Option<Vec<(u8, bool)>>) {
        self.shared.lock().direct = levels.map(|levels| {
            levels
                .into_iter()
                .map(|(pin, high)| (pin, if high { Level::High } else { Level::Low }))
                .collect()
        });
    }

    /// The output levels the device confirmed last.
    pub fn outputs(&self) -> BTreeMap<u8, Level> {
        self.shared.lock().outputs.clone()
    }

    /// The latest input levels: pin `n` is bit `n - 1`, set for high.
    pub fn inputs(&self) -> Inputs {
        self.shared.lock().inputs
    }

    /// The wiring the device was set up for.
    pub fn config(&self) -> &WiringConfig {
        &self.config
    }
}

/// A command sent and not yet answered.
struct Pending {
    id: u16,
    line: Line,
    sent_at: Instant,
    tries: u32,
    /// The outputs it sets, if it is an `OUT`.
    outputs: Option<BTreeMap<u8, Level>>,
    /// The outputs it releases, if it is a `RELEASE`.
    releases: Vec<u8>,
    /// Where the answer goes, for a command given through the controller.
    reply: Option<Sender<Result<Response, RequestError>>>,
    /// Its data lines so far.
    data: DataLines,
    /// For a command the device may work on for long (`UPDATE END`,
    /// `APPLY`): sent again each second until then, not given up after
    /// `tries`.
    patient_until: Option<Instant>,
    /// For a `PING` sent once only, when: its answer is a clock sample.
    ping_sent: Option<Instant>,
}

/// The reader thread's state.
struct Worker<P> {
    wire: Wire<P>,
    /// Opens the stream again after a break, if the session may go on.
    reopen: Option<Reopen<P>>,
    /// The device's uid, start and configuration: a session goes on only
    /// with the same.
    uid: String,
    boot: String,
    cfg: Option<String>,
    /// The session to resume after a break.
    session: String,
    /// After resuming, the device's last event: outputs are set only once
    /// every event up to it is taken in (section 4.4).
    catch_up_to: Option<u32>,
    /// When the device last entered the safe state, as reported.
    safe_at: Option<Instant>,
    tracker: Tracker,
    config: WiringConfig,
    /// Every output set up, the wiring's and the extra ones
    /// (`WiringConfig::pin_setup`), which are low unless set directly.
    set_outputs: Vec<u8>,
    shared: Arc<Shared>,
    /// The next event number expected.
    expected: u32,
    /// The last event number acknowledged.
    acked: u32,
    /// The latest device time seen, in µs.
    latest: u64,
    mask: Inputs,
    pending: Option<Pending>,
    /// `UPDATE DATA` sent and not answered yet, up to [`DATA_WINDOW`] at
    /// once (section 8); no other command goes out meanwhile.
    in_flight: Vec<Pending>,
    /// The outputs sent last.
    sent: Option<BTreeMap<u8, Level>>,
    /// The event last asked for with `N`, and when.
    nacked: Option<(u32, Instant)>,
    /// A gap or a dropped line was seen: ask for the next event again.
    want_nack: bool,
    /// The expected event is known to be missing (a later one came).
    gap: bool,
    /// The level each output linked to a chaos input is held at.
    link_levels: BTreeMap<u8, Level>,
    /// Outputs a link holds.
    held: BTreeMap<u8, Hold>,
    /// Hears the number of every event taken in, for tests.
    taken: Option<Sender<u32>>,
    /// When the last `PING` went out, if one has.
    last_ping: Option<Instant>,
    /// When the lines being taken in were read.
    read_at: Instant,
}

/// An output held by a link.
struct Hold {
    since: Instant,
    /// Whether the race has wanted it off since, as it does when it
    /// pauses; wanting it on again then releases it.
    wanted_off: bool,
}

/// Why the reader stopped reading.
enum Stop {
    /// Nobody uses the connection any more.
    Closed,
    /// The connection broke; the session may go on over a new one.
    Broken(Ended),
    /// The session cannot go on, e.g. the device lost events.
    Over(Ended),
}

impl From<Ended> for Stop {
    fn from(ended: Ended) -> Stop {
        match ended {
            Ended::Closed => Stop::Closed,
            ended => Stop::Broken(ended),
        }
    }
}

/// Says `BYE` on `wire`, best effort: the session ends, the device enters
/// the safe state and is free for the next session at once. `BYE` goes
/// out once: sent again after its answer was lost, a device that took it
/// drops it unanswered (the connection is no longer active), so a lost
/// answer is confirmed with `INFO` saying `held=0` instead (section 4.7).
/// Whether the device is known to be free.
fn bye<P: Read + Write>(wire: &mut Wire<P>) -> bool {
    let id = wire.take_id();
    if wire.send(&Command::Bye.line(id)).is_err() {
        return false;
    }
    let deadline = Instant::now() + wire.timing.response_timeout;
    while Instant::now() < deadline {
        let Ok(lines) = wire.read() else {
            return false;
        };
        let answered = lines.into_iter().any(|read| {
            matches!(&read, Ok(line)
                if line.kind == Kind::Response && line.number == Some(u32::from(id)))
        });
        if answered {
            return true;
        }
    }
    let until = Instant::now() + wire.timing.response_timeout;
    match wire.info_until(until) {
        Ok(info) if !info.held => true,
        Ok(_) => {
            tracing::warn!(
                "{NAME}: the device still has a session after BYE; it ends 60 s after its last \
                 line"
            );
            false
        }
        Err(_) => false,
    }
}

/// Why going on after a break failed.
enum Refused {
    /// Not now; it may work on the next try.
    NotYet(String),
    /// Never: the session is over.
    Never(String),
}

impl<P: Read + Write> Worker<P> {
    /// Whether nobody wants the connection any more: the controller was
    /// dropped (the worker holds the only other reference) or closed.
    fn let_go(&self) -> bool {
        Arc::strong_count(&self.shared) <= 1 || self.shared.lock().closing
    }

    fn run(mut self, passes: &Sender<TrackEvent>, inputs: &Sender<InputEvent>) {
        // Whether the session is given up on a working connection, so the
        // device hears BYE.
        let mut closed_or_over = false;
        let ended = loop {
            match self.run_until_end(passes, inputs) {
                Stop::Closed => {
                    closed_or_over = true;
                    break Ended::Closed;
                }
                Stop::Over(ended) => {
                    closed_or_over = true;
                    break ended;
                }
                Stop::Broken(ended) if self.reopen.is_none() => break ended,
                Stop::Broken(ended) => {
                    tracing::warn!("{NAME}: connection broken ({ended}); going on");
                    // Commands given through the controller are not sent
                    // on the new connection: their askers hear it ended.
                    self.pending = None;
                    self.in_flight.clear();
                    self.shared.lock().jobs.clear();
                    match self.resume() {
                        Ok(()) => tracing::info!("{NAME}: connection back, nothing lost"),
                        Err(ended) => break ended,
                    }
                }
            }
        };
        if closed_or_over {
            // Best effort, so the device's outputs go to their safe level
            // now rather than when its watchdog strikes, and it is free.
            // Kept unless the device confirmed it: then the next opening
            // tries to go on with it, and at worst hears `no_session`.
            let left = bye(&mut self.wire);
            self.shared.lock().left = left;
        }
        match &ended {
            Ended::Closed => tracing::debug!("{NAME}: connection closed"),
            ended => tracing::warn!("{NAME}: connection ended: {ended}"),
        }
        let mut state = self.shared.lock();
        state.ended = Some(ended);
        // Whoever waits for an answer hears that none comes.
        state.jobs.clear();
    }

    fn run_until_end(&mut self, passes: &Sender<TrackEvent>, inputs: &Sender<InputEvent>) -> Stop {
        let mut heard = Instant::now();
        let mut last_sent = Instant::now();
        // The worker holds one reference; the controller handle the other.
        while !self.let_go() {
            let mut lines: Vec<_> = self.wire.backlog.drain(..).collect();
            match self.wire.read() {
                Ok(read) => lines.extend(read),
                Err(e) => return Ended::from(e).into(),
            }
            // Lines of the backlog were read before: for them it is late,
            // which only widens a clock sample.
            self.read_at = Instant::now();
            for line in lines {
                match line.map(FromDevice::from_line) {
                    Ok(Ok(message)) => {
                        heard = Instant::now();
                        if let Some(stop) = self.handle(message, passes, inputs) {
                            return stop;
                        }
                    }
                    Ok(Err(malformed)) => tracing::debug!("{NAME}: dropped {}", malformed.0),
                    // A line dropped may have been an event (section 4.4).
                    Err(e) => {
                        tracing::debug!("{NAME}: dropped a line: {e}");
                        self.want_nack = true;
                    }
                }
            }
            let result = self.talk(&mut last_sent);
            if let Err(e) = result {
                return e.into();
            }
            if heard.elapsed() > self.wire.timing.silence {
                return Stop::Broken(Ended::Failed(format!(
                    "no line from the device for {} ms",
                    self.wire.timing.silence.as_millis()
                )));
            }
        }
        Stop::Closed
    }

    /// Opens the stream again and goes on with the session after the
    /// last event there is, trying until `resume_within` is over.
    fn resume(&mut self) -> Result<(), Ended> {
        self.wire.close();
        let timing = self.wire.timing;
        let until = Instant::now() + timing.resume_within;
        let mut why = String::from("not tried");
        loop {
            if self.let_go() {
                return Err(Ended::Closed);
            }
            if Instant::now() >= until {
                return Err(Ended::Failed(format!(
                    "the connection broke and could not go on within {} ms: {why}",
                    timing.resume_within.as_millis()
                )));
            }
            let Some(reopen) = self.reopen.as_mut() else {
                return Err(Ended::Failed("the connection broke".into()));
            };
            let attempt = match reopen() {
                Ok(port) => self.go_on(Wire::new(port, timing), until),
                Err(e) => Err(Refused::NotYet(e.to_string())),
            };
            match attempt {
                Ok(()) => return Ok(()),
                Err(Refused::Never(why)) => return Err(Ended::Failed(why)),
                Err(Refused::NotYet(now)) => {
                    tracing::debug!("{NAME}: cannot go on yet: {now}");
                    why = now;
                    thread::sleep(timing.response_timeout / 4);
                }
            }
        }
    }

    /// Goes on with the session on `wire`, if the device is the same,
    /// still has the session and kept every event this side still needs.
    fn go_on(&mut self, mut wire: Wire<P>, until: Instant) -> Result<(), Refused> {
        let not_yet = |e: OpenError| Refused::NotYet(e.to_string());
        let info = wire.info_until(until).map_err(not_yet)?;
        if !info.uid.eq_ignore_ascii_case(&self.uid) {
            return Err(Refused::Never(format!(
                "device {} answered instead of {}",
                info.uid, self.uid
            )));
        }
        if info.boot != self.boot {
            // The session is gone with the restart, and the race stops. The
            // device is greeted as a new host would (INFO, then HELLO, as
            // the session vectors have it) unless another host holds it,
            // and left at once with BYE, so that the service's next
            // connection finds it free and safe.
            if !info.held && wire.hello(None).is_ok() {
                bye(&mut wire);
            }
            return Err(Refused::Never("the device restarted".into()));
        }
        let hello = match wire.hello(Some(&self.session)) {
            Ok(hello) => hello,
            Err(OpenError::Refused(code, _)) if code == "no_session" => {
                return Err(Refused::Never(
                    "the device no longer has the session: another host greeted it, or it \
                     ended the session"
                        .into(),
                ));
            }
            Err(e) => return Err(not_yet(e)),
        };
        // The resume replaced the session: a later try resumes this one,
        // and whoever keeps the id hears of the new one at once.
        self.session = hello.session.clone();
        self.shared.lock().hello.session = hello.session.clone();
        // A session that cannot go on is left with BYE, so the device
        // makes its outputs safe at once.
        let give_up = |wire: &mut Wire<P>, why: String| {
            bye(wire);
            Err(Refused::Never(why))
        };
        if hello.boot != self.boot {
            return give_up(&mut wire, "the device restarted".into());
        }
        if hello.cfg != self.cfg {
            return give_up(&mut wire, "the device's configuration changed".into());
        }
        let have = self.expected.wrapping_sub(1);
        if hello.last < have {
            return give_up(
                &mut wire,
                format!("the device's last event is {}, before {have}", hello.last),
            );
        }
        let started = wire
            .request(&Command::Start {
                from: self.expected,
            })
            .map_err(not_yet)?;
        let lost = started
            .fields
            .iter()
            .find_map(|field| field.strip_prefix("lost="))
            .and_then(|count| count.parse::<u32>().ok())
            .unwrap_or(0);
        if lost > 0 {
            return give_up(
                &mut wire,
                format!("the device lost {lost} events during the break"),
            );
        }
        self.wire = wire;
        // Events from here on, acknowledged as they come; outputs set
        // again once every event up to `last` is in (section 4.4), since
        // the device may have gone to its safe state meanwhile.
        self.acked = self.expected.wrapping_sub(1);
        self.catch_up_to = (hello.last >= self.expected).then_some(hello.last);
        self.pending = None;
        self.in_flight.clear();
        self.sent = None;
        self.nacked = None;
        self.want_nack = false;
        self.gap = false;
        let mut state = self.shared.lock();
        state.hello = hello;
        state.resumes += 1;
        Ok(())
    }

    /// Takes in one message; why to stop reading, if so.
    fn handle(
        &mut self,
        message: FromDevice,
        passes: &Sender<TrackEvent>,
        inputs: &Sender<InputEvent>,
    ) -> Option<Stop> {
        match message {
            FromDevice::Tick { at } => self.observe(at),
            FromDevice::Event { seq, event } => {
                if seq == self.expected {
                    self.expected = self.expected.wrapping_add(1).max(1);
                    self.gap = false;
                    if self.catch_up_to.is_some_and(|last| self.expected > last) {
                        self.catch_up_to = None;
                    }
                    if let Some(taken) = &self.taken {
                        let _ = taken.send(seq);
                    }
                    return self.apply(event, passes, inputs);
                }
                // Ahead: some went missing. Behind: sent again, known.
                if seq.wrapping_sub(self.expected) < u32::MAX / 2 {
                    self.want_nack = true;
                    self.gap = true;
                }
            }
            FromDevice::Reply { id, reply } => {
                // A block of an update: answered on its own.
                if let Some(at) = self.in_flight.iter().position(|p| p.id == id) {
                    let answer = match reply {
                        Reply::Data(_) => return None,
                        Reply::Ok(fields) => Ok(Response {
                            data: Vec::new(),
                            fields,
                        }),
                        Reply::Err { code, text } => Err(RequestError::Refused(code, text)),
                    };
                    let done = self.in_flight.remove(at);
                    if let Some(reply) = done.reply {
                        let _ = reply.send(answer);
                    }
                    return None;
                }
                // A late answer to a command given up meanwhile.
                let pending = self.pending.as_mut().filter(|p| p.id == id)?;
                match reply {
                    Reply::Data(words) => {
                        // A long answer is no silence (section 2).
                        pending.sent_at = Instant::now();
                        pending.data.push(words);
                    }
                    Reply::Ok(fields) => {
                        let pending = self.pending.take()?;
                        if let Some(sent) = pending.ping_sent {
                            self.clock_sampled(sent, &fields);
                        }
                        if let Some(outputs) = &pending.outputs {
                            let mut state = self.shared.lock();
                            // The first OUT answered OK ends the safe state.
                            state.safe = false;
                            for (pin, level) in outputs {
                                if !self.held.contains_key(pin) {
                                    state.outputs.insert(*pin, *level);
                                }
                            }
                        }
                        for pin in pending.releases.clone() {
                            self.released(pin);
                        }
                        if let Some(reply) = pending.reply {
                            let mut data = pending.data;
                            let _ = reply.send(Ok(Response {
                                data: data.take(),
                                fields,
                            }));
                        }
                    }
                    Reply::Err { code, text } => {
                        let pending = self.pending.take()?;
                        match pending.reply {
                            Some(reply) => {
                                let _ = reply.send(Err(RequestError::Refused(code, text)));
                            }
                            None => tracing::warn!(
                                "{NAME}: the device refused {:?}: {code} {}",
                                pending.line.fields,
                                text.unwrap_or_default()
                            ),
                        }
                    }
                }
            }
            FromDevice::Log { level, text } => match level.as_str() {
                "error" => tracing::error!("{NAME} device: {text}"),
                "warn" => tracing::warn!("{NAME} device: {text}"),
                "info" => tracing::info!("{NAME} device: {text}"),
                _ => tracing::debug!("{NAME} device: {text}"),
            },
        }
        None
    }

    /// Takes the answer `fields` to a `PING` sent once at `sent` as a
    /// clock sample: its time is the device clock when it read the command.
    fn clock_sampled(&mut self, sent: Instant, fields: &[String]) {
        let Some(time) = fields.first().and_then(|time| time.parse::<u64>().ok()) else {
            return;
        };
        self.observe(time);
        let sample = ClockSample {
            sent,
            device: self.tracker.timestamp(time as u32),
            received: self.read_at,
        };
        tracing::trace!(
            "{NAME}: clock sample {:?} within {:?}",
            sample.device,
            sample.round_trip()
        );
        self.shared.samples.offer(sample);
    }

    /// Notes the device time `at` (µs) as now, unless it is older.
    fn observe(&mut self, at: u64) {
        self.latest = self.latest.max(at);
        self.tracker.sample(&Sample {
            polled_at: self.latest as u32,
            happened_at: self.latest as u32,
            inputs: self.mask,
            event: false,
            lost: 0,
        });
        if let Some(now) = self.tracker.now() {
            self.shared.lock().now = now;
        }
    }

    /// Takes in one event in order; why to stop reading, if so.
    fn apply(
        &mut self,
        event: Event,
        passes: &Sender<TrackEvent>,
        inputs: &Sender<InputEvent>,
    ) -> Option<Stop> {
        match event {
            Event::Input { pin, level, at } => {
                set_bit(&mut self.mask, pin, level);
                self.latest = self.latest.max(at);
                let events = self.tracker.sample(&Sample {
                    polled_at: self.latest as u32,
                    happened_at: at as u32,
                    inputs: self.mask,
                    event: true,
                    lost: 0,
                });
                let mut state = self.shared.lock();
                state.inputs = self.mask;
                if let Some(now) = self.tracker.now() {
                    state.now = now;
                }
                drop(state);
                (!forward(events, &self.config, passes, inputs)).then_some(Stop::Closed)
            }
            Event::Link { output, held, .. } => {
                if held {
                    tracing::info!("{NAME}: a chaos input holds output {output}");
                    self.held.insert(
                        output,
                        Hold {
                            since: Instant::now(),
                            wanted_off: false,
                        },
                    );
                    if let Some(level) = self.link_levels.get(&output) {
                        self.shared.lock().outputs.insert(output, *level);
                    }
                } else {
                    self.released(output);
                }
                None
            }
            Event::Lost { count, .. } => {
                // Passes may be among them: the session cannot go on as
                // if nothing happened.
                let _ = inputs.send(InputEvent::EventsLost {
                    count: u8::try_from(count).unwrap_or(u8::MAX),
                });
                Some(Stop::Over(Ended::Failed(format!(
                    "the device lost {count} events"
                ))))
            }
            Event::Safe { at, reason } => {
                tracing::warn!("{NAME}: the device entered the safe state ({reason})");
                self.latest = self.latest.max(at);
                // It forgot the levels asked for: they are set again once
                // the race has heard of it.
                self.sent = None;
                self.safe_at = Some(Instant::now());
                self.shared.lock().safe = true;
                let at = self.tracker.timestamp(at as u32);
                (passes.send(TrackEvent::PowerCut { at }).is_err()).then_some(Stop::Closed)
            }
            Event::Setting { key, .. } => {
                tracing::info!("{NAME}: the setting {key} changed at the device");
                self.shared.lock().settings_changed += 1;
                None
            }
            Event::Unknown(words) => {
                tracing::debug!("{NAME}: unknown event {words:?}");
                None
            }
        }
    }

    /// Acknowledges, asks again, sends outputs or a ping, as due.
    fn talk(&mut self, last_sent: &mut Instant) -> Result<(), Ended> {
        let timing = self.wire.timing;
        let have = self.expected.wrapping_sub(1);
        if have != self.acked && have != 0 {
            self.wire
                .send(&Line::new(Kind::Ack, Some(have), Vec::new()))?;
            self.acked = have;
            *last_sent = Instant::now();
        }
        self.ask_again(last_sent)?;
        if let Some(pending) = &mut self.pending {
            if pending.sent_at.elapsed() < timing.response_timeout {
                return Ok(());
            }
            let patient = pending
                .patient_until
                .is_some_and(|until| Instant::now() < until);
            if pending.tries >= timing.tries && !patient {
                return Err(Ended::NoAnswer {
                    missed: pending.tries,
                });
            }
            // Sent again with its number (section 2); which of the two
            // the answer is to is unknown, so it is no clock sample.
            pending.tries += 1;
            pending.ping_sent = None;
            pending.sent_at = Instant::now();
            pending.data.sent_again();
            let line = pending.line.clone();
            self.wire.send(&line)?;
            *last_sent = Instant::now();
            return Ok(());
        }
        // Blocks of an update in flight: each sent again on its own after
        // a second without an answer; nothing else goes out meanwhile but
        // more blocks.
        if !self.in_flight.is_empty() {
            for block in &mut self.in_flight {
                if block.sent_at.elapsed() < timing.response_timeout {
                    continue;
                }
                if block.tries >= timing.tries {
                    return Err(Ended::NoAnswer {
                        missed: block.tries,
                    });
                }
                block.tries += 1;
                block.sent_at = Instant::now();
                self.wire.send(&block.line)?;
                *last_sent = Instant::now();
            }
            return self.send_blocks(last_sent);
        }
        if self.next_is_block() {
            return self.send_blocks(last_sent);
        }
        // Outputs only once every event up to the device's last is in
        // after resuming, and a moment after the safe state, so the race
        // has heard of it first.
        let may_set =
            self.catch_up_to.is_none() && self.safe_at.is_none_or(|at| at.elapsed() >= SAFE_SETTLE);
        let wanted = self.wanted_outputs();
        let releases = if may_set {
            self.due_releases(&wanted)
        } else {
            Vec::new()
        };
        let changed = self.sent.as_ref() != Some(&wanted);
        // Outputs and releases go before commands given through the
        // controller; a job is taken from the queue only to be sent now.
        let outputs_due = may_set && changed && !wanted.is_empty();
        let mut patient_until = None;
        let job = if outputs_due || !releases.is_empty() {
            None
        } else {
            self.next_job()
        };
        let (command, outputs, reply) = if outputs_due {
            (
                Command::Out(wanted.iter().map(|(&pin, &level)| (pin, level)).collect()),
                Some(wanted.clone()),
                None,
            )
        } else if !releases.is_empty() {
            (Command::Release(releases.clone()), None, None)
        } else if let Some(Job {
            command,
            reply,
            patience,
            ..
        }) = job
        {
            patient_until = patience.map(|patience| Instant::now() + patience);
            (command, None, Some(reply))
        } else if last_sent.elapsed() >= timing.keepalive
            || self
                .last_ping
                .is_none_or(|at| at.elapsed() >= timing.clock_sample)
        {
            (Command::Ping, None, None)
        } else {
            return Ok(());
        };
        let releases = match command {
            Command::Release(_) => releases,
            _ => Vec::new(),
        };
        let id = self.wire.take_id();
        let line = command.line(id);
        let sent_at = Instant::now();
        self.wire.send(&line)?;
        let ping_sent = matches!(command, Command::Ping).then_some(sent_at);
        if ping_sent.is_some() {
            self.last_ping = ping_sent;
        }
        // INFO is no line that counts (section 2): the keepalive goes on
        // as if it had not been sent, so the session stays held.
        if !matches!(command, Command::Info) {
            *last_sent = Instant::now();
        }
        if outputs.is_some() {
            self.sent = Some(wanted);
        }
        self.pending = Some(Pending {
            id,
            line,
            sent_at: Instant::now(),
            tries: 1,
            outputs,
            releases,
            reply,
            data: DataLines::default(),
            patient_until,
            ping_sent,
        });
        Ok(())
    }

    /// Whether the next command given through the controller is a block of
    /// an update.
    fn next_is_block(&self) -> bool {
        self.shared
            .lock()
            .jobs
            .front()
            .is_some_and(|job| matches!(job.command, Command::UpdateData { .. }))
    }

    /// Sends the blocks waiting, up to [`DATA_WINDOW`] in flight.
    fn send_blocks(&mut self, last_sent: &mut Instant) -> Result<(), Ended> {
        while self.in_flight.len() < DATA_WINDOW && self.next_is_block() {
            let Some(job) = self.next_job() else {
                break;
            };
            let id = self.wire.take_id();
            let line = job.command.line(id);
            self.wire.send(&line)?;
            *last_sent = Instant::now();
            self.in_flight.push(Pending {
                id,
                line,
                sent_at: Instant::now(),
                tries: 1,
                outputs: None,
                releases: Vec::new(),
                reply: Some(job.reply),
                data: DataLines::default(),
                patient_until: None,
                ping_sent: None,
            });
        }
        Ok(())
    }

    /// The next command given through the controller whose guard lets it
    /// go; those it stops are answered `NotNow`.
    fn next_job(&mut self) -> Option<Job> {
        loop {
            let job = self.shared.lock().jobs.pop_front()?;
            match &job.guard {
                Some(guard) if !guard() => {
                    let _ = job.reply.send(Err(RequestError::NotNow));
                }
                // Sent only if its asker has not given up on it.
                _ if job
                    .fate
                    .compare_exchange(QUEUED, SENT, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok() =>
                {
                    return Some(job);
                }
                _ => {}
            }
        }
    }

    /// Asks for the first missing event with `N`: once for each gap or
    /// dropped line, and again if it has not come a second later.
    fn ask_again(&mut self, last_sent: &mut Instant) -> Result<(), Ended> {
        let asked_lately = self
            .nacked
            .is_some_and(|(seq, at)| seq == self.expected && at.elapsed() < NACK_AGAIN);
        let again = self.gap
            && self
                .nacked
                .is_some_and(|(seq, at)| seq == self.expected && at.elapsed() >= NACK_AGAIN);
        if (self.want_nack && !asked_lately) || again {
            self.wire
                .send(&Line::new(Kind::Nack, Some(self.expected), Vec::new()))?;
            self.nacked = Some((self.expected, Instant::now()));
            *last_sent = Instant::now();
        }
        self.want_nack = false;
        Ok(())
    }

    /// The held outputs to release now: those the race wants on again
    /// after wanting them off, or still wants on a while after the hold.
    fn due_releases(&mut self, wanted: &BTreeMap<u8, Level>) -> Vec<u8> {
        let release_after = self.wire.timing.release_after;
        let mut due = Vec::new();
        for (pin, hold) in &mut self.held {
            let off = self.link_levels.get(pin);
            if wanted.get(pin) == off {
                hold.wanted_off = true;
            } else if hold.wanted_off || hold.since.elapsed() >= release_after {
                due.push(*pin);
            }
        }
        due
    }

    /// A link released `output`: it shows what was asked for meanwhile.
    fn released(&mut self, output: u8) {
        if self.held.remove(&output).is_some() {
            tracing::info!("{NAME}: output {output} released");
        }
        if let Some(level) = self.sent.as_ref().and_then(|sent| sent.get(&output)) {
            self.shared.lock().outputs.insert(output, *level);
        }
    }

    /// The output levels to show now: set directly, else the lane power
    /// and the start lights.
    fn wanted_outputs(&self) -> BTreeMap<u8, Level> {
        let state = self.shared.lock();
        let mut levels: BTreeMap<u8, Level> = self
            .config
            .switched_outputs(&state.power, state.lights)
            .into_iter()
            .map(|(output, on)| (output.number, output_level(output.on, on)))
            .collect();
        for &pin in &self.set_outputs {
            levels.entry(pin).or_insert(Level::Low);
        }
        if let Some(direct) = &state.direct {
            for (pin, level) in direct {
                if let Some(slot) = levels.get_mut(pin) {
                    *slot = *level;
                }
            }
        }
        levels
    }
}

/// Hands on what the tracker reported, as the legacy connectors do:
/// track events on `passes`, everything but passes on `inputs`. Returns
/// `false` once nobody listens for passes any more.
fn forward(
    events: Vec<InputEvent>,
    config: &WiringConfig,
    passes: &Sender<TrackEvent>,
    inputs: &Sender<InputEvent>,
) -> bool {
    for event in events {
        if let Some(track_event) = track_event(event, config)
            && passes.send(track_event).is_err()
        {
            return false;
        }
        if !matches!(event, InputEvent::Pass { .. }) {
            // Nobody has to listen to the extra stream.
            let _ = inputs.send(event);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use std::sync::MutexGuard;

    use slotpilot_cc_wiring::{ChaosButton, LaneConfig, Output, StartLightOutputs};

    use super::*;
    use crate::fake::{FakeDevice, FakeState};

    const WAIT: Duration = Duration::from_secs(2);

    fn timing() -> Timing {
        Timing {
            response_timeout: Duration::from_millis(50),
            tries: 3,
            startup_timeout: Duration::from_millis(300),
            silence: Duration::from_millis(300),
            keepalive: Duration::from_millis(30),
            clock_sample: Duration::from_secs(1),
            release_after: Duration::from_millis(100),
            resume_within: Duration::from_millis(500),
            watchdog: Duration::from_secs(2),
        }
    }

    fn low(number: u8) -> Input {
        Input {
            number,
            active: Level::Low,
        }
    }

    /// Two lanes with sensors on pins 1 and 2 and relays on pins 3 and 4
    /// (high = power on), a chaos switch on pin 5 without a lane.
    fn config() -> WiringConfig {
        let lane = |sensor, relay| {
            LaneConfig::new(
                low(sensor),
                Some(Output {
                    number: relay,
                    on: Level::High,
                }),
            )
        };
        let mut config = WiringConfig::new(vec![lane(1, 3), lane(2, 4)]);
        config.chaos_buttons = vec![ChaosButton {
            input: low(5),
            lane: None,
            switch: true,
        }];
        config
    }

    fn state(fake: &Arc<Mutex<FakeState>>) -> MutexGuard<'_, FakeState> {
        fake.lock().unwrap()
    }

    fn connect() -> (Osrp, Arc<Mutex<FakeState>>) {
        let (device, fake) = FakeDevice::new();
        let osrp = start(device, config(), timing()).unwrap();
        (osrp, fake)
    }

    fn next(osrp: &Osrp) -> TrackEvent {
        osrp.connection.events.recv_timeout(WAIT).unwrap()
    }

    fn wait_until(what: &str, mut check: impl FnMut() -> bool) {
        let deadline = Instant::now() + WAIT;
        while !check() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn at_us(us: u64) -> Timestamp {
        // The clock counts the device's microseconds modulo 2^32.
        Timestamp::from_duration(Duration::from_micros(us % (1 << 32)))
    }

    #[test]
    fn sets_up_the_device_for_the_wiring() {
        let (osrp, fake) = connect();
        let fake = state(&fake);
        let configured: Vec<String> = fake
            .received
            .iter()
            .filter_map(|line| line.split_once(' ').map(|(_, rest)| rest.to_owned()))
            .take_while(|words| !words.starts_with("TIME"))
            .collect();
        assert_eq!(
            configured,
            [
                "INFO",
                "HELLO 1",
                "CAPS",
                "PINS",
                "CFG BEGIN",
                "CFG IN 1 pull=up debounce=500",
                "CFG IN 2 pull=up debounce=500",
                "CFG IN 5 pull=up debounce=20000",
                "CFG OUT 3 init=H safe=L",
                "CFG OUT 4 init=H safe=L",
                "CFG LINK 5 3 when=L set=L mode=follow",
                "CFG LINK 5 4 when=L set=L mode=follow",
                "CFG WATCHDOG 2000",
                "CFG END",
            ]
        );
        assert!(!fake.saved);
        assert_eq!(fake.received_starting("START"), ["C16 START from=1"]);
        let info = osrp.controller.info();
        assert_eq!(info.firmware.as_deref(), Some("0.1.0 (fake)"));
        assert_eq!(info.inputs, Some(8));
        assert!(info.features.lane_power && info.features.chaos);
        assert_eq!(info.device_id.as_deref(), Some("F00D"));
        assert_eq!(info.pins.len(), 8);
        assert_eq!(
            info.pins[2],
            PinName {
                number: 3,
                label: "P3".into(),
                input: true,
                output: true,
                pull_up: true,
                pull_down: true,
            }
        );
    }

    fn fake_pins() -> Vec<Pin> {
        (1..=8)
            .map(|id| Pin {
                id,
                label: format!("P{id}"),
                input: true,
                output: true,
                pull_up: true,
                pull_down: true,
            })
            .collect()
    }

    #[test]
    fn a_device_that_keeps_the_configuration_is_not_configured_again() {
        let (device, fake) = FakeDevice::new();
        let checksum = Plan::new(&config(), &fake_pins(), 2_000).unwrap().id();
        state(&fake).cfg = Some((Vec::new(), checksum.clone()));
        let _osrp = start(device, config(), timing()).unwrap();
        assert!(state(&fake).received_starting("CFG").is_empty());
        // A configuration that differs is sent.
        let (device, fake) = FakeDevice::new();
        state(&fake).cfg = Some((Vec::new(), "0000000000000000".into()));
        let _osrp = start(device, config(), timing()).unwrap();
        assert!(!state(&fake).received_starting("CFG").is_empty());
    }

    #[test]
    fn a_device_that_can_store_it_saves_the_configuration() {
        let (device, fake) = FakeDevice::new();
        state(&fake).caps.push("persist".into());
        let _osrp = start(device, config(), timing()).unwrap();
        assert!(state(&fake).saved);
    }

    /// What is logged at warning level while `run` runs on this thread.
    fn warnings<T>(run: impl FnOnce() -> T) -> (T, String) {
        #[derive(Clone, Default)]
        struct Captured(Arc<Mutex<Vec<u8>>>);
        impl io::Write for Captured {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let result = tracing::subscriber::with_default(subscriber, run);
        let text = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        (result, text)
    }

    #[test]
    fn a_device_that_takes_fewer_links_is_set_up_without_them() {
        let (device, fake) = FakeDevice::new();
        let again = fake.clone();
        let reopen: Reopen<FakeDevice> =
            Box::new(move || FakeDevice::connect(&again).map_err(OpenError::Connect));
        state(&fake).max_links = 1;
        let (osrp, logged) =
            warnings(|| start_resuming(device, reopen, config(), timing(), None).unwrap());
        assert!(logged.contains("the 2 links"), "{logged}");
        let configured = state(&fake).received_starting("CFG");
        // The refused link spoiled the collection: begun again without.
        assert_eq!(
            configured
                .iter()
                .filter(|l| l.ends_with("CFG BEGIN"))
                .count(),
            2
        );
        let again: Vec<&String> = configured
            .iter()
            .skip_while(|l| !l.contains("CFG LINK"))
            .skip_while(|l| !l.ends_with("CFG BEGIN"))
            .collect();
        assert!(again.iter().all(|l| !l.contains("CFG LINK")), "{again:?}");
        let mut plan = Plan::new(&config(), &fake_pins(), 2_000).unwrap();
        plan.links.clear();
        assert_eq!(osrp.controller.hello().cfg, Some(plan.id()));
        assert_eq!(
            state(&fake).cfg.as_ref().map(|c| c.1.clone()),
            Some(plan.id())
        );
        assert!(state(&fake).links.is_empty());
        // Chaos still reaches the race, but the device holds no relay.
        wait_until("power on", || state(&fake).outs.len() == 1);
        state(&fake).set_input(5, Level::Low);
        assert!(matches!(
            next(&osrp),
            TrackEvent::ChaosSwitch { on: true, .. }
        ));
        assert!(state(&fake).held.is_empty());
        assert_eq!(outputs_now(&fake), [(3, Level::High), (4, Level::High)]);
        // A break resumes the session: the device's configuration is the
        // one the connector set up, so nothing is configured again.
        state(&fake).cut();
        state(&fake).set_input(2, Level::Low);
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 1, .. }));
        assert_eq!(osrp.controller.resumes(), 1);
        assert_eq!(
            state(&fake).received_starting("CFG").len(),
            configured.len()
        );
    }

    #[test]
    fn a_device_that_takes_just_the_links_gets_them_all() {
        let (device, fake) = FakeDevice::new();
        state(&fake).max_links = 2;
        let (_osrp, logged) = warnings(|| start(device, config(), timing()).unwrap());
        assert_eq!(logged, "");
        assert_eq!(state(&fake).links.len(), 2);
        assert_eq!(state(&fake).received_starting("CFG BEGIN").len(), 1);
    }

    #[test]
    fn a_sensor_going_active_is_a_pass_at_the_device_time() {
        let (osrp, fake) = connect();
        let at = {
            let mut fake = state(&fake);
            fake.set_input(2, Level::Low);
            fake.now
        };
        assert_eq!(
            next(&osrp),
            TrackEvent::Pass {
                lane: 1,
                at: at_us(at)
            }
        );
        state(&fake).set_input(2, Level::High);
        assert!(matches!(next(&osrp), TrackEvent::Leave { lane: 1, .. }));
        wait_until("the acknowledgement", || state(&fake).acked == 2);
    }

    #[test]
    fn missing_events_are_asked_for_again_and_come_in_order() {
        let (osrp, fake) = connect();
        {
            let mut fake = state(&fake);
            fake.skip_events = 1;
            fake.set_input(1, Level::Low);
            fake.set_input(2, Level::Low);
        }
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 0, .. }));
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 1, .. }));
        assert!(state(&fake).received.iter().any(|line| line == "N1"));
        // Each pass once.
        state(&fake).set_input(1, Level::High);
        assert!(matches!(next(&osrp), TrackEvent::Leave { lane: 0, .. }));
    }

    #[test]
    fn a_corrupt_event_is_asked_for_again() {
        let (osrp, fake) = connect();
        {
            let mut fake = state(&fake);
            fake.corrupt_events = 1;
            fake.set_input(1, Level::Low);
        }
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 0, .. }));
        assert!(state(&fake).received.iter().any(|line| line == "N1"));
    }

    #[test]
    fn events_from_before_the_session_are_not_reported() {
        let (device, fake) = FakeDevice::new();
        state(&fake).set_input(1, Level::Low);
        state(&fake).set_input(1, Level::High);
        let osrp = start(device, config(), timing()).unwrap();
        assert_eq!(
            state(&fake).received_starting("START"),
            ["C16 START from=3"]
        );
        state(&fake).set_input(2, Level::Low);
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 1, .. }));
    }

    #[test]
    fn a_chaos_switch_on_at_connecting_is_reported() {
        let (device, fake) = FakeDevice::new();
        state(&fake).set_input(5, Level::Low);
        let osrp = start(device, config(), timing()).unwrap();
        assert!(matches!(
            next(&osrp),
            TrackEvent::ChaosSwitch {
                lane: None,
                on: true,
                ..
            }
        ));
    }

    #[test]
    fn power_and_lights_switch_the_outputs() {
        let (osrp, fake) = connect();
        wait_until("the first outputs", || {
            state(&fake).outs.first() == Some(&vec![(3, Level::High), (4, Level::High)])
        });
        osrp.controller.set_power(&[true, false]);
        wait_until("lane 2 off", || {
            state(&fake).outs.last() == Some(&vec![(3, Level::High), (4, Level::Low)])
        });
        wait_until("confirmed", || {
            osrp.controller.outputs().get(&4) == Some(&Level::Low)
        });
        let io = osrp.controller.io().unwrap();
        assert_eq!(io.outputs[2..4], [true, false]);
        osrp.controller.set_outputs(Some(vec![(4, true)]));
        wait_until("set by hand", || {
            state(&fake).outs.last() == Some(&vec![(3, Level::High), (4, Level::High)])
        });
    }

    /// The fake device with two output-only pins (9, 10) and an input-only
    /// one (11) beside its pins 1–8, which can be both.
    fn device_with_relays() -> (FakeDevice, Arc<Mutex<FakeState>>) {
        let (device, fake) = FakeDevice::new();
        state(&fake).pins.extend([
            (9, "R1".into(), "out".into()),
            (10, "R2".into(), "out".into()),
            (11, "DI1".into(), "in,pullup".into()),
        ]);
        (device, fake)
    }

    fn configured(fake: &Arc<Mutex<FakeState>>) -> (Vec<u8>, Vec<u8>) {
        let fake = state(fake);
        let cfg = &fake.cfg.as_ref().unwrap().0;
        let pins = |kind: &str| {
            cfg.iter()
                .filter_map(|line| {
                    let words: Vec<&str> = line.split_whitespace().collect();
                    (words.first() == Some(&kind)).then(|| words[1].parse().unwrap())
                })
                .collect()
        };
        (pins("IN"), pins("OUT"))
    }

    fn start_with(setup: PinSetup) -> Result<(Osrp, Arc<Mutex<FakeState>>), OpenError> {
        let (device, fake) = device_with_relays();
        let mut config = config();
        config.pin_setup = setup;
        start(device, config, timing()).map(|osrp| (osrp, fake))
    }

    #[test]
    fn every_pin_is_set_up_as_what_it_can_be() {
        let (osrp, fake) = start_with(PinSetup::Every).unwrap();
        // Pins that can be inputs become inputs, pulled up where they can
        // be; the relays outputs; the wiring keeps its own.
        assert_eq!(
            configured(&fake),
            (vec![1, 2, 5, 6, 7, 8, 11], vec![3, 4, 9, 10])
        );
        let setup = osrp.controller.setup();
        assert_eq!(setup[&6], PinMode::Input(Pull::Up));
        assert_eq!(setup[&9], PinMode::Output);
        let first = vec![
            (3, Level::High),
            (4, Level::High),
            (9, Level::Low),
            (10, Level::Low),
        ];
        wait_until("the first outputs", || {
            state(&fake).outs.first() == Some(&first)
        });
        osrp.controller.set_outputs(Some(vec![(10, true)]));
        wait_until("relay 2 on", || {
            state(&fake).outs.last()
                == Some(&vec![
                    (3, Level::High),
                    (4, Level::High),
                    (9, Level::Low),
                    (10, Level::High),
                ])
        });
        wait_until("confirmed", || osrp.controller.io().unwrap().outputs[9]);
        osrp.controller.set_outputs(None);
        wait_until("handed back", || state(&fake).outs.last() == Some(&first));
        // An extra input reports its changes.
        state(&fake).set_input(11, Level::High);
        wait_until("input high", || osrp.controller.io().unwrap().inputs[10]);
        state(&fake).set_input(11, Level::Low);
        wait_until("input low", || !osrp.controller.io().unwrap().inputs[10]);
    }

    #[test]
    fn chosen_pins_are_set_up_as_chosen() {
        let chosen = BTreeMap::from([
            (6, PinMode::Output),
            (7, PinMode::Input(Pull::Down)),
            (9, PinMode::Off),
            // The wiring's own pins stay as it has them.
            (3, PinMode::Input(Pull::None)),
        ]);
        let (osrp, fake) = start_with(PinSetup::Chosen(chosen)).unwrap();
        assert_eq!(configured(&fake), (vec![1, 2, 5, 7], vec![3, 4, 6]));
        assert_eq!(osrp.controller.setup()[&7], PinMode::Input(Pull::Down));
        assert!(!osrp.controller.setup().contains_key(&9));
    }

    #[test]
    fn a_pin_cannot_be_chosen_as_what_it_cannot_be() {
        let refused =
            |number, mode| match start_with(PinSetup::Chosen(BTreeMap::from([(number, mode)]))) {
                Err(OpenError::Pin(pin, problem)) => Some((pin, problem)),
                _ => None,
            };
        assert_eq!(
            refused(9, PinMode::Input(Pull::None)),
            Some((9, PinProblem::NotInput))
        );
        assert_eq!(
            refused(11, PinMode::Output),
            Some((11, PinProblem::NotOutput))
        );
        assert_eq!(
            refused(11, PinMode::Input(Pull::Down)),
            Some((11, PinProblem::NoPull))
        );
        assert_eq!(
            refused(40, PinMode::Output),
            Some((40, PinProblem::NoSuchPin))
        );
    }

    #[test]
    fn only_the_wiring_is_set_up_for_a_race() {
        let (_osrp, fake) = start_with(PinSetup::Wiring).unwrap();
        assert_eq!(configured(&fake), (vec![1, 2, 5], vec![3, 4]));
    }

    fn button_config() -> WiringConfig {
        let mut config = config();
        config.chaos_buttons[0].switch = false;
        config
    }

    fn outputs_now(fake: &Arc<Mutex<FakeState>>) -> Vec<(u8, Level)> {
        state(fake).outputs.iter().map(|(&p, &l)| (p, l)).collect()
    }

    #[test]
    fn a_chaos_button_cuts_the_power_in_the_device_until_the_race_resumes() {
        let (device, fake) = FakeDevice::new();
        let osrp = start(device, button_config(), timing()).unwrap();
        assert!(
            state(&fake)
                .received_starting("CFG LINK")
                .iter()
                .all(|line| line.ends_with("mode=latch"))
        );
        wait_until("power on", || state(&fake).outs.len() == 1);
        state(&fake).set_input(5, Level::Low);
        assert_eq!(outputs_now(&fake), [(3, Level::Low), (4, Level::Low)]);
        assert!(matches!(next(&osrp), TrackEvent::Chaos { lane: None, .. }));
        // The race pauses: power off. A stale "on" cannot undo the hold.
        osrp.controller.set_power(&[false, false]);
        wait_until("power off asked", || state(&fake).outs.len() == 2);
        state(&fake).set_input(5, Level::High);
        thread::sleep(Duration::from_millis(150));
        assert_eq!(state(&fake).held.len(), 2, "held until the race resumes");
        // Resuming releases the hold and the power comes back.
        osrp.controller.set_power(&[true, true]);
        wait_until("released", || {
            outputs_now(&fake) == [(3, Level::High), (4, Level::High)]
        });
        assert!(state(&fake).held.is_empty());
        assert!(!state(&fake).received_starting("RELEASE").is_empty());
    }

    #[test]
    fn a_hold_the_race_ignores_ends_after_a_while() {
        let (device, fake) = FakeDevice::new();
        let osrp = start(device, button_config(), timing()).unwrap();
        wait_until("power on", || state(&fake).outs.len() == 1);
        state(&fake).set_input(5, Level::Low);
        state(&fake).set_input(5, Level::High);
        assert!(matches!(next(&osrp), TrackEvent::Chaos { .. }));
        // Nobody switches the power off: released after `release_after`.
        wait_until("released", || {
            outputs_now(&fake) == [(3, Level::High), (4, Level::High)]
        });
        wait_until("confirmed", || {
            osrp.controller.outputs().get(&3) == Some(&Level::High)
        });
    }

    #[test]
    fn a_chaos_switch_holds_the_power_while_it_is_on() {
        let (osrp, fake) = connect();
        wait_until("power on", || state(&fake).outs.len() == 1);
        state(&fake).set_input(5, Level::Low);
        assert!(matches!(
            next(&osrp),
            TrackEvent::ChaosSwitch { on: true, .. }
        ));
        assert_eq!(outputs_now(&fake), [(3, Level::Low), (4, Level::Low)]);
        state(&fake).set_input(5, Level::High);
        assert!(matches!(
            next(&osrp),
            TrackEvent::ChaosSwitch { on: false, .. }
        ));
        assert_eq!(outputs_now(&fake), [(3, Level::High), (4, Level::High)]);
        assert!(state(&fake).received_starting("RELEASE").is_empty());
    }

    #[test]
    fn the_clock_follows_the_ticks_and_never_goes_back() {
        let (osrp, fake) = connect();
        let before = osrp.controller.now();
        wait_until("a later tick", || osrp.controller.now() > before);
        let mut last = osrp.controller.now();
        for _ in 0..20 {
            let now = osrp.controller.now();
            assert!(now >= last);
            last = now;
            thread::sleep(Duration::from_millis(2));
        }
        let device_now = state(&fake).now;
        assert!(last <= at_us(device_now));
    }

    /// The answer to a `PING` that has `sample`'s device time, which must
    /// lie between when it was sent and when its answer arrived.
    fn assert_answered_within(fake: &Arc<Mutex<FakeState>>, sample: ClockSample) {
        assert!(sample.sent <= sample.received);
        let answered = state(fake)
            .clock_answers
            .iter()
            .find(|(_, time)| at_us(*time) == sample.device)
            .copied()
            .expect("a PING answered with the sample's time");
        assert!(sample.sent <= answered.0 && answered.0 <= sample.received);
    }

    #[test]
    fn a_ping_every_second_gives_clock_samples_even_while_acks_flow() {
        let (device, fake) = FakeDevice::new();
        let timing = Timing {
            // No keepalive: every PING is one for a clock sample.
            keepalive: Duration::from_secs(10),
            ..timing()
        };
        let osrp = start(device, config(), timing).unwrap();
        // `TIME` was answered while setting up.
        let before = state(&fake).clock_answers.len();
        let started = Instant::now();
        let mut level = Level::Low;
        // Passes and leaves all the time, so acknowledgements flow.
        while state(&fake).clock_answers.len() < before + 2 {
            assert!(
                started.elapsed() < Duration::from_millis(1_800),
                "a PING at least once a second"
            );
            state(&fake).set_input(1, level);
            level = if level == Level::Low {
                Level::High
            } else {
                Level::Low
            };
            thread::sleep(Duration::from_millis(10));
        }
        let acks = state(&fake)
            .received
            .iter()
            .filter(|line| line.starts_with('A'))
            .count();
        // Far fewer than the changes: a busy machine sleeps longer than asked.
        assert!(acks > 5, "{acks} acknowledgements");
        while osrp.connection.events.try_recv().is_ok() {}
        let sample = osrp.controller.clock_sample().expect("a clock sample");
        assert_answered_within(&fake, sample);
        assert_eq!(osrp.controller.clock_sample(), None, "taken");
    }

    #[test]
    fn a_ping_sent_again_gives_no_clock_sample() {
        let (device, fake) = FakeDevice::new();
        state(&fake).mute.push("PING".into());
        let timing = Timing {
            response_timeout: Duration::from_millis(200),
            keepalive: Duration::from_secs(10),
            clock_sample: Duration::from_millis(600),
            ..timing()
        };
        let osrp = start(device, config(), timing).unwrap();
        // `TIME` was answered while setting up.
        let before = state(&fake).clock_answers.len();
        wait_until("a PING", || {
            !state(&fake).received_starting("PING").is_empty()
        });
        state(&fake).mute.clear();
        wait_until("a PING answered", || {
            state(&fake).clock_answers.len() > before
        });
        thread::sleep(Duration::from_millis(50));
        assert_eq!(state(&fake).received_starting("PING").len(), 2);
        assert_eq!(osrp.controller.clock_sample(), None);
        // The next one, sent once, does.
        wait_until("a second PING answered", || {
            state(&fake).clock_answers.len() > before + 1
        });
        wait_until("a clock sample", || {
            osrp.controller
                .clock_sample()
                .inspect(|sample| assert_answered_within(&fake, *sample))
                .is_some()
        });
    }

    #[test]
    fn keeps_the_connection_alive_and_ends_when_the_device_falls_silent() {
        let (osrp, fake) = connect();
        wait_until("a ping", || {
            !state(&fake).received_starting("PING").is_empty()
        });
        state(&fake).silent = true;
        assert!(
            osrp.connection
                .events
                .recv_timeout(WAIT)
                .is_err_and(|e| e == mpsc::RecvTimeoutError::Disconnected)
        );
        assert!(osrp.controller.ended().is_some());
    }

    #[test]
    fn says_bye_when_closed() {
        let (osrp, fake) = connect();
        drop(osrp);
        wait_until("bye", || !state(&fake).received_starting("BYE").is_empty());
    }

    #[test]
    fn waits_for_a_device_that_is_starting() {
        let (device, fake) = FakeDevice::new();
        state(&fake).ignore_hellos = 2;
        assert!(start(device, config(), timing()).is_ok());
    }

    #[test]
    fn a_device_refused_after_its_greeting_is_left_free_with_bye() {
        let (device, fake) = FakeDevice::new();
        // The wiring names a pin the device does not have.
        state(&fake).pins.retain(|(pin, ..)| *pin != 1);
        assert!(matches!(
            start(device, config(), timing()),
            Err(OpenError::Pin(1, PinProblem::NoSuchPin))
        ));
        assert_eq!(state(&fake).received_starting("BYE").len(), 1);
        // Free: the next try is not refused as held.
        state(&fake)
            .pins
            .push((1, "P1".into(), "in,out,pullup,pulldown".into()));
        let again = FakeDevice::connect(&fake).unwrap();
        assert!(start(again, config(), timing()).is_ok());
        // Without the capability io, as a manage session would not mind.
        let (device, fake) = FakeDevice::new();
        state(&fake).caps.clear();
        assert!(matches!(
            start(device, config(), timing()),
            Err(OpenError::Missing("io"))
        ));
        assert_eq!(state(&fake).received_starting("BYE").len(), 1);
    }

    #[test]
    fn refuses_devices_that_do_not_fit() {
        let (device, fake) = FakeDevice::new();
        state(&fake).silent = true;
        assert!(matches!(
            start(device, config(), timing()),
            Err(OpenError::NoAnswer)
        ));

        let (device, fake) = FakeDevice::new();
        state(&fake).proto = "2.0".into();
        assert!(matches!(
            start(device, config(), timing()),
            Err(OpenError::Incompatible(_))
        ));

        let (device, fake) = FakeDevice::new();
        state(&fake).caps.clear();
        assert!(matches!(
            start(device, config(), timing()),
            Err(OpenError::Missing("io"))
        ));

        let (device, fake) = FakeDevice::new();
        state(&fake).pins.retain(|(pin, ..)| *pin != 4);
        assert!(matches!(
            start(device, config(), timing()),
            Err(OpenError::Pin(4, PinProblem::NoSuchPin))
        ));

        let (device, fake) = FakeDevice::new();
        state(&fake).pins[2].2 = "in".into();
        assert!(matches!(
            start(device, config(), timing()),
            Err(OpenError::Pin(3, PinProblem::NotOutput))
        ));

        let (device, fake) = FakeDevice::new();
        state(&fake).pins[0].2 = "out".into();
        assert!(matches!(
            start(device, config(), timing()),
            Err(OpenError::Pin(1, PinProblem::NotInput))
        ));

        let mut twice = config();
        twice.lanes[0].power = Some(Output {
            number: 2,
            on: Level::High,
        });
        let (device, _) = FakeDevice::new();
        assert!(matches!(
            start(device, twice, timing()),
            Err(OpenError::Pin(2, PinProblem::Twice))
        ));
    }

    #[test]
    fn the_watchdog_time_is_the_one_asked_for() {
        let (device, fake) = FakeDevice::new();
        let timing = Timing {
            watchdog: Duration::from_millis(4_500),
            ..timing()
        };
        let _osrp = start(device, config(), timing).unwrap();
        assert_eq!(
            state(&fake).received_starting("CFG WATCHDOG"),
            ["C13 CFG WATCHDOG 4500"]
        );
    }

    #[test]
    fn a_power_cut_by_the_watchdog_comes_in_order_with_the_passes() {
        let (osrp, fake) = connect_resuming();
        wait_until("power on", || state(&fake).outs.len() == 1);
        let (before, cut, after) = {
            let mut fake = state(&fake);
            fake.cut();
            fake.set_input(1, Level::Low);
            let before = fake.now;
            fake.go_safe();
            let cut = fake.now;
            fake.set_input(2, Level::Low);
            (before, cut, fake.now)
        };
        assert_eq!(
            next(&osrp),
            TrackEvent::Pass {
                lane: 0,
                at: at_us(before)
            }
        );
        assert_eq!(next(&osrp), TrackEvent::PowerCut { at: at_us(cut) });
        assert_eq!(
            next(&osrp),
            TrackEvent::Pass {
                lane: 1,
                at: at_us(after)
            }
        );
        // Power back on once the race wants it.
        wait_until("power on again", || {
            outputs_now(&fake) == [(3, Level::High), (4, Level::High)]
        });
    }

    /// A device whose connection can break and be made again.
    fn connect_resuming() -> (Osrp, Arc<Mutex<FakeState>>) {
        let (device, fake) = FakeDevice::new();
        let again = fake.clone();
        let reopen: Reopen<FakeDevice> =
            Box::new(move || FakeDevice::connect(&again).map_err(OpenError::Connect));
        let osrp = start_resuming(device, reopen, config(), timing(), None).unwrap();
        (osrp, fake)
    }

    fn ended(osrp: &Osrp) -> bool {
        loop {
            match osrp.connection.events.recv_timeout(WAIT) {
                Ok(_) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return true,
                Err(mpsc::RecvTimeoutError::Timeout) => return false,
            }
        }
    }

    #[test]
    fn a_short_break_goes_on_where_it_stopped() {
        let (osrp, fake) = connect_resuming();
        wait_until("power on", || state(&fake).outs.len() == 1);
        state(&fake).set_input(1, Level::Low);
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 0, .. }));
        wait_until("the acknowledgement", || state(&fake).acked == 1);
        // The cable is pulled; meanwhile a car passes on lane 2.
        let at = {
            let mut fake = state(&fake);
            fake.cut();
            fake.refuse_connections = 2;
            fake.set_input(2, Level::Low);
            fake.now
        };
        assert_eq!(
            next(&osrp),
            TrackEvent::Pass {
                lane: 1,
                at: at_us(at)
            }
        );
        let fake_now = state(&fake);
        assert_eq!(
            fake_now.received_starting("START"),
            ["C16 START from=1", "C3 START from=2"]
        );
        assert!(
            fake_now.received_starting("CFG").len() == 10,
            "not configured again"
        );
        drop(fake_now);
        // The outputs are set again, and nothing ended.
        wait_until("power on again", || state(&fake).outs.len() == 2);
        assert!(osrp.controller.ended().is_none());
        assert_eq!(osrp.controller.resumes(), 1);
        state(&fake).set_input(1, Level::High);
        assert!(matches!(next(&osrp), TrackEvent::Leave { lane: 0, .. }));
    }

    #[test]
    fn a_break_resumes_the_session_without_the_safe_state() {
        let (osrp, fake) = connect_resuming();
        wait_until("power on", || state(&fake).outs.len() == 1);
        let session = osrp.controller.hello().session;
        {
            let mut fake = state(&fake);
            fake.cut();
            fake.set_input(2, Level::Low);
        }
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 1, .. }));
        let fake_now = state(&fake);
        assert_eq!(
            fake_now
                .received_starting("HELLO")
                .last()
                .map(String::as_str),
            Some(format!("C2 HELLO 1 resume={session}").as_str())
        );
        // INFO came first on the new connection, the device stayed as it
        // was, and its new session id is kept for the next break.
        assert_eq!(fake_now.received_starting("INFO").len(), 2);
        assert!(!fake_now.safe);
        drop(fake_now);
        assert_ne!(osrp.controller.hello().session, session);
        assert!(osrp.controller.ended().is_none());
    }

    #[test]
    fn a_session_another_host_took_over_ends_the_connection() {
        let (osrp, fake) = connect_resuming();
        wait_until("power on", || state(&fake).outs.len() == 1);
        {
            let mut fake = state(&fake);
            fake.cut();
            // Another host greeted the device meanwhile.
            fake.session = Some("0123456789ABCDEF".into());
        }
        assert!(ended(&osrp));
        let why = osrp.controller.ended().unwrap().to_string();
        assert!(why.contains("no longer has the session"), "{why}");
        // Only the resume was tried: nobody was greeted anew.
        assert_eq!(state(&fake).received_starting("HELLO").len(), 2);
    }

    #[test]
    fn a_device_another_host_holds_is_not_greeted() {
        let (device, fake) = FakeDevice::new();
        state(&fake).held_elsewhere = true;
        let result = start(device, config(), timing());
        assert!(matches!(result, Err(OpenError::Held)), "{:?}", result.err());
        let fake = state(&fake);
        assert_eq!(fake.received_starting("INFO").len(), 1);
        assert!(fake.received_starting("HELLO").is_empty());
    }

    #[test]
    fn a_session_lost_without_bye_holds_the_device_until_it_expires() {
        let (device, fake) = FakeDevice::new();
        let osrp = start(device, config(), timing()).unwrap();
        // The host goes away without BYE (e.g. it crashed).
        state(&fake).expire_after = Duration::from_millis(300);
        state(&fake).cut();
        drop(osrp);
        let again = FakeDevice::connect(&fake).unwrap();
        let refused = start(again, config(), timing());
        assert!(
            matches!(refused, Err(OpenError::Held)),
            "{:?}",
            refused.err()
        );
        // INFO keeps nothing alive: 60 s (here 300 ms) after the last
        // line that counts the session is over.
        std::thread::sleep(Duration::from_millis(400));
        let again = FakeDevice::connect(&fake).unwrap();
        assert!(start(again, config(), timing()).is_ok());
    }

    /// Opens `fake` again, going on with `session` if given.
    fn reopen_with(fake: &Arc<Mutex<FakeState>>, session: Option<&str>) -> Result<Osrp, OpenError> {
        let prior = session.map(|session| PriorSession {
            uid: "F00D".into(),
            session: session.into(),
        });
        let again = fake.clone();
        let reopen: Reopen<FakeDevice> =
            Box::new(move || FakeDevice::connect(&again).map_err(OpenError::Connect));
        let stream = FakeDevice::connect(fake).map_err(OpenError::Connect)?;
        start_resuming_session(stream, reopen, config(), timing(), None, prior.as_ref())
    }

    #[test]
    fn a_host_that_restarted_goes_on_with_the_session_it_kept() {
        let (device, fake) = FakeDevice::new();
        let first = start(device, config(), timing()).unwrap();
        let session = first.controller.session().unwrap();
        // The host goes away without BYE, e.g. it crashed.
        state(&fake).cut();
        drop(first);
        let again = reopen_with(&fake, Some(&session)).unwrap();
        assert_eq!(
            state(&fake)
                .received_starting(&format!("HELLO 1 resume={session}"))
                .len(),
            1
        );
        let now = again.controller.session().unwrap();
        assert_ne!(now, session, "a resume gives a new id");
        // Left with BYE: nothing to go on with.
        again.controller.close();
        wait_until("BYE", || again.controller.ended().is_some());
        assert_eq!(again.controller.session(), None);
        // A stale id: the session begins anew.
        let fresh = reopen_with(&fake, Some(&session)).unwrap();
        assert!(fresh.controller.session().is_some());
        let fake_now = state(&fake);
        assert_eq!(fake_now.received_starting("HELLO 1").len(), 4);
        drop(fake_now);
        // A session kept with another device is not tried.
        fresh.controller.close();
        wait_until("BYE", || fresh.controller.ended().is_some());
        let other = PriorSession {
            uid: "BEEF".into(),
            session: before_id(&fake),
        };
        let stream = FakeDevice::connect(&fake).unwrap();
        start_session(stream, config(), timing(), None, Some(&other)).unwrap();
        assert_eq!(state(&fake).received_starting("HELLO 1 resume").len(), 2);
    }

    fn before_id(fake: &Arc<Mutex<FakeState>>) -> String {
        state(fake)
            .session
            .clone()
            .unwrap_or_else(|| "5E55000000000001".into())
    }

    #[test]
    fn a_resume_cut_short_keeps_its_new_id_and_no_bye() {
        let (device, fake) = FakeDevice::new();
        let first = start(device, config(), timing()).unwrap();
        let before = first.controller.session().unwrap();
        state(&fake).cut();
        drop(first);
        // The resume is accepted, then the device falls silent.
        state(&fake).mute.push("CAPS".into());
        let prior = PriorSession {
            uid: "F00D".into(),
            session: before,
        };
        let stream = FakeDevice::connect(&fake).unwrap();
        let cut = start_session(stream, config(), timing(), None, Some(&prior));
        let Err(OpenError::Unfinished { session, error }) = cut else {
            panic!("{:?}", cut.err());
        };
        assert!(matches!(*error, OpenError::NoAnswer));
        let fake = state(&fake);
        assert_eq!(Some(session.session), fake.session, "the new id, kept");
        assert!(fake.received_starting("BYE").is_empty());
    }

    #[test]
    fn info_asked_often_keeps_no_ping_back() {
        let (device, fake) = FakeDevice::new();
        let osrp = start(device, config(), Timing::default()).unwrap();
        let pings = |fake: &Arc<Mutex<FakeState>>| state(fake).received_starting("PING").len();
        let before = pings(&fake);
        let until = Instant::now() + Duration::from_millis(1_600);
        while Instant::now() < until {
            osrp.controller
                .request(Command::Info, Duration::from_secs(1))
                .unwrap();
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(
            pings(&fake) - before >= 2,
            "PING kept the session meanwhile"
        );
    }

    #[test]
    fn bye_whose_answer_is_lost_is_confirmed_with_info() {
        let (device, fake) = FakeDevice::new();
        let osrp = manage(device, timing(), None, None).unwrap();
        state(&fake).mute.push("BYE".into());
        osrp.controller.close();
        wait_until("the session ends", || osrp.controller.ended().is_some());
        wait_until("INFO after BYE", || {
            let fake = state(&fake);
            let words: Vec<&str> = fake.received.iter().map(|line| words_of(line)).collect();
            words.ends_with(&["BYE", "INFO"])
        });
        // BYE went out once: sent again it would be dropped unanswered.
        assert_eq!(state(&fake).received_starting("BYE").len(), 1);
        // Not confirmed (INFO says held=1): the id stays, to go on with.
        assert!(osrp.controller.session().is_some());
    }

    #[test]
    fn a_session_to_manage_a_device_leaves_its_configuration_and_outputs() {
        let (device, fake) = FakeDevice::new();
        with_settings(&fake);
        state(&fake).caps.retain(|cap| cap != "io");
        let osrp = manage(device, timing(), None, None).unwrap();
        let settings = osrp.controller.settings().unwrap();
        assert_eq!(settings.len(), 3);
        osrp.controller
            .change_settings(&[("brightness".into(), "80".into())], None)
            .unwrap();
        // Kept alive, never configured, started or switched.
        std::thread::sleep(Duration::from_millis(200));
        assert!(osrp.controller.ended().is_none());
        let fake = state(&fake);
        assert!(fake.received_starting("CFG").is_empty());
        assert!(fake.received_starting("START").is_empty());
        assert!(fake.received_starting("OUT").is_empty());
        assert!(fake.safe);
        drop(fake);
        // Held by another host: never greeted.
        let (device, fake) = FakeDevice::new();
        state(&fake).held_elsewhere = true;
        assert!(matches!(
            manage(device, timing(), None, None),
            Err(OpenError::Held)
        ));
        assert!(state(&fake).received_starting("HELLO").is_empty());
    }

    #[test]
    fn another_device_than_the_one_asked_for_is_not_greeted() {
        let (device, fake) = FakeDevice::new();
        let result = start_expecting(device, config(), timing(), Some("BEEF"));
        assert!(matches!(result, Err(OpenError::WrongDevice { .. })));
        assert!(state(&fake).received_starting("HELLO").is_empty());
    }

    #[test]
    fn the_outputs_are_set_again_after_the_safe_state() {
        let (osrp, fake) = connect();
        wait_until("power on", || state(&fake).outs.len() == 1);
        state(&fake).go_safe();
        assert!(matches!(next(&osrp), TrackEvent::PowerCut { .. }));
        assert!(osrp.controller.safe());
        // The race goes on as it was (nothing runs): the outputs come back.
        wait_until("power on again", || state(&fake).outs.len() == 2);
        assert_eq!(outputs_now(&fake), [(3, Level::High), (4, Level::High)]);
        wait_until("the safe state ended", || !osrp.controller.safe());
    }

    #[test]
    fn an_event_without_a_checksum_is_dropped_and_asked_for() {
        let (osrp, fake) = connect();
        wait_until("power on", || state(&fake).outs.len() == 1);
        {
            let mut fake = state(&fake);
            fake.unsigned_events = 1;
            fake.set_input(1, Level::Low);
        }
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 0, .. }));
        assert!(state(&fake).received.iter().any(|line| line == "N1"));
    }

    #[test]
    fn commands_go_to_the_device_through_the_controller() {
        let (osrp, _fake) = connect();
        let answer = osrp.controller.request(Command::Info, WAIT).unwrap();
        assert!(answer.fields.iter().any(|f| f == "uid=F00D"));
        let refused = osrp
            .controller
            .request(Command::SetEnd { proof: None }, WAIT);
        assert_eq!(
            refused,
            Err(RequestError::Refused("not_configured".into(), None))
        );
        drop(osrp.connection);
        drop(osrp.inputs);
    }

    fn with_settings(fake: &Arc<Mutex<FakeState>>) {
        let mut fake = state(fake);
        fake.caps.push("settings".into());
        fake.settings = [
            r#"SETTING radios set values=wifi,ble value=wifi,ble auth=1 restart=1 group="Radio" label="Radios""#,
            r#"SETTING wifi_password secret max=63 empty=1 restart=1 group="Radio" label="Wi-Fi password""#,
            r#"SETTING brightness int min=0 max=100 step=10 unit=% value=60 label="LED brightness""#,
        ]
        .iter()
        .map(|text| Line::parse(&format!("R1 {text}")).unwrap().fields)
        .collect();
    }

    #[test]
    fn settings_are_read_and_changed_together() {
        let (device, fake) = FakeDevice::new();
        with_settings(&fake);
        let osrp = start(device, config(), timing()).unwrap();
        let settings = osrp.controller.settings().unwrap();
        assert_eq!(
            settings.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(),
            ["radios", "wifi_password", "brightness"]
        );
        assert_eq!(settings[2].value.as_deref(), Some("60"));
        let restart = osrp
            .controller
            .change_settings(&[("brightness".into(), "80".into())], None)
            .unwrap();
        assert!(!restart);
        assert_eq!(
            osrp.controller.settings().unwrap()[2].value.as_deref(),
            Some("80")
        );
        let sets: Vec<String> = state(&fake)
            .received
            .iter()
            .filter_map(|line| line.split_once(' ').map(|(_, words)| words.to_owned()))
            .filter(|words| words.starts_with("SET "))
            .collect();
        assert_eq!(sets, ["SET BEGIN", "SET brightness=80", "SET END"]);
    }

    #[test]
    fn protected_settings_secrets_and_bad_values_are_not_sent() {
        let (device, fake) = FakeDevice::new();
        with_settings(&fake);
        let osrp = start(device, config(), timing()).unwrap();
        let change = |key: &str, value: &str| {
            osrp.controller
                .change_settings(&[(key.into(), value.into())], None)
        };
        assert_eq!(
            change("radios", "ble"),
            Err(SettingsError::Protected("radios".into()))
        );
        // The transport is not known to be serial or Bluetooth LE.
        assert_eq!(
            change("wifi_password", "secret"),
            Err(SettingsError::InsecureLink("wifi_password".into()))
        );
        assert_eq!(
            change("brightness", "85"),
            Err(SettingsError::Value(
                "brightness".into(),
                ValueError::BadValue
            ))
        );
        assert_eq!(
            change("volume", "3"),
            Err(SettingsError::NoSuchSetting("volume".into()))
        );
        assert!(state(&fake).received_starting("SET ").is_empty());
        // Over a serial link a secret goes, and waits for a restart.
        osrp.controller.set_transport(Transport::Serial);
        assert_eq!(change("wifi_password", "secret"), Ok(true));
        let settings = osrp.controller.settings().unwrap();
        assert_eq!(settings[1].empty, Some(false));
        assert!(settings[1].pending);
    }

    #[test]
    fn a_device_without_settings_says_so() {
        let (osrp, _fake) = connect();
        assert_eq!(osrp.controller.settings(), Err(SettingsError::Unsupported));
        assert_eq!(
            osrp.controller.restart(None),
            Err(SettingsError::Unsupported)
        );
    }

    #[test]
    fn a_setting_changed_at_the_device_is_counted() {
        let (device, fake) = FakeDevice::new();
        with_settings(&fake);
        let osrp = start(device, config(), timing()).unwrap();
        state(&fake).push_event(vec!["SETTING".into(), "brightness".into(), "5".into()]);
        wait_until("the event", || osrp.controller.settings_changed() == 1);
        assert!(osrp.controller.ended().is_none());
    }

    #[test]
    fn the_device_says_whether_it_has_a_key() {
        // Without proofs at all, there is nothing to ask.
        let (osrp, _fake) = connect();
        assert_eq!(osrp.controller.has_key(None), Ok(None));
        let (device, fake) = FakeDevice::new();
        state(&fake).caps.push("update".into());
        let osrp = start(device, config(), timing()).unwrap();
        assert_eq!(osrp.controller.has_key(None), Ok(Some(false)));
        state(&fake).key = Some(Key::from_hex(&"ab".repeat(32)).unwrap());
        assert_eq!(osrp.controller.has_key(None), Ok(Some(true)));
    }

    #[test]
    fn a_device_is_named_and_says_so() {
        let (device, fake) = FakeDevice::new();
        state(&fake).caps.push("persist".into());
        let osrp = start(device, config(), timing()).unwrap();
        osrp.controller.set_name("Basement Track", None).unwrap();
        assert_eq!(state(&fake).device_name, "Basement Track");
        assert_eq!(osrp.controller.hello().name, "Basement Track");
        // A name it would not take never goes out.
        for name in ["a\"b", "a\\b", "a\nb", &"x".repeat(33)] {
            assert_eq!(
                osrp.controller.set_name(name, None),
                Err(SettingsError::InvalidName)
            );
        }
        assert_eq!(state(&fake).device_name, "Basement Track");
        osrp.controller.set_name("", None).unwrap();
        assert_eq!(osrp.controller.hello().name, "");
    }

    #[test]
    fn a_device_that_stores_nothing_takes_no_name() {
        let (osrp, _fake) = connect();
        assert_eq!(
            osrp.controller.set_name("Bahn", None),
            Err(SettingsError::Missing("persist"))
        );
    }

    #[test]
    fn a_restart_ends_the_session() {
        let (device, fake) = FakeDevice::new();
        with_settings(&fake);
        let again = fake.clone();
        let reopen: Reopen<FakeDevice> =
            Box::new(move || FakeDevice::connect(&again).map_err(OpenError::Connect));
        let osrp = start_resuming(device, reopen, config(), timing(), None).unwrap();
        osrp.controller.restart(None).unwrap();
        assert!(ended(&osrp));
        let why = osrp.controller.ended().unwrap().to_string();
        assert!(why.contains("restarted"), "{why}");
        assert_eq!(
            osrp.controller.restart(None),
            Err(SettingsError::Request(RequestError::Closed))
        );
    }

    #[test]
    fn a_device_falling_silent_for_a_moment_goes_on_too() {
        let (osrp, fake) = connect_resuming();
        state(&fake).silent = true;
        thread::sleep(timing().silence + Duration::from_millis(100));
        state(&fake).set_input(2, Level::Low);
        state(&fake).silent = false;
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 1, .. }));
        assert!(osrp.controller.ended().is_none());
    }

    #[test]
    fn a_device_that_restarted_ends_the_connection() {
        let (osrp, fake) = connect_resuming();
        state(&fake).crash();
        assert!(ended(&osrp));
        let why = osrp.controller.ended().unwrap().to_string();
        assert!(why.contains("restarted"), "{why}");
        // Greeted as a new host would, then left free with BYE.
        let fake = state(&fake);
        let words: Vec<&str> = fake.received.iter().map(|line| words_of(line)).collect();
        let tail = &words[words.len() - 3..];
        assert_eq!(tail, ["INFO", "HELLO 1", "BYE"]);
    }

    #[test]
    fn events_lost_in_a_break_end_the_connection() {
        let (osrp, fake) = connect_resuming();
        {
            let mut fake = state(&fake);
            fake.cut();
            fake.set_input(2, Level::Low);
            fake.set_input(2, Level::High);
            fake.forgotten = 1;
        }
        assert!(ended(&osrp));
        let why = osrp.controller.ended().unwrap().to_string();
        assert!(why.contains("lost 1"), "{why}");
    }

    #[test]
    fn a_break_that_lasts_too_long_ends_the_connection() {
        let (osrp, fake) = connect_resuming();
        {
            let mut fake = state(&fake);
            fake.cut();
            fake.refuse_connections = usize::MAX;
        }
        let broke = Instant::now();
        assert!(ended(&osrp));
        assert!(broke.elapsed() >= timing().resume_within);
    }

    #[test]
    fn without_a_way_to_reopen_a_break_ends_the_connection() {
        let (osrp, fake) = connect();
        state(&fake).cut();
        assert!(ended(&osrp));
    }

    #[test]
    fn events_the_device_lost_end_the_connection() {
        let (osrp, fake) = connect_resuming();
        state(&fake).push_event(vec!["LOST".into(), "3".into(), "1000".into()]);
        assert!(ended(&osrp));
        // Left with BYE, so the outputs go safe at once.
        assert_eq!(state(&fake).received_starting("BYE").len(), 1);
        let why = osrp.controller.ended().unwrap().to_string();
        assert!(why.contains("lost 3"), "{why}");
        assert!(
            state(&fake).received_starting("HELLO").len() == 1,
            "no attempt to go on"
        );
    }

    #[test]
    fn the_id_is_that_of_the_canonical_form_of_the_configuration() {
        let plan = Plan::new(&config(), &fake_pins(), 2_000).unwrap();
        let text = "IN 1 pull=up debounce=500\nIN 2 pull=up debounce=500\nIN 5 pull=up debounce=20000\nOUT 3 init=H safe=L\nOUT 4 init=H safe=L\nLINK 5 3 when=L set=L mode=follow\nLINK 5 4 when=L set=L mode=follow\n";
        assert_eq!(plan.id(), crate::cfg::id_of(text));
        let longer = Plan::new(&config(), &fake_pins(), 3_000).unwrap();
        assert_eq!(
            longer.id(),
            crate::cfg::id_of(&format!("{text}WATCHDOG 3000\n"))
        );
    }

    #[test]
    fn a_lane_without_a_sensor_and_several_start_lights_are_configured() {
        let high = |number| Output {
            number,
            on: Level::High,
        };
        let mut config = config();
        config.lanes[1].sensor = None;
        config.start_lights = vec![
            StartLightOutputs {
                red: vec![high(6)],
                ..StartLightOutputs::default()
            },
            StartLightOutputs {
                green: Some(high(7)),
                ..StartLightOutputs::default()
            },
        ];
        let plan = Plan::new(&config, &fake_pins(), 2_000).unwrap();
        let text = "IN 1 pull=up debounce=500\nIN 5 pull=up debounce=20000\nOUT 3 init=H safe=L\nOUT 4 init=H safe=L\nOUT 6\nOUT 7\nLINK 5 3 when=L set=L mode=follow\nLINK 5 4 when=L set=L mode=follow\n";
        assert_eq!(plan.id(), crate::cfg::id_of(text));
    }

    #[test]
    fn links_set_their_outputs_safe_level_once_per_output() {
        // Two lanes on one relay, active low: its safe level is high.
        let mut config = config();
        for lane in &mut config.lanes {
            lane.power = Some(Output {
                number: 3,
                on: Level::Low,
            });
        }
        let plan = Plan::new(&config, &fake_pins(), 2_000).unwrap();
        assert_eq!(plan.outputs[&3], (Level::Low, Level::High));
        assert_eq!(
            plan.links,
            [Command::CfgLink {
                input: 5,
                output: 3,
                when: Level::Low,
                set: Level::High,
                latch: false,
            }]
        );
    }

    /// The words of a received line after its kind and number.
    fn words_of(line: &str) -> &str {
        line.split_once(' ').map_or(line, |(_, words)| words)
    }

    #[test]
    fn a_session_found_unusable_after_resuming_is_left_with_bye() {
        let (osrp, fake) = connect_resuming();
        {
            let mut fake = state(&fake);
            fake.cut();
            fake.set_input(2, Level::Low);
            fake.set_input(2, Level::High);
            fake.forgotten = 1;
        }
        assert!(ended(&osrp));
        let fake = state(&fake);
        let words: Vec<&str> = fake.received.iter().map(|line| words_of(line)).collect();
        assert_eq!(words.last(), Some(&"BYE"), "{words:?}");
        assert!(fake.safe);
    }

    #[test]
    fn after_resuming_the_outputs_wait_for_every_event_up_to_last() {
        let (osrp, fake) = connect_resuming();
        wait_until("power on", || state(&fake).outs.len() == 1);
        {
            let mut fake = state(&fake);
            fake.cut();
            for level in [Level::Low, Level::High, Level::Low] {
                fake.set_input(2, level);
            }
            // The first is lost on the way: it comes only when asked for.
            fake.skip_events = 1;
        }
        wait_until("power on again", || state(&fake).outs.len() == 2);
        let fake = state(&fake);
        let last = fake.last();
        let words: Vec<&str> = fake.received.iter().map(|line| words_of(line)).collect();
        let resumed = words.iter().rposition(|w| w.starts_with("START")).unwrap();
        let out = resumed
            + words[resumed..]
                .iter()
                .position(|w| w.starts_with("OUT"))
                .unwrap();
        let all_in = fake.received[resumed..out].iter().any(|line| {
            line.strip_prefix('A')
                .and_then(|n| n.parse::<u32>().ok())
                .is_some_and(|n| n >= last)
        });
        assert!(
            all_in,
            "OUT before every event was in: {:?}",
            &fake.received[resumed..]
        );
        drop(fake);
        assert!(osrp.controller.ended().is_none());
    }

    #[test]
    fn a_command_given_up_on_is_never_sent() {
        let (device, fake) = FakeDevice::new();
        let timing = Timing {
            response_timeout: Duration::from_millis(400),
            ..timing()
        };
        let osrp = start(device, config(), timing).unwrap();
        state(&fake).mute.push("TIME".into());
        let controller = osrp.controller.clone();
        // A slow command holds the line…
        let slow = thread::spawn(move || controller.request(Command::Time, Duration::from_secs(5)));
        // (one TIME came while setting up)
        wait_until("the slow command", || {
            state(&fake).received_starting("TIME").len() == 2
        });
        // …while another one is given up on before it could go.
        let given_up = osrp.controller.request(
            Command::Settings {
                key: Some("given_up".into()),
            },
            Duration::from_millis(50),
        );
        assert_eq!(given_up, Err(RequestError::NoAnswer));
        state(&fake).mute.clear();
        let _ = slow.join();
        thread::sleep(Duration::from_millis(200));
        assert!(state(&fake).received_starting("SETTINGS").is_empty());
    }

    #[test]
    fn a_guard_that_says_no_keeps_a_command_back() {
        let (device, fake) = FakeDevice::new();
        with_settings(&fake);
        let osrp = start(device, config(), timing()).unwrap();
        let no: Guard = Arc::new(|| false);
        assert_eq!(
            osrp.controller.restart(Some(no.clone())),
            Err(SettingsError::Request(RequestError::NotNow))
        );
        assert_eq!(
            osrp.controller
                .change_settings(&[("brightness".into(), "80".into())], Some(no)),
            Err(SettingsError::Request(RequestError::NotNow))
        );
        let fake = state(&fake);
        assert!(fake.received_starting("RESTART").is_empty());
        assert!(fake.received_starting("SET ").is_empty());
    }

    #[test]
    fn a_refused_setting_leaves_the_collection_uncommitted() {
        let (device, fake) = FakeDevice::new();
        with_settings(&fake);
        let osrp = start(device, config(), timing()).unwrap();
        state(&fake).refuse_sets = Some("bad_args".into());
        let refused = osrp
            .controller
            .change_settings(&[("brightness".into(), "80".into())], None);
        assert_eq!(
            refused,
            Err(SettingsError::Request(RequestError::Refused(
                "bad_args".into(),
                None
            )))
        );
        let fake = state(&fake);
        assert!(!fake.received_starting("SET BEGIN").is_empty());
        assert!(fake.received_starting("SET END").is_empty());
        assert!(fake.settings[2].contains(&"value=60".to_owned()));
    }

    fn lines_of(texts: &[&str]) -> Vec<Vec<String>> {
        texts
            .iter()
            .map(|text| text.split(' ').map(str::to_owned).collect())
            .collect()
    }

    fn received(first: &[&str], afterwards: &[&str]) -> Vec<Vec<String>> {
        let mut lines = DataLines::default();
        for line in lines_of(first) {
            lines.push(line);
        }
        lines.sent_again();
        for line in lines_of(afterwards) {
            lines.push(line);
        }
        lines.take()
    }

    #[test]
    fn an_answer_that_pauses_goes_on_when_the_command_sent_again_is_dropped() {
        assert_eq!(
            received(&["SETTING a", "SETTING b"], &["SETTING c", "SETTING d"]),
            lines_of(&["SETTING a", "SETTING b", "SETTING c", "SETTING d"])
        );
    }

    #[test]
    fn an_answer_given_afresh_counts_once_in_its_own_order() {
        assert_eq!(
            received(
                &["SETTING a", "SETTING b"],
                &["SETTING a", "SETTING b", "SETTING c"]
            ),
            lines_of(&["SETTING a", "SETTING b", "SETTING c"])
        );
    }

    #[test]
    fn lines_lost_from_the_first_answer_come_with_the_answer_afresh() {
        // The first and third line came corrupt and were dropped.
        assert_eq!(
            received(&["PIN 2"], &["PIN 1", "PIN 2", "PIN 3"]),
            lines_of(&["PIN 1", "PIN 2", "PIN 3"])
        );
        // Two corrupt in a row, the first kept one is not the first line.
        assert_eq!(
            received(&["PIN 3", "PIN 4"], &["PIN 1", "PIN 2", "PIN 3", "PIN 4"]),
            lines_of(&["PIN 1", "PIN 2", "PIN 3", "PIN 4"])
        );
    }

    #[test]
    fn an_answer_sent_again_twice_still_counts_each_line_once() {
        let mut lines = DataLines::default();
        lines.push(lines_of(&["LEVEL 4 H"]).remove(0));
        lines.sent_again();
        lines.push(lines_of(&["LEVEL 5 H"]).remove(0));
        lines.sent_again();
        for line in lines_of(&["LEVEL 4 H", "LEVEL 5 H"]) {
            lines.push(line);
        }
        assert_eq!(lines.take(), lines_of(&["LEVEL 4 H", "LEVEL 5 H"]));
    }

    #[test]
    fn a_closed_controller_says_bye_although_others_hold_it() {
        let (osrp, fake) = connect();
        let kept = osrp.controller.clone();
        osrp.controller.close();
        assert!(kept.ended().is_some());
        assert_eq!(state(&fake).received_starting("BYE").len(), 1);
        assert!(state(&fake).safe);
    }

    fn key1() -> Key {
        Key::new(std::array::from_fn(|i| i as u8))
    }

    /// A device on a serial link with settings, the capabilities `update`
    /// and `bootloader`, and `key` if given.
    fn device_with_key(key: Option<Key>) -> (Osrp, Arc<Mutex<FakeState>>) {
        let (device, fake) = FakeDevice::new();
        with_settings(&fake);
        {
            let mut fake = state(&fake);
            fake.caps.push("update max=4096".into());
            fake.caps.push("bootloader".into());
            fake.key = key;
        }
        let osrp = start(device, config(), timing()).unwrap();
        osrp.controller.set_transport(Transport::Serial);
        (osrp, fake)
    }

    fn test_image() -> Vec<u8> {
        "OSRP test image, version 0.2.0. "
            .bytes()
            .cycle()
            .take(300)
            .collect()
    }

    #[test]
    fn protected_settings_change_with_a_proof_of_the_key() {
        let (osrp, fake) = device_with_key(Some(key1()));
        assert!(osrp.controller.offers_hmac());
        let changed = osrp.controller.change_settings_with(
            &[
                ("radios".into(), "ble".into()),
                ("brightness".into(), "80".into()),
            ],
            None,
            Some(&key1()),
        );
        assert_eq!(changed, Ok(true));
        let fake = state(&fake);
        assert!(fake.settings[0].contains(&"value=ble".to_owned()));
        assert!(
            fake.received
                .iter()
                .any(|line| line.contains("SET END proof="))
        );
    }

    #[test]
    fn a_wrong_key_is_found_and_the_right_one_works_after_a_busy_second() {
        let (osrp, fake) = device_with_key(Some(key1()));
        let change = [("radios".into(), "ble".into())];
        let wrong = Key::new([7; 32]);
        assert_eq!(
            osrp.controller
                .change_settings_with(&change, None, Some(&wrong)),
            Err(SettingsError::DeviceHasKey)
        );
        // AUTH is busy for a second now; the next change waits for it.
        assert_eq!(
            osrp.controller
                .change_settings_with(&change, None, Some(&key1())),
            Ok(true)
        );
        assert!(state(&fake).settings[0].contains(&"value=ble".to_owned()));
    }

    #[test]
    fn keys_are_set_and_cleared_only_over_a_serial_link() {
        let (osrp, fake) = device_with_key(None);
        osrp.controller.set_transport(Transport::Tcp);
        assert_eq!(
            osrp.controller.set_key(&key1(), None),
            Err(SettingsError::NotSerial)
        );
        osrp.controller.set_transport(Transport::Serial);
        assert_eq!(osrp.controller.set_key(&key1(), None), Ok(()));
        assert_eq!(state(&fake).key, Some(key1()));
        // A new key while it has one: proved with the one it has.
        let second = Key::new([9; 32]);
        assert_eq!(osrp.controller.set_key(&second, Some(&key1())), Ok(()));
        assert_eq!(state(&fake).key, Some(second.clone()));
        // Without knowing it, nothing to do but clear it at the device.
        assert_eq!(
            osrp.controller.set_key(&key1(), None),
            Err(SettingsError::DeviceHasKey)
        );
        assert_eq!(osrp.controller.clear_key(&second), Ok(()));
        assert_eq!(state(&fake).key, None);
        // A key thought stored while the device has none: set plainly.
        assert_eq!(osrp.controller.set_key(&key1(), Some(&second)), Ok(()));
        assert_eq!(state(&fake).key, Some(key1()));
    }

    #[test]
    fn the_firmware_is_updated_block_by_block_and_the_device_restarts() {
        let (osrp, fake) = device_with_key(Some(key1()));
        state(&fake).update_work = Duration::from_millis(1_500);
        let mut seen = Vec::new();
        let updated =
            osrp.controller
                .update(&test_image(), Some("0.2.0"), &key1(), None, &mut |step| {
                    if let UpdateProgress::Sent { sent, total } = step {
                        seen.push((sent, total));
                    }
                });
        assert_eq!(updated, Ok(()));
        assert_eq!(seen, [(0, 300), (128, 300), (256, 300), (300, 300)]);
        assert!(ended(&osrp));
        assert_eq!(state(&fake).firmware, "0.2.0");
        let fake = state(&fake);
        let begin = fake.received_starting("UPDATE BEGIN");
        assert!(begin[0].contains("size=300 sha256=00B8E9EBB25905A34F5EE6C2658750E4C7B59B7B2CEA7DB452B8C3D044843F96 version=0.2.0 proof="));
        assert_eq!(fake.received_starting("UPDATE DATA").len(), 3);
    }

    #[test]
    fn an_update_that_does_not_fit_or_lacks_the_key_is_refused() {
        let (osrp, fake) = device_with_key(Some(key1()));
        let big = vec![0u8; 5000];
        assert_eq!(
            osrp.controller
                .update(&big, None, &key1(), None, &mut |_| {}),
            Err(SettingsError::TooLarge {
                size: 5000,
                max: 4096
            })
        );
        assert!(state(&fake).received_starting("UPDATE").is_empty());
        assert_eq!(
            osrp.controller
                .update(&test_image(), None, &Key::new([7; 32]), None, &mut |_| {}),
            Err(SettingsError::DeviceHasKey)
        );
        let no: Guard = Arc::new(|| false);
        assert_eq!(
            osrp.controller
                .update(&test_image(), None, &key1(), Some(no), &mut |_| {}),
            Err(SettingsError::Request(RequestError::NotNow))
        );
    }

    #[test]
    fn the_bootloader_is_reached_with_a_proof() {
        let (osrp, fake) = device_with_key(Some(key1()));
        assert_eq!(osrp.controller.bootloader(&key1(), None), Ok(()));
        assert!(ended(&osrp));
        assert_eq!(state(&fake).bootloaders, 1);
    }

    fn image_of(size: usize) -> Vec<u8> {
        (0..size).map(|i| (i * 7 % 251) as u8).collect()
    }

    #[test]
    fn blocks_of_an_update_go_up_to_eight_at_once() {
        let (osrp, fake) = device_with_key(Some(key1()));
        state(&fake).delay_data = true;
        let image = image_of(2_000);
        let updated = osrp
            .controller
            .update(&image, None, &key1(), None, &mut |_| {});
        assert_eq!(updated, Ok(()));
        let most = state(&fake).most_data_waiting;
        assert!((2..=DATA_WINDOW).contains(&most), "{most} blocks at once");
    }

    #[test]
    fn an_image_the_device_finds_broken_ends_the_update() {
        for (end, apply) in [(true, false), (false, true)] {
            let (osrp, fake) = device_with_key(Some(key1()));
            {
                let mut fake = state(&fake);
                fake.fail_end = end;
                fake.fail_apply = apply;
            }
            let updated = osrp
                .controller
                .update(&test_image(), None, &key1(), None, &mut |_| {});
            assert_eq!(
                updated,
                Err(SettingsError::Request(RequestError::Refused(
                    "update_failed".into(),
                    None
                ))),
                "END {end}, APPLY {apply}"
            );
            assert!(osrp.controller.ended().is_none());
        }
    }

    #[test]
    fn an_apply_whose_answer_is_lost_says_so() {
        let (osrp, fake) = device_with_key(Some(key1()));
        state(&fake).lose_apply_answer = true;
        let updated =
            osrp.controller
                .update(&test_image(), Some("0.2.0"), &key1(), None, &mut |_| {});
        assert_eq!(updated, Err(SettingsError::ApplyUnanswered));
        assert_eq!(state(&fake).firmware, "0.2.0");
    }

    #[test]
    fn protected_actions_at_once_wait_for_each_other() {
        let (osrp, fake) = device_with_key(Some(key1()));
        let controllers = [osrp.controller.clone(), osrp.controller.clone()];
        let changes = [("radios", "ble"), ("radios", "wifi")];
        let results: Vec<_> = controllers
            .into_iter()
            .zip(changes)
            .map(|(controller, (key, value))| {
                thread::spawn(move || {
                    controller.change_settings_with(
                        &[(key.into(), value.into())],
                        None,
                        Some(&key1()),
                    )
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|done| done.join().unwrap())
            .collect();
        assert_eq!(results, [Ok(true), Ok(true)]);
        // One after the other: one nonce each, no proof failed.
        assert_eq!(state(&fake).received_starting("AUTH").len(), 2);
    }

    #[test]
    fn a_device_without_a_key_says_so() {
        let (osrp, _fake) = device_with_key(None);
        assert_eq!(
            osrp.controller.bootloader(&key1(), None),
            Err(SettingsError::DeviceHasNoKey)
        );
        assert_eq!(
            osrp.controller
                .update(&test_image(), None, &key1(), None, &mut |_| {}),
            Err(SettingsError::DeviceHasNoKey)
        );
    }
}
