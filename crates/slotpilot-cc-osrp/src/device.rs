//! A connection to an OSRP device: the host's state machine
//! ([`host`](crate::host)) run on a byte stream, on a thread of its own.
//!
//! [`start`] greets the device, checks its `uid`, capabilities and pins
//! against the wiring, configures it unless its configuration is still in
//! force, takes in its events and reads its levels before it returns. The
//! thread then turns input changes into passes and button presses with the
//! tracker of `slotpilot-cc-wiring`, switches the outputs (off at once, on
//! only once it has taken in the events, so that a chaos input that fired
//! meanwhile is seen), keeps a clock sample each second, and carries out
//! the commands given through the [`OsrpController`].
//!
//! Given a way to open the byte stream again, it comes back after a break:
//! it connects again and greets the device, which kept its configuration
//! and outputs and buffered its events, and goes on, unseen by the race;
//! meanwhile it says so ([`Controller::interruption`]).
//! Only when that is not possible within [`Timing::resume_within`], or the
//! device restarted meanwhile, does the connection end.
//!
//! [`manage`] opens the device only to show and change what it is (its
//! settings, name, firmware, restart), never configuring it or switching
//! an output.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, ErrorKind, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{
    BestSample, ClockSample, Connection, Controller, ControllerInfo, DescribeError,
    DescribeErrorKind, Interruption, InterruptionFlag, Io, Lights, PinName, TrackEvent,
};
use slotpilot_cc_wiring::clock::ControllerClock;
use slotpilot_cc_wiring::serial;
use slotpilot_cc_wiring::tracker::{Sample, Tracker};
use slotpilot_cc_wiring::{Ended, InputEvent, Inputs, Level, PinMode, WiringConfig, track_event};
use slotpilot_core::{LockExt, Timestamp};

use crate::ble::BleError;
use crate::cfg::{self, PinProblem, off_level};
use crate::host::{Failure, Host, HostTiming, Mode, Note};
pub use crate::host::{Guard, RequestError, Response};
use crate::line::MAX_LINE;
use crate::message::{Cap, Command, Event, Hello, MAX_PIN, Pin, field};
use crate::settings::{Setting, ValueError};

/// The connector's name in the log.
const NAME: &str = "OSRP";
/// UART speed; USB serial ignores it.
pub const BAUD_RATE: u32 = 115_200;

/// Timeouts and intervals of the connection. The host clock is used only
/// for these, never for race timing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// The host's own (responses, silence, clock samples).
    pub host: HostTiming,
    /// How long setting up may take before the device counts as not
    /// answering.
    pub startup: Duration,
    /// How long after a break to keep trying to come back before the
    /// connection ends; an attempt under way is cut short then.
    pub resume_within: Duration,
    /// How long between two attempts to connect again.
    pub retry_every: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            host: HostTiming::default(),
            startup: Duration::from_secs(8),
            resume_within: Duration::from_secs(10),
            retry_every: Duration::from_millis(250),
        }
    }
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
    Ble(BleError),
    /// Another device answered than the one asked for; left alone.
    WrongDevice { expected: String, found: String },
    /// Reading or writing failed.
    Io(io::Error),
    /// The device did not answer in time.
    NoAnswer,
    /// The device runs a firmware of an older OSRP (with sessions): it
    /// has to be updated over USB.
    OldFirmware,
    /// The device speaks another major version of the protocol.
    Incompatible(String),
    /// The device lacks a capability the wiring needs.
    Missing(&'static str),
    /// A pin of the wiring does not fit the device.
    Pin(u8, PinProblem),
    /// The device refused a command: its error code and text.
    Refused(String, Option<String>),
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
            OpenError::Io(e) => write!(f, "I/O failed: {e}"),
            OpenError::NoAnswer => write!(f, "the device does not answer"),
            OpenError::WrongDevice { expected, found } => Failure::WrongDevice {
                expected: expected.clone(),
                found: found.clone(),
            }
            .fmt(f),
            OpenError::OldFirmware => Failure::OldFirmware.fmt(f),
            OpenError::Incompatible(proto) => Failure::Incompatible(proto.clone()).fmt(f),
            OpenError::Missing(cap) => Failure::Missing(cap).fmt(f),
            OpenError::Pin(pin, problem) => Failure::Pin(*pin, *problem).fmt(f),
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

impl From<Failure> for OpenError {
    fn from(failure: Failure) -> OpenError {
        match failure {
            Failure::WrongDevice { expected, found } => OpenError::WrongDevice { expected, found },
            Failure::OldFirmware => OpenError::OldFirmware,
            Failure::Incompatible(proto) => OpenError::Incompatible(proto),
            Failure::Missing(cap) => OpenError::Missing(cap),
            Failure::Pin(pin, problem) => OpenError::Pin(pin, problem),
            Failure::Refused { code, text, .. } => OpenError::Refused(code, text),
            Failure::Malformed(what) => OpenError::Malformed(what),
        }
    }
}

impl From<OpenError> for DescribeError {
    fn from(error: OpenError) -> DescribeError {
        let kind = match &error {
            OpenError::Port(e) => serial::describe_failure(e),
            OpenError::Connect(_) => DescribeErrorKind::Unreachable,
            OpenError::Ble(e) => match e {
                BleError::Unavailable(_) => DescribeErrorKind::BluetoothUnavailable,
                BleError::Subscribe(_) => DescribeErrorKind::NotPaired,
                BleError::NotFound { .. } | BleError::NotNow => DescribeErrorKind::NotInRange,
                BleError::Connect(_) => DescribeErrorKind::Unreachable,
            },
            OpenError::NotFound(_) => DescribeErrorKind::NotAnnounced,
            OpenError::WrongDevice { .. } => DescribeErrorKind::WrongDevice,
            OpenError::Io(e) if e.kind() == ErrorKind::PermissionDenied => {
                DescribeErrorKind::Access
            }
            OpenError::NoAnswer => DescribeErrorKind::NoAnswer,
            OpenError::OldFirmware => DescribeErrorKind::OldFirmware,
            OpenError::Incompatible(_) => DescribeErrorKind::UnknownDevice,
            // Nothing is wired while describing, so no wiring is refused.
            OpenError::Io(_)
            | OpenError::Refused(..)
            | OpenError::Malformed(_)
            | OpenError::Missing(_)
            | OpenError::Pin(..) => DescribeErrorKind::Io,
        };
        kind.because(error)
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
    /// lost events), as the Cockpit-XP connectors do. May be dropped.
    pub inputs: Receiver<InputEvent>,
}

impl Osrp {
    /// Ends the connection as [`OsrpController::close`] does and waits a
    /// moment until its stream is closed, so that the device can be opened
    /// again at once.
    pub(crate) fn close(self) {
        self.controller.close();
        let until = Instant::now() + CLOSE_WAIT;
        // The thread closes the stream before it lets go of the events.
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.connection.events.recv_timeout(left) {
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    tracing::warn!("{NAME}: the connection takes long to close");
                    return;
                }
            }
        }
    }
}

/// Opens the byte stream to the device again, to go on after a break; it
/// gives up at the time given, as the connection ends then.
pub type Reopen<P> = Box<dyn FnMut(Instant) -> Result<P, OpenError> + Send>;

/// Which way the bytes go to the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Serial,
    Tcp,
    Ble,
}

/// How to reach the device besides the stream open now.
pub struct Options<P> {
    /// Only the device with this uid (any case); another one that answers
    /// is left alone.
    pub uid: Option<String>,
    /// Opens the stream again after a break.
    pub reopen: Option<Reopen<P>>,
    pub timing: Timing,
    /// Which way the bytes go, if known.
    pub transport: Option<Transport>,
}

impl<P> Default for Options<P> {
    fn default() -> Options<P> {
        Options {
            uid: None,
            reopen: None,
            timing: Timing::default(),
            transport: None,
        }
    }
}

impl<P> Options<P> {
    /// With `timing`, nothing else.
    pub fn new(timing: Timing) -> Options<P> {
        Options {
            timing,
            ..Options::default()
        }
    }

    /// Only the device with `uid`, if given.
    pub fn expecting(mut self, uid: Option<&str>) -> Options<P> {
        self.uid = uid.map(str::to_owned);
        self
    }

    /// Opening the stream again with `reopen` after a break.
    pub fn reopening(mut self, reopen: Reopen<P>) -> Options<P> {
        self.reopen = Some(reopen);
        self
    }

    /// Over `transport`.
    pub fn over(mut self, transport: Transport) -> Options<P> {
        self.transport = Some(transport);
        self
    }
}

/// Opens the device on the serial port `path` (e.g. `/dev/ttyACM0` or
/// `COM3`) and sets it up for `config`. After a break it opens the port
/// again and goes on.
pub fn open(path: &str, config: WiringConfig) -> Result<Osrp, OpenError> {
    let again = path.to_owned();
    let options = Options::default()
        .reopening(Box::new(move |_| open_port(&again)))
        .over(Transport::Serial);
    start(open_port(path)?, config, options)
}

/// An open serial port.
pub type SerialPort = Box<dyn serialport::SerialPort>;

/// Opens the serial port `path`, e.g. to wrap it in a
/// [`Tap`](slotpilot_cc_wiring::Tap) before handing it to [`start`]. DTR
/// and RTS stay low, since many boards restart when they change.
pub fn open_port(path: &str) -> Result<SerialPort, OpenError> {
    serial::open(path, BAUD_RATE, false).map_err(OpenError::Port)
}

/// Sets up the device on an already open byte stream for `config` and
/// starts reading it on a thread of its own.
pub fn start<P>(port: P, config: WiringConfig, options: Options<P>) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    let planned = config.clone();
    let planner = Box::new(move |pins: &[Pin]| cfg::plan(&planned, pins));
    begin(port, Mode::Race(planner), config, options)
}

/// Opens the device on `port` only to manage it: its settings, name,
/// firmware and restarts through the controller, nothing of a race. The
/// device is not configured (its configuration stays as it is) and no
/// output is set, so a spare device set up this way keeps what its own
/// track needs.
pub fn manage<P>(port: P, options: Options<P>) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    begin(port, Mode::Manage, WiringConfig::new(Vec::new()), options)
}

fn begin<P>(
    port: P,
    mode: Mode,
    config: WiringConfig,
    options: Options<P>,
) -> Result<Osrp, OpenError>
where
    P: Read + Write + Send + 'static,
{
    let manage = matches!(mode, Mode::Manage);
    let timing = options.timing;
    let now = Instant::now();
    let mut host = Host::new(mode, options.uid.as_deref(), timing.host, now);
    host.connected(now);
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            power: vec![false; config.lanes.len()],
            lights: Lights::default(),
            direct: None,
            outputs: BTreeMap::new(),
            inputs: 0,
            now: Timestamp::from_millis(0),
            ended: None,
            hello: None,
            found_cfg: None,
            jobs: Vec::new(),
            cancelled: Vec::new(),
            next_job: 0,
            settings: None,
            transport: options.transport,
            closing: false,
            watch_events: false,
            kept: false,
            restarts: 0,
            ready: false,
        }),
        samples: BestSample::new(),
        interruption: InterruptionFlag::new(),
    });
    let (passes, passes_rx) = mpsc::channel();
    let (inputs, inputs_rx) = mpsc::channel();
    let mut runner = Runner {
        port: Some(port),
        reopen: options.reopen,
        host,
        buffer: Vec::new(),
        dropping: false,
        shared: shared.clone(),
        tracker: (!manage)
            .then(|| Tracker::new(&config, ControllerClock::new(Duration::from_micros(1)))),
        mask: inactive_mask(&config),
        latest: None,
        levels_waiting: false,
        skip_through: 0,
        first_cfg: None,
        configured: false,
        config: config.clone(),
        timing,
        manage,
        broken_since: None,
        reopened: None,
        last_try: None,
        wanted: None,
        tickets: HashMap::new(),
        jobs: HashMap::new(),
        last: None,
        watching: false,
        close_asked: false,
        passes,
        inputs,
    };
    let until = now + timing.startup;
    while !runner.host.is_ready() {
        if Instant::now() >= until {
            return Err(OpenError::NoAnswer);
        }
        match runner.turn() {
            Ok(()) => {}
            Err(Stop::Failed(failure)) => return Err(failure.into()),
            Err(Stop::Ended(_)) => return Err(OpenError::NoAnswer),
        }
    }
    let hello = runner.host.hello().cloned().expect("ready");
    let caps = runner.host.caps().map(<[Cap]>::to_vec).unwrap_or_default();
    let pins = runner.host.pins().map(<[Pin]>::to_vec).unwrap_or_default();
    let setup = runner
        .host
        .setup()
        .map(cfg::Setup::modes)
        .unwrap_or_default();
    tracing::info!(
        "{NAME}: {} {:?} (uid {}), firmware {}, protocol {}.{}",
        hello.board,
        hello.name,
        hello.uid,
        hello.firmware,
        hello.proto.0,
        hello.proto.1
    );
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
                    output_label: None,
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
        pins,
        config,
        setup,
    });
    thread::Builder::new()
        .name("osrp-device".into())
        .spawn(move || runner.run())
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

/// The input levels of the wiring when nothing is active: the start
/// until the device's levels are read. An input with several roles is as
/// its first has it, for which it is pulled.
fn inactive_mask(config: &WiringConfig) -> Inputs {
    let mut mask: Inputs = 0;
    let inputs: Vec<_> = config.inputs().collect();
    for input in inputs.into_iter().rev() {
        set_bit(&mut mask, input.number, off_level(input.active));
    }
    mask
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

/// The most bytes of UTF-8 of a device's name (section 4.1).
pub const MAX_NAME_BYTES: usize = 32;

/// Whether a device takes `name` (section 4.1): at most [`MAX_NAME_BYTES`]
/// bytes of UTF-8, without `"`, `\` and control characters.
pub fn valid_name(name: &str) -> bool {
    name.len() <= MAX_NAME_BYTES
        && !name
            .chars()
            .any(|c| c == '"' || c == '\\' || c.is_control())
}

/// Why settings could not be read or changed, or an action not carried
/// out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// The device has no settings (capability `settings`).
    Unsupported,
    /// The device has no setting with this key.
    NoSuchSetting(String),
    /// The value is not one the setting takes.
    Value(String, ValueError),
    /// Only over a serial link, not over TCP or Bluetooth LE (a firmware
    /// update).
    NotSerial,
    /// `UPDATE APPLY` went out but its answer did not come: the device may
    /// be restarting with the new image already.
    ApplyUnanswered,
    /// The device lacks the capability for this (`update`).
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
            SettingsError::Value(key, e) => write!(f, "{key}: {e}"),
            SettingsError::NotSerial => write!(f, "only over a serial link"),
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

/// How long closing waits for the connection to end.
const CLOSE_WAIT: Duration = Duration::from_secs(3);

/// How long the device may take to work on a command that sends `WAIT`
/// (`UPDATE BEGIN`, `END`, `APPLY`).
const UPDATE_PATIENCE: Duration = Duration::from_secs(120);

/// How long a command about settings may take, the host's own limit for a
/// response included.
const SETTINGS_WAIT: Duration = Duration::from_secs(10);

/// What the controller handle and the runner share.
struct Shared {
    state: Mutex<State>,
    /// The narrowest clock sample since the service last took one.
    samples: BestSample,
    /// Set from a break until the device is caught up with.
    interruption: InterruptionFlag,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock_or_recover()
    }
}

struct State {
    /// Requested power per lane.
    power: Vec<bool>,
    lights: Lights,
    /// Output levels set directly, which win over power and lights.
    direct: Option<BTreeMap<u8, Level>>,
    /// The output levels known, as last set or read.
    outputs: BTreeMap<u8, Level>,
    /// The latest input levels: pin `n` is bit `n - 1`, set for high.
    inputs: Inputs,
    now: Timestamp,
    ended: Option<Ended>,
    /// The device's answer to the latest `HELLO`.
    hello: Option<Hello>,
    /// The configuration the device had when it was first greeted, if it
    /// was not this host's.
    found_cfg: Option<String>,
    /// Commands given through the controller, waiting for the runner.
    jobs: Vec<Job>,
    /// Jobs given up on.
    cancelled: Vec<u64>,
    next_job: u64,
    /// The settings read last.
    settings: Option<Vec<Setting>>,
    transport: Option<Transport>,
    /// The controller was closed.
    closing: bool,
    /// Take in events also when managing.
    watch_events: bool,
    /// The device reported `KEPT`.
    kept: bool,
    /// How often the device restarted since the connection began.
    restarts: u64,
    /// The connection is up and set up: greeted, configured or read, and
    /// caught up.
    ready: bool,
}

/// A command given through the controller, with where its answer goes.
struct Job {
    id: u64,
    command: Command,
    guard: Option<Guard>,
    reply: Sender<Result<Response, RequestError>>,
    /// The connection ends with the command's answer, if it is `OK`.
    last: bool,
    /// The commands that follow it, see [`Follow`].
    rest: Option<Follow>,
}

/// Commands that follow one another: each goes out as soon as the one
/// before was answered `OK`, straight from the runner, and the first other
/// answer ends them. Handed over one by one instead, each would wait for
/// the runner to come back from a read of the port without news.
type Follow = Box<dyn Iterator<Item = Command> + Send>;

/// Where the answer to a command sent goes, and what follows it.
struct Asked {
    /// The job it came with.
    job: u64,
    guard: Option<Guard>,
    reply: Sender<Result<Response, RequestError>>,
    rest: Option<Follow>,
}

/// What waits for the answer to a command given through the controller,
/// and to those that follow it.
struct Ticket {
    id: u64,
    answer: Receiver<Result<Response, RequestError>>,
    shared: Arc<Shared>,
}

impl Ticket {
    /// The answer, waiting up to `wait`; a command not sent by then is
    /// never sent, nor is one that follows it.
    fn wait(&self, wait: Duration) -> Result<Response, RequestError> {
        match self.answer.recv_timeout(wait) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.shared.lock().cancelled.push(self.id);
                Err(RequestError::NoAnswer)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(RequestError::Closed),
        }
    }
}

/// A connected OSRP device: its clock, outputs and what it said about
/// itself.
pub struct OsrpController {
    shared: Arc<Shared>,
    info: ControllerInfo,
    input_pins: u8,
    output_pins: u8,
    caps: Vec<Cap>,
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

    /// The narrowest `PING` since the last call: sent once a second,
    /// answered with the device time when it read the command.
    fn clock_sample(&self) -> Option<ClockSample> {
        self.shared.samples.take()
    }

    /// While the device is being reached again after a break. It buffers
    /// its events with their times and hands them over then.
    fn interruption(&self) -> Option<Interruption> {
        self.shared.interruption.get()
    }
}

impl OsrpController {
    /// Why the connection ended, once it has; `None` while it runs.
    pub fn ended(&self) -> Option<Ended> {
        self.shared.lock().ended.clone()
    }

    /// What the device said about itself in answer to the latest `HELLO`.
    pub fn hello(&self) -> Hello {
        self.shared.lock().hello.clone().expect("greeted")
    }

    /// The configuration the device had in force when it was greeted
    /// first, if it was not this host's (e.g. another host's, or this
    /// one's for another wiring); `None` if it had none or this host's.
    pub fn found_cfg(&self) -> Option<String> {
        self.shared.lock().found_cfg.clone()
    }

    /// The capabilities the device reported.
    pub fn caps(&self) -> &[Cap] {
        &self.caps
    }

    /// Whether the device has the capability `name`.
    pub fn has(&self, name: &str) -> bool {
        self.caps.iter().any(|cap| cap.name == name)
    }

    /// The value of `key=` on the device's `CAP <name>` line, if any.
    pub fn cap_field(&self, name: &str, key: &str) -> Option<String> {
        self.caps
            .iter()
            .find(|cap| cap.name == name)
            .and_then(|cap| field(&cap.fields, key).map(str::to_owned))
    }

    /// Ends the connection: with `BYE` if this host's configuration is in
    /// force (the device switches its outputs off and runs on its own
    /// again) or, when managing, if the device has no configuration; never
    /// over another host's configuration. Waits a moment for it, also
    /// while others still hold this controller.
    pub fn close(&self) {
        self.shared.lock().closing = true;
        let until = Instant::now() + CLOSE_WAIT;
        while self.shared.lock().ended.is_none() && Instant::now() < until {
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Notes which way the bytes go: a firmware update goes only over a
    /// serial link.
    pub fn set_transport(&self, transport: Transport) {
        self.shared.lock().transport = Some(transport);
    }

    /// Which way the bytes go, if the opener said so.
    pub fn transport(&self) -> Option<Transport> {
        self.shared.lock().transport
    }

    /// Takes in the device's events also when managing it (`START`), e.g.
    /// to see `KEPT` after an update.
    pub fn watch_events(&self) {
        self.shared.lock().watch_events = true;
    }

    /// Whether the device reported `KEPT` (section 8).
    pub fn kept(&self) -> bool {
        self.shared.lock().kept
    }

    /// Whether the connection is up and set up now, not broken or being
    /// set up again.
    pub fn is_ready(&self) -> bool {
        self.shared.lock().ready
    }

    /// How often the device restarted since the connection began.
    pub fn restarts(&self) -> u64 {
        self.shared.lock().restarts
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

    /// The settings as read last, without asking the device, e.g. while a
    /// run is under way.
    pub fn known_settings(&self) -> Option<Vec<Setting>> {
        self.shared.lock().settings.clone()
    }

    /// Changes settings (`key`, value as typed), one `SET` each; whether a
    /// restart is needed for them to take effect. Each value is checked
    /// against the settings read afresh first; when a `SET` is refused,
    /// those already changed are set back (but secrets, which are not
    /// known). `guard`, if given, is asked right before each command goes
    /// out, e.g. whether a run began meanwhile.
    pub fn change_settings(
        &self,
        changes: &[(String, String)],
        guard: Option<Guard>,
    ) -> Result<bool, SettingsError> {
        let settings = self.settings()?;
        let mut checked = Vec::new();
        for (name, value) in changes {
            let setting = settings
                .iter()
                .find(|setting| setting.key == *name)
                .ok_or_else(|| SettingsError::NoSuchSetting(name.clone()))?;
            let value = setting
                .check(value)
                .map_err(|e| SettingsError::Value(name.clone(), e))?;
            checked.push((setting, value));
        }
        let mut restart = settings.iter().any(|setting| setting.pending);
        let mut done: Vec<&Setting> = Vec::new();
        for (setting, value) in checked {
            let set = Command::Set {
                key: setting.key.clone(),
                value,
            };
            match self.request_guarded(set, SETTINGS_WAIT, guard.clone()) {
                Ok(answer) => {
                    restart |= field(&answer.fields, "restart") == Some("1") || setting.restart;
                    done.push(setting);
                }
                Err(e) => {
                    for earlier in done {
                        if let Some(value) = &earlier.value {
                            let back = Command::Set {
                                key: earlier.key.clone(),
                                value: value.clone(),
                            };
                            if let Err(e) = self.request_guarded(back, SETTINGS_WAIT, guard.clone())
                            {
                                tracing::warn!("{NAME}: could not set {} back: {e}", earlier.key);
                            }
                        }
                    }
                    return Err(e.into());
                }
            }
        }
        Ok(restart)
    }

    /// The most bytes of a firmware image the device takes (`CAP update
    /// max=`), if it can be updated.
    pub fn update_max(&self) -> Option<usize> {
        self.cap_field("update", "max")
            .and_then(|max| max.parse().ok())
    }

    /// Updates the device's firmware with `image` (section 8), only over a
    /// serial link: `UPDATE BEGIN` with the image's SHA-256, the blocks of
    /// the size the device asks for one at a time, `END` and `APPLY`,
    /// after which the device restarts with it on trial. `progress` hears
    /// the bytes sent so far and in all, and when `APPLY` is about to go
    /// out; `guard` is asked before each command. On any failure the
    /// update is over; a new one begins with `BEGIN` again.
    pub fn update(
        &self,
        image: &[u8],
        guard: Option<Guard>,
        progress: &mut dyn FnMut(UpdateProgress),
    ) -> Result<(), SettingsError> {
        use base64::Engine;
        use base64::engine::general_purpose::STANDARD as BASE64;
        use sha2::{Digest, Sha256};

        if !self.has("update") {
            return Err(SettingsError::Missing("update"));
        }
        if self.transport() != Some(Transport::Serial) {
            return Err(SettingsError::NotSerial);
        }
        if let Some(max) = self.update_max()
            && image.len() > max
        {
            return Err(SettingsError::TooLarge {
                size: image.len(),
                max,
            });
        }
        let sha256: String = Sha256::digest(image)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let begun = self.request_patient(
            Command::UpdateBegin {
                size: image.len(),
                sha256,
            },
            guard.clone(),
        )?;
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
        let total = image.len();
        let blocks = total.div_ceil(chunk);
        let bytes = image.to_vec();
        let mut data = (0..blocks).map(move |index| {
            let offset = index * chunk;
            let end = total.min(offset + chunk);
            Command::UpdateData {
                offset,
                data: BASE64.encode(&bytes[offset..end]),
            }
        });
        if let Some(first) = data.next() {
            let answers = self.submit(first, guard.clone(), false, Some(Box::new(data)))?;
            for block in 1..=blocks {
                answers.wait(UPDATE_PATIENCE)?;
                progress(UpdateProgress::Sent {
                    sent: total.min(block * chunk),
                    total,
                });
            }
        }
        self.request_patient(Command::UpdateEnd, guard.clone())?;
        progress(UpdateProgress::Applying);
        match self.request_patient(Command::UpdateApply, guard) {
            Ok(_) => Ok(()),
            // Gone out: the device may be restarting with the image.
            Err(RequestError::NoAnswer | RequestError::Closed) => {
                Err(SettingsError::ApplyUnanswered)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Restarts the device (`RESTART`): it starts anew and the connection
    /// ends; the service connects again. A device with a configuration in
    /// force answers `busy`. `guard`, if given, is asked right before
    /// `RESTART` goes out.
    pub fn restart(&self, guard: Option<Guard>) -> Result<(), SettingsError> {
        self.request_guarded(Command::Restart, SETTINGS_WAIT, guard)?;
        Ok(())
    }

    /// As [`restart`](Self::restart), for a host that does not go on with
    /// the device: the connection ends with the answer, without `BYE` and
    /// without connecting again (section 4.7), so nothing reaches the
    /// device after its restart on this connection.
    pub fn restart_and_close(&self, guard: Option<Guard>) -> Result<(), SettingsError> {
        self.submit(Command::Restart, guard, true, None)?
            .wait(SETTINGS_WAIT)?;
        Ok(())
    }

    /// Gives the device a name and has it stored (`NAME`; empty for
    /// none): at most 32 bytes of UTF-8, without `"`, `\` and control
    /// characters. A device that cannot store one answers `unsupported`.
    /// `guard`, if given, is asked right before `NAME` goes out.
    pub fn set_name(&self, name: &str, guard: Option<Guard>) -> Result<(), SettingsError> {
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
        if let Some(hello) = &mut self.shared.lock().hello {
            hello.name = name.to_owned();
        }
        Ok(())
    }

    /// Sends `command` to the device and waits up to `wait` for its
    /// answer. Commands go one at a time, after what the race needs; the
    /// host never sends one again.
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
        self.submit(command, guard, false, None)?.wait(wait)
    }

    /// For a command the device may work on for long (`WAIT`).
    fn request_patient(
        &self,
        command: Command,
        guard: Option<Guard>,
    ) -> Result<Response, RequestError> {
        self.request_guarded(command, UPDATE_PATIENCE, guard)
    }

    /// Hands `command` to the runner; with `last`, the connection ends
    /// with its answer, if it is `OK`; `rest` follows it (see [`Follow`]).
    fn submit(
        &self,
        command: Command,
        guard: Option<Guard>,
        last: bool,
        rest: Option<Follow>,
    ) -> Result<Ticket, RequestError> {
        let (reply, answer) = mpsc::channel();
        let id = {
            let mut state = self.shared.lock();
            if state.ended.is_some() {
                return Err(RequestError::Closed);
            }
            state.next_job += 1;
            let id = state.next_job;
            state.jobs.push(Job {
                id,
                command,
                guard,
                reply,
                last,
                rest,
            });
            id
        };
        Ok(Ticket {
            id,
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
    /// listed is not set up. Empty when managing the device.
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

    /// The output levels known, as last set or read.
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

/// How long a stream opened again just before the time to come back is
/// over may take to bring the device's first line.
const LAST_ANSWER: Duration = Duration::from_millis(500);

/// The end of a connection that could not be made again.
fn not_back() -> Ended {
    Ended::Failed("the connection broke and could not be made again".into())
}

/// Why the runner stops.
enum Stop {
    /// The connection is over.
    Ended(Ended),
    /// The host cannot go on with the device.
    Failed(Failure),
}

/// Runs the host on the byte stream.
struct Runner<P> {
    /// `None` while broken.
    port: Option<P>,
    reopen: Option<Reopen<P>>,
    host: Host,
    /// Bytes of a line not complete yet.
    buffer: Vec<u8>,
    /// Bytes of a line too long to keep are being dropped.
    dropping: bool,
    shared: Arc<Shared>,
    /// For a race.
    tracker: Option<Tracker>,
    mask: Inputs,
    /// The latest device time seen, in µs; `None` until a tick, event or
    /// answer brought one.
    latest: Option<u64>,
    /// Input levels were read before any device time was known: the
    /// tracker takes them at the first device time, never at 0, which
    /// would anchor its clock far from the device's.
    levels_waiting: bool,
    /// Events up to this number came before this host started or before
    /// its configuration, and are not passed on.
    skip_through: u32,
    /// The configuration the device had in force when first greeted,
    /// until the connection is set up and it is known whether it was this
    /// host's.
    first_cfg: Option<Option<String>>,
    /// The device was configured on this connection.
    configured: bool,
    config: WiringConfig,
    timing: Timing,
    manage: bool,
    /// When the connection broke, until it is set up again.
    broken_since: Option<Instant>,
    /// When the stream was opened again after a break, until the
    /// connection is set up.
    reopened: Option<Instant>,
    last_try: Option<Instant>,
    /// The output levels last handed to the host.
    wanted: Option<BTreeMap<u8, Level>>,
    /// Requests sent to the host: ticket to where the answer goes.
    tickets: HashMap<u64, Asked>,
    /// Job ids to tickets, to take a request back.
    jobs: HashMap<u64, u64>,
    /// The ticket whose `OK` ends the connection.
    last: Option<u64>,
    watching: bool,
    /// The host was told to close.
    close_asked: bool,
    passes: Sender<TrackEvent>,
    inputs: Sender<InputEvent>,
}

impl<P: Read + Write> Runner<P> {
    fn run(mut self) {
        let ended = loop {
            if let Err(stop) = self.turn() {
                break match stop {
                    Stop::Ended(ended) => ended,
                    Stop::Failed(failure) => Ended::Failed(failure.to_string()),
                };
            }
        };
        ended.log(NAME);
        self.shared.interruption.end();
        let mut state = self.shared.lock();
        state.ended = Some(ended);
        for job in state.jobs.drain(..) {
            let _ = job.reply.send(Err(RequestError::Closed));
        }
        drop(state);
        for (_, asked) in self.tickets.drain() {
            let _ = asked.reply.send(Err(RequestError::Closed));
        }
    }

    /// Whether nobody wants the connection any more: the controller was
    /// dropped (the runner holds the only other reference) or closed.
    fn let_go(&self) -> bool {
        Arc::strong_count(&self.shared) <= 1 || self.shared.lock().closing
    }

    /// Reads once, then lets the host do what is due.
    fn turn(&mut self) -> Result<(), Stop> {
        let now = Instant::now();
        if !self.close_asked && self.let_go() {
            self.close_asked = true;
            self.host.close(now);
        }
        if self.hand_over() {
            // At once, not after a read that may wait for news.
            self.host.send_due(now);
            self.notes()?;
        }
        if self.port.is_some() {
            if self.unanswered(now) {
                return Err(Stop::Ended(not_back()));
            }
            self.read(now);
        } else {
            self.come_back(now)?;
        }
        let now = Instant::now();
        self.host.poll(now);
        self.notes()
    }

    /// Hands the host what was asked through the controller; whether it
    /// got a command to send.
    fn hand_over(&mut self) -> bool {
        let (jobs, cancelled, wanted, watch) = {
            let mut state = self.shared.lock();
            let wanted = (!self.manage).then(|| wanted_outputs(&self.config, &state));
            (
                std::mem::take(&mut state.jobs),
                std::mem::take(&mut state.cancelled),
                wanted,
                state.watch_events,
            )
        };
        for id in cancelled {
            let Some(ticket) = self.jobs.remove(&id) else {
                continue;
            };
            if self.host.cancel(ticket) {
                self.tickets.remove(&ticket);
            } else if let Some(asked) = self.tickets.get_mut(&ticket) {
                // It went out already; nothing follows it.
                asked.rest = None;
            }
        }
        let any = !jobs.is_empty();
        for job in jobs {
            let asked = Asked {
                job: job.id,
                guard: job.guard,
                reply: job.reply,
                rest: job.rest,
            };
            let ticket = self.ask(job.command, asked);
            if job.last {
                self.last = Some(ticket);
            }
        }
        if let Some(wanted) = wanted
            && self.wanted.as_ref() != Some(&wanted)
        {
            self.host.want(wanted.clone());
            self.wanted = Some(wanted);
        }
        if watch && !self.watching {
            self.watching = true;
            self.host.watch_events();
        }
        any
    }

    /// Queues `command` with the host; its answer goes where `asked` says.
    fn ask(&mut self, command: Command, asked: Asked) -> u64 {
        let ticket = self.host.request(command, asked.guard.clone());
        self.jobs.insert(asked.job, ticket);
        self.tickets.insert(ticket, asked);
        ticket
    }

    /// Passes the answer to `ticket` on and sends what follows it, if it
    /// is `OK`.
    fn answered(&mut self, ticket: u64, result: Result<Response, RequestError>) {
        self.jobs.retain(|_, t| *t != ticket);
        let Some(mut asked) = self.tickets.remove(&ticket) else {
            return;
        };
        let next = result
            .is_ok()
            .then(|| asked.rest.as_mut().and_then(Iterator::next))
            .flatten();
        if asked.reply.send(result).is_err() {
            return;
        }
        if let Some(command) = next {
            self.ask(command, asked);
            self.host.send_due(Instant::now());
        }
    }

    fn read(&mut self, now: Instant) {
        let mut chunk = [0u8; 512];
        let port = self.port.as_mut().expect("open");
        let n = match port.read(&mut chunk) {
            Ok(0) => return self.lose("the connection was closed", now),
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
                ) =>
            {
                return;
            }
            Err(e) => return self.lose(&e.to_string(), now),
        };
        for &byte in &chunk[..n] {
            if byte == b'\n' {
                let line = std::mem::take(&mut self.buffer);
                if !std::mem::take(&mut self.dropping) {
                    self.host.receive(now, &line);
                }
            } else if self.buffer.len() > MAX_LINE + 1 {
                // Too long: dropped up to its end (section 2).
                self.dropping = true;
                self.buffer.clear();
            } else if !self.dropping {
                self.buffer.push(byte);
            }
        }
    }

    /// The connection broke: the port is let go of.
    fn lose(&mut self, why: &str, now: Instant) {
        tracing::info!("{NAME}: the connection broke: {why}");
        if self.reopen.is_some() && !self.let_go() {
            // First, as letting go of the port may take a moment.
            self.shared.interruption.begin(true);
        }
        self.port = None;
        self.reopened = None;
        self.buffer.clear();
        self.dropping = false;
        self.broken_since.get_or_insert(now);
        self.host.disconnected(now);
    }

    /// Whether the time to come back is over while a stream opened again
    /// has not brought a line (e.g. a device that takes connections but
    /// does not answer), or the device answers but could not be set up
    /// within [`Timing::startup`]. A stream opened at the last moment gets
    /// [`LAST_ANSWER`] for its first line.
    fn unanswered(&self, now: Instant) -> bool {
        let (Some(since), Some(reopened)) = (self.broken_since, self.reopened) else {
            return false;
        };
        let open = now.duration_since(reopened);
        now.duration_since(since) >= self.timing.resume_within
            && (open >= LAST_ANSWER && !self.host.heard() || open >= self.timing.startup)
    }

    /// Tries to connect again while the connection is broken.
    fn come_back(&mut self, now: Instant) -> Result<(), Stop> {
        let since = *self.broken_since.get_or_insert(now);
        if self.reopen.is_none() {
            return Err(Stop::Ended(Ended::Failed("the connection broke".into())));
        }
        if self.let_go() {
            return Err(Stop::Ended(Ended::Closed));
        }
        if now.duration_since(since) >= self.timing.resume_within {
            return Err(Stop::Ended(not_back()));
        }
        if self
            .last_try
            .is_some_and(|at| now.duration_since(at) < self.timing.retry_every)
        {
            thread::sleep(Duration::from_millis(5));
            return Ok(());
        }
        self.last_try = Some(now);
        let reopen = self.reopen.as_mut().expect("checked");
        match reopen(since + self.timing.resume_within) {
            Ok(port) => {
                tracing::info!("{NAME}: connected again");
                let now = Instant::now();
                self.port = Some(port);
                // The break is over only once the device answered and is
                // caught up with (`notes`).
                self.reopened = Some(now);
                self.host.connected(now);
            }
            Err(e) => tracing::debug!("{NAME}: cannot connect again yet: {e}"),
        }
        Ok(())
    }

    /// Does what the host says, and what comes of that in turn.
    fn notes(&mut self) -> Result<(), Stop> {
        loop {
            let notes = self.host.take_notes();
            if notes.is_empty() {
                break;
            }
            for note in notes {
                self.note(note)?;
            }
        }
        let ready = self.port.is_some() && self.host.is_ready();
        if ready && self.broken_since.take().is_some() {
            self.reopened = None;
            self.shared.interruption.end();
        }
        let mut state = self.shared.lock();
        state.outputs = self.host.outputs().clone();
        state.ready = ready;
        Ok(())
    }

    fn note(&mut self, note: Note) -> Result<(), Stop> {
        match note {
            Note::Send(line) => {
                let mut bytes = line.encode().into_bytes();
                bytes.push(b'\n');
                if let Some(port) = self.port.as_mut()
                    && let Err(e) = port.write_all(&bytes).and_then(|()| port.flush())
                {
                    let now = Instant::now();
                    self.lose(&e.to_string(), now);
                }
            }
            Note::Hello(hello) => {
                let mut state = self.shared.lock();
                if state.hello.is_none() {
                    self.first_cfg = Some(hello.cfg.clone());
                    // Buffered before this host started, e.g. while
                    // the service was away with its configuration
                    // still in force: not passes of this host's run.
                    // Later greetings, after a break, keep what came
                    // meanwhile.
                    self.skip_through = hello.last;
                }
                state.hello = Some(hello);
            }
            Note::Restarted => {
                self.shared.lock().restarts += 1;
                if !self.manage {
                    return Err(Stop::Ended(Ended::Failed("the device restarted".into())));
                }
                // A new boot: the device's clock began again, so the
                // time seen before it says nothing about now.
                self.latest = None;
            }
            Note::Configured => {
                if let Some(hello) = self.host.hello() {
                    self.skip_through = self.skip_through.max(hello.last);
                }
                self.configured = true;
                if let Some(id) = self.host.id() {
                    tracing::info!("{NAME}: configured the device ({id})");
                }
            }
            Note::Ready => {
                if let Some(Some(cfg)) = self.first_cfg.take()
                    && self.host.id() != Some(cfg.as_str())
                {
                    self.shared.lock().found_cfg = Some(cfg);
                }
            }
            Note::Event { seq, event } => self.event(seq, event)?,
            Note::Levels(levels) => {
                for (pin, level) in levels {
                    let input = self
                        .host
                        .setup()
                        .is_some_and(|setup| setup.inputs.contains_key(&pin));
                    if input {
                        set_bit(&mut self.mask, pin, level);
                    }
                }
                match self.latest {
                    Some(at) => self.sample(at, at, false)?,
                    None => {
                        self.levels_waiting = true;
                        self.shared.lock().inputs = self.mask;
                    }
                }
            }
            Note::Time(at) => self.observe(at),
            Note::Clock {
                sent,
                device,
                received,
            } => {
                self.observe(device);
                let device = match &self.tracker {
                    Some(tracker) => tracker.timestamp(device as u32),
                    None => Timestamp::from_duration(Duration::from_micros(device)),
                };
                self.shared.samples.offer(ClockSample {
                    sent,
                    device,
                    received,
                });
            }
            Note::Settings(data) => {
                let settings = data
                    .iter()
                    .filter_map(|words| Setting::from_words(words))
                    .collect();
                self.shared.lock().settings = Some(settings);
            }
            Note::Answer { ticket, result } => {
                let last = self.last == Some(ticket) && result.is_ok();
                if last {
                    // The controller is closed before whoever waits
                    // hears the answer.
                    self.shared.lock().closing = true;
                }
                self.answered(ticket, result);
                if last {
                    return Err(Stop::Ended(Ended::Closed));
                }
            }
            Note::Broken => {
                let now = Instant::now();
                self.lose("no valid line for 3 s", now);
            }
            Note::Failed(failure) => return Err(Stop::Failed(failure)),
            Note::Closed => return Err(Stop::Ended(Ended::Closed)),
        }
        Ok(())
    }

    fn event(&mut self, seq: u32, event: Event) -> Result<(), Stop> {
        match event {
            Event::Kept { at } => {
                tracing::info!("{NAME}: the device kept its firmware");
                self.observe(at);
                self.shared.lock().kept = true;
            }
            Event::Unknown(words) => tracing::debug!("{NAME}: unknown event {words:?}"),
            _ if self.manage => {}
            // From before this host's configuration.
            _ if seq <= self.skip_through => {}
            Event::Input { pin, level, at } => {
                let latest = self.latest.map_or(at, |latest| latest.max(at));
                self.latest = Some(latest);
                if self.levels_waiting {
                    // The levels read come first, so that this change is
                    // one.
                    self.sample(latest, latest, false)?;
                }
                set_bit(&mut self.mask, pin, level);
                self.sample(latest, at, true)?;
            }
            Event::Unreadable(words) => {
                tracing::warn!("{NAME}: the device sent an event that cannot be read: {words:?}");
                let _ = self.inputs.send(InputEvent::EventsLost { count: 1 });
            }
            Event::Lost { count, at } => {
                tracing::warn!("{NAME}: the device lost {count} events");
                self.observe(at);
                let _ = self.inputs.send(InputEvent::EventsLost {
                    count: u8::try_from(count).unwrap_or(u8::MAX),
                });
            }
        }
        Ok(())
    }

    /// Notes the device time `at` (µs) as now, unless it is older.
    fn observe(&mut self, at: u64) {
        let latest = self.latest.map_or(at, |latest| latest.max(at));
        self.latest = Some(latest);
        if self.tracker.is_some() {
            let _ = self.sample(latest, latest, false);
        } else {
            self.shared.lock().now = Timestamp::from_duration(Duration::from_micros(latest));
        }
    }

    /// Hands the tracker the input levels at `polled_at`, changed at
    /// `happened_at` if `event`, and passes on what it makes of them.
    fn sample(&mut self, polled_at: u64, happened_at: u64, event: bool) -> Result<(), Stop> {
        let Some(tracker) = &mut self.tracker else {
            return Ok(());
        };
        self.levels_waiting = false;
        let events = tracker.sample(&Sample {
            polled_at: polled_at as u32,
            happened_at: happened_at as u32,
            inputs: self.mask,
            event,
            lost: 0,
        });
        let now = tracker.now();
        {
            let mut state = self.shared.lock();
            state.inputs = self.mask;
            if let Some(now) = now {
                state.now = now;
            }
        }
        if forward(events, &self.config, &self.passes, &self.inputs) {
            Ok(())
        } else {
            Err(Stop::Ended(Ended::Closed))
        }
    }
}

/// The output levels wanted now: set directly, else the lane power and
/// the start lights.
fn wanted_outputs(config: &WiringConfig, state: &State) -> BTreeMap<u8, Level> {
    let mut levels: BTreeMap<u8, Level> = config
        .switched_outputs(&state.power, state.lights)
        .into_iter()
        .map(|(output, on)| {
            let level = if on { output.on } else { off_level(output.on) };
            (output.number, level)
        })
        .collect();
    if let Some(direct) = &state.direct {
        for (pin, level) in direct {
            levels.insert(*pin, *level);
        }
    }
    levels
}

/// Hands on what the tracker reported, as the Cockpit-XP connectors do:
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

    use slotpilot_cc_wiring::{ChaosButton, Input, LaneConfig, Output};

    use super::*;
    use crate::fake::{FakeDevice, FakeState};

    const WAIT: Duration = Duration::from_secs(3);

    /// One lane: sensor on pin 1 (active low), its power relay on pin 5
    /// (on high), a chaos button on pin 2 (active low).
    fn config() -> WiringConfig {
        let mut config = WiringConfig::new(vec![LaneConfig::new(
            Input {
                number: 1,
                active: Level::Low,
            },
            Some(Output {
                number: 5,
                on: Level::High,
            }),
        )]);
        config.chaos_buttons.push(ChaosButton {
            input: Input {
                number: 2,
                active: Level::Low,
            },
            lane: None,
            switch: false,
        });
        config
    }

    fn state(fake: &Arc<Mutex<FakeState>>) -> MutexGuard<'_, FakeState> {
        fake.lock().unwrap()
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let until = Instant::now() + WAIT;
        while !done() {
            assert!(Instant::now() < until, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Opens the fake, reconnecting to it after a break.
    fn open_fake(config: WiringConfig) -> (Osrp, Arc<Mutex<FakeState>>) {
        let (device, fake) = FakeDevice::new();
        let again = fake.clone();
        let options = Options::default()
            .reopening(Box::new(move |_| {
                FakeDevice::connect(&again).map_err(OpenError::Io)
            }))
            .over(Transport::Serial);
        (start(device, config, options).unwrap(), fake)
    }

    fn pressed(osrp: &Osrp) -> TrackEvent {
        osrp.connection.events.recv_timeout(WAIT).unwrap()
    }

    #[test]
    fn the_device_is_configured_and_reports_passes() {
        let (osrp, fake) = open_fake(config());
        {
            let fake = state(&fake);
            let id = fake.cfg.clone().unwrap();
            assert!(id.starts_with("sp-"), "{id}");
            assert_eq!(fake.cfg_outputs[&5].off, Level::Low);
            assert!(fake.cfg_outputs[&5].chaos);
            assert_eq!(fake.cfg_inputs[&2].chaos, Some(Level::Low));
        }
        assert_eq!(osrp.controller.hello().uid, "F00D");
        state(&fake).set_input(1, Level::Low);
        assert!(matches!(pressed(&osrp), TrackEvent::Pass { lane: 0, .. }));
        wait_until("the acknowledgement", || state(&fake).acked >= 1);
        // Power on comes out as OUT.
        osrp.controller.set_power(&[true]);
        wait_until("the relay", || {
            state(&fake).outputs.get(&5) == Some(&Level::High)
        });
        wait_until("a clock sample", || {
            osrp.controller.clock_sample().is_some()
        });
        osrp.controller.close();
        assert_eq!(state(&fake).cfg, None, "BYE ends the configuration");
        assert_eq!(osrp.controller.ended(), Some(Ended::Closed));
    }

    #[test]
    fn a_start_button_held_is_reported_and_cuts_no_power() {
        let mut config = config();
        config.start_buttons = vec![Input {
            number: 3,
            active: Level::Low,
        }];
        config.start_hold = Duration::from_millis(30);
        let (osrp, fake) = open_fake(config);
        assert_eq!(state(&fake).cfg_inputs[&3].chaos, None);
        osrp.controller.set_power(&[true]);
        wait_until("the relay", || {
            state(&fake).outputs.get(&5) == Some(&Level::High)
        });
        state(&fake).set_input(3, Level::Low);
        assert!(matches!(
            pressed(&osrp),
            TrackEvent::StartButton { button: 0, .. }
        ));
        assert!(!state(&fake).chaos_stands());
        assert_eq!(state(&fake).outputs.get(&5), Some(&Level::High));
        osrp.controller.close();
    }

    #[test]
    fn a_chaos_button_that_is_a_start_button_too_still_cuts_the_power() {
        let mut config = config();
        config.start_buttons = vec![Input {
            number: 2,
            active: Level::Low,
        }];
        config.start_hold = Duration::from_millis(30);
        let (osrp, fake) = open_fake(config);
        osrp.controller.set_power(&[true]);
        wait_until("the relay", || {
            state(&fake).outputs.get(&5) == Some(&Level::High)
        });
        state(&fake).set_input(2, Level::Low);
        assert!(matches!(pressed(&osrp), TrackEvent::Chaos { .. }));
        assert!(state(&fake).chaos_stands());
        assert_eq!(state(&fake).outputs.get(&5), Some(&Level::Low));
        assert!(matches!(
            pressed(&osrp),
            TrackEvent::StartButton { button: 0, .. }
        ));
        osrp.controller.close();
    }

    #[test]
    fn start_finish_as_the_exit_of_the_refuel_zone_reports_both() {
        let mut config = config();
        let on_pin = |number| Input {
            number,
            active: Level::Low,
        };
        config.lanes[0].refuel = Some(slotpilot_cc_wiring::RefuelInputs::Zone {
            entry: on_pin(3),
            exit: on_pin(1),
        });
        let (osrp, fake) = open_fake(config);
        state(&fake).set_input(3, Level::Low);
        assert!(matches!(
            pressed(&osrp),
            TrackEvent::RefuelEnter { lane: 0, .. }
        ));
        state(&fake).set_input(1, Level::Low);
        let TrackEvent::RefuelExit { lane: 0, at } = pressed(&osrp) else {
            panic!("the exit first");
        };
        assert_eq!(pressed(&osrp), TrackEvent::Pass { lane: 0, at });
        osrp.controller.close();
    }

    #[test]
    fn a_ready_button_pressed_is_reported_and_cuts_no_power() {
        let mut config = config();
        config.ready_buttons = vec![slotpilot_cc_wiring::ReadyButton {
            input: Input {
                number: 3,
                active: Level::Low,
            },
            lane: 0,
        }];
        let (osrp, fake) = open_fake(config);
        assert_eq!(state(&fake).cfg_inputs[&3].chaos, None);
        osrp.controller.set_power(&[true]);
        wait_until("the relay", || {
            state(&fake).outputs.get(&5) == Some(&Level::High)
        });
        state(&fake).set_input(3, Level::Low);
        assert!(matches!(pressed(&osrp), TrackEvent::Ready { lane: 0, .. }));
        assert!(!state(&fake).chaos_stands());
        assert_eq!(state(&fake).outputs.get(&5), Some(&Level::High));
        osrp.controller.close();
    }

    #[test]
    fn an_unreadable_event_counts_as_lost_and_blocks_nothing() {
        let (osrp, fake) = open_fake(config());
        state(&fake).push_event(vec!["IN".into(), "0".into(), "L".into(), "5".into()]);
        state(&fake).set_input(1, Level::Low);
        assert!(matches!(pressed(&osrp), TrackEvent::Pass { lane: 0, .. }));
        let last = state(&fake).last();
        wait_until("the acknowledgement", || state(&fake).acked >= last);
        let reported: Vec<InputEvent> = osrp.inputs.try_iter().collect();
        assert!(
            reported.contains(&InputEvent::EventsLost { count: 1 }),
            "{reported:?}"
        );
        osrp.controller.close();
    }

    #[test]
    fn a_configuration_still_in_force_is_kept() {
        let (osrp, fake) = open_fake(config());
        let id = state(&fake).cfg.clone();
        // Another start of the host (no BYE): a new connection.
        drop(osrp.connection);
        let fake2 = fake.clone();
        std::mem::forget(osrp.controller);
        state(&fake).received.clear();
        let device = FakeDevice::connect(&fake2).unwrap();
        let osrp = start(device, config(), Options::default()).unwrap();
        assert_eq!(state(&fake).cfg, id);
        assert!(state(&fake).received_starting("CFG").is_empty());
        osrp.controller.close();
    }

    #[test]
    fn events_from_before_this_host_started_are_not_passed_on() {
        let (device, fake) = FakeDevice::new();
        let osrp = start(device, config(), Options::default()).unwrap();
        // The service stops without BYE, and cars pass while it is away.
        drop(osrp.connection);
        std::mem::forget(osrp.controller);
        {
            let mut fake = state(&fake);
            fake.cut();
            fake.set_input(1, Level::Low);
            fake.set_input(1, Level::High);
            fake.received.clear();
        }
        // Started again, it finds its configuration still in force.
        let device = FakeDevice::connect(&fake).unwrap();
        let osrp = start(device, config(), Options::default()).unwrap();
        assert!(state(&fake).received_starting("CFG").is_empty());
        let buffered = state(&fake).last();
        wait_until("the events from before", || state(&fake).acked >= buffered);
        assert_eq!(
            osrp.connection
                .events
                .recv_timeout(Duration::from_millis(200)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        state(&fake).set_input(1, Level::Low);
        assert!(matches!(pressed(&osrp), TrackEvent::Pass { lane: 0, .. }));
        osrp.controller.close();
    }

    #[test]
    fn a_break_is_bridged_unseen() {
        let (osrp, fake) = open_fake(config());
        osrp.controller.set_power(&[true]);
        wait_until("the relay", || {
            state(&fake).outputs.get(&5) == Some(&Level::High)
        });
        let hellos = state(&fake).hellos;
        state(&fake).cut();
        state(&fake).set_input(1, Level::Low);
        assert!(matches!(pressed(&osrp), TrackEvent::Pass { lane: 0, .. }));
        assert!(state(&fake).hellos > hellos);
        assert_eq!(osrp.controller.ended(), None);
        // No configuration again, and nothing switched off.
        assert_eq!(state(&fake).received_starting("CFG BEGIN").len(), 1);
        assert_eq!(state(&fake).outputs.get(&5), Some(&Level::High));
        osrp.controller.close();
    }

    /// Quick timing, a silence noticed after 200 ms and `resume_within`
    /// to come back.
    fn quick(resume_within: Duration) -> Timing {
        let mut timing = Timing::default();
        timing.host.silence = Duration::from_millis(200);
        timing.host.ping_every = Duration::from_millis(50);
        timing.resume_within = resume_within;
        timing.retry_every = Duration::from_millis(10);
        timing
    }

    #[test]
    fn a_break_is_reported_until_the_events_are_handed_over() {
        let (device, fake) = FakeDevice::new();
        let again = fake.clone();
        let reachable = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let open = reachable.clone();
        let options = Options::new(quick(Duration::from_secs(10))).reopening(Box::new(move |_| {
            if !open.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(OpenError::NoAnswer);
            }
            FakeDevice::connect(&again).map_err(OpenError::Io)
        }));
        let osrp = start(device, config(), options).unwrap();
        assert_eq!(osrp.controller.interruption(), None);
        state(&fake).silent = true;
        wait_until("the break", || osrp.controller.interruption().is_some());
        assert!(osrp.controller.interruption().unwrap().events_kept);
        assert_eq!(osrp.controller.ended(), None);
        // A car passes meanwhile.
        {
            let mut fake = state(&fake);
            fake.cut();
            fake.silent = false;
            fake.set_input(1, Level::Low);
        }
        assert!(osrp.connection.events.try_recv().is_err());
        reachable.store(true, std::sync::atomic::Ordering::Relaxed);
        wait_until("the end of the break", || {
            osrp.controller.interruption().is_none()
        });
        // Handed over before the break counts as over.
        assert!(matches!(
            osrp.connection.events.try_recv(),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
        assert_eq!(osrp.controller.ended(), None);
        osrp.controller.close();
        assert_eq!(osrp.controller.interruption(), None);
    }

    #[test]
    fn an_attempt_to_connect_again_ends_with_the_time_to_come_back() {
        let (device, fake) = FakeDevice::new();
        let within = Duration::from_millis(500);
        // Each attempt blocks as long as it may, 3 s at most, as a TCP
        // connection to a device that is gone does.
        let options = Options::new(quick(within)).reopening(Box::new(move |until: Instant| {
            let left = until.saturating_duration_since(Instant::now());
            thread::sleep(left.min(Duration::from_secs(3)));
            Err(OpenError::NoAnswer)
        }));
        let osrp = start(device, config(), options).unwrap();
        state(&fake).cut();
        wait_until("the break", || osrp.controller.interruption().is_some());
        let since = osrp.controller.interruption().unwrap().since;
        wait_until("the end", || osrp.controller.ended().is_some());
        let took = since.elapsed();
        assert!(took >= within - Duration::from_millis(50), "{took:?}");
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert_eq!(osrp.controller.interruption(), None);
    }

    #[test]
    fn a_device_that_takes_connections_but_never_answers_ends_the_connection() {
        // Silent altogether, or talking but not answering `HELLO`.
        for silent in [true, false] {
            let (device, fake) = FakeDevice::new();
            let again = fake.clone();
            let mut timing = quick(Duration::from_millis(700));
            timing.startup = Duration::from_millis(900);
            let options = Options::new(timing).reopening(Box::new(move |_| {
                FakeDevice::connect(&again).map_err(OpenError::Io)
            }));
            let osrp = start(device, config(), options).unwrap();
            {
                let mut fake = state(&fake);
                if silent {
                    fake.silent = true;
                } else {
                    fake.mute.push("HELLO".into());
                }
                fake.cut();
            }
            wait_until("the end", || osrp.controller.ended().is_some());
            assert_eq!(osrp.controller.ended(), Some(not_back()), "{silent}");
        }
    }

    #[test]
    fn closing_and_a_connection_not_made_again_are_no_interruption() {
        let (device, fake) = FakeDevice::new();
        let osrp = start(device, config(), Options::default()).unwrap();
        state(&fake).cut();
        wait_until("the end", || {
            assert_eq!(osrp.controller.interruption(), None);
            osrp.controller.ended().is_some()
        });
    }

    #[test]
    fn another_device_is_left_without_bye() {
        let (device, fake) = FakeDevice::new();
        let result = start(device, config(), Options::default().expecting(Some("BEEF")));
        assert!(matches!(
            result,
            Err(OpenError::WrongDevice { ref expected, ref found }) if expected == "BEEF" && found == "F00D"
        ));
        assert!(state(&fake).received_starting("BYE").is_empty());
        assert!(state(&fake).received_starting("CFG").is_empty());
    }

    #[test]
    fn old_firmware_is_told_apart() {
        let (device, fake) = FakeDevice::new();
        state(&fake).old_firmware = true;
        let result = start(device, config(), Options::default());
        assert!(matches!(result, Err(OpenError::OldFirmware)));
    }

    #[test]
    fn a_pin_the_device_lacks_is_refused() {
        let (device, fake) = FakeDevice::new();
        state(&fake).pins.retain(|(pin, _, _)| *pin != 5);
        let result = start(device, config(), Options::default());
        assert!(matches!(
            result,
            Err(OpenError::Pin(5, PinProblem::NoSuchPin))
        ));
    }

    #[test]
    fn a_pin_the_device_cannot_set_up_so_is_named_as_input_or_output() {
        for (pin, problem) in [(1, PinProblem::NoPull), (5, PinProblem::NotOutput)] {
            let (device, fake) = FakeDevice::new();
            state(&fake).cannot.push(pin);
            let result = start(device, config(), Options::default());
            assert!(
                matches!(result, Err(OpenError::Pin(p, ref found)) if p == pin && *found == problem),
                "pin {pin}: {:?}",
                result.err()
            );
        }
        // Without a pull to make, only being an input is left.
        let (device, fake) = FakeDevice::new();
        state(&fake).pins[0].2 = "in,out".into();
        state(&fake).cannot.push(1);
        let result = start(device, config(), Options::default());
        assert!(
            matches!(result, Err(OpenError::Pin(1, PinProblem::NotInput))),
            "{:?}",
            result.err()
        );
    }

    #[test]
    fn chaos_switches_the_power_off_until_it_is_released() {
        let (osrp, fake) = open_fake(config());
        osrp.controller.set_power(&[true]);
        wait_until("the relay", || {
            state(&fake).outputs.get(&5) == Some(&Level::High)
        });
        state(&fake).set_input(2, Level::Low);
        assert_eq!(state(&fake).outputs.get(&5), Some(&Level::Low));
        assert!(matches!(
            pressed(&osrp),
            TrackEvent::Chaos { lanes, .. } if lanes.is_empty()
        ));
        // The host knows the relay is off and switches it on again once
        // the button is released.
        state(&fake).set_input(2, Level::High);
        wait_until("the relay again", || {
            state(&fake).outputs.get(&5) == Some(&Level::High)
        });
        osrp.controller.close();
    }

    /// A device time past half of the 32-bit µs counter, as of a device
    /// that ran for 50 minutes before this host connected.
    const LONG_RUNNING_US: u64 = 3_000_000_000;

    /// A device that has run long and answers `IO` before it sends its
    /// first tick.
    fn long_running_fake() -> (FakeDevice, Arc<Mutex<FakeState>>) {
        let (device, fake) = FakeDevice::new();
        {
            let mut fake = state(&fake);
            fake.now = LONG_RUNNING_US;
            fake.no_ticks = true;
        }
        (device, fake)
    }

    #[test]
    fn levels_read_before_the_first_device_time_do_not_set_the_clock() {
        let (device, fake) = long_running_fake();
        let osrp = start(device, config(), Options::default()).unwrap();
        assert!(!state(&fake).received_starting("IO").is_empty());
        state(&fake).no_ticks = false;
        let long_running = Timestamp::from_duration(Duration::from_micros(LONG_RUNNING_US));
        wait_until("the device time", || osrp.controller.now() >= long_running);
        state(&fake).set_input(1, Level::Low);
        match pressed(&osrp) {
            TrackEvent::Pass { lane: 0, at } => assert!(at >= long_running, "{at:?}"),
            other => panic!("not a pass: {other:?}"),
        }
        osrp.controller.close();
    }

    #[test]
    fn an_input_change_that_brings_the_first_device_time_counts() {
        let (device, fake) = long_running_fake();
        // No PING answer either: the change is the first device time.
        state(&fake).mute.push("PING".into());
        let mut timing = Timing::default();
        timing.host.response = Duration::from_millis(300);
        let osrp = start(device, config(), Options::new(timing)).unwrap();
        state(&fake).set_input(1, Level::Low);
        let long_running = Timestamp::from_duration(Duration::from_micros(LONG_RUNNING_US));
        match pressed(&osrp) {
            TrackEvent::Pass { lane: 0, at } => assert!(at >= long_running, "{at:?}"),
            other => panic!("not a pass: {other:?}"),
        }
        assert!(osrp.controller.now() >= long_running);
        osrp.controller.close();
    }

    #[test]
    fn a_restart_of_the_device_ends_the_connection() {
        let (osrp, fake) = open_fake(config());
        state(&fake).crash();
        wait_until("the end", || osrp.controller.ended().is_some());
        assert!(matches!(osrp.controller.ended(), Some(Ended::Failed(_))));
    }

    #[test]
    fn a_silent_device_breaks_and_the_connection_ends() {
        let (device, fake) = FakeDevice::new();
        let mut timing = Timing::default();
        timing.host.silence = Duration::from_millis(300);
        timing.resume_within = Duration::from_millis(500);
        let osrp = start(device, config(), Options::new(timing)).unwrap();
        state(&fake).silent = true;
        wait_until("the end", || osrp.controller.ended().is_some());
    }

    fn managed() -> (Osrp, Arc<Mutex<FakeState>>) {
        let (device, fake) = FakeDevice::new();
        {
            let mut fake = state(&fake);
            fake.caps = vec!["io".into(), "settings".into(), "update max=4096".into()];
            fake.settings = vec![
                "brightness int min=0 max=100 step=10 value=60"
                    .split(' ')
                    .map(str::to_owned)
                    .collect(),
                vec![
                    "wifi_ssid".into(),
                    "text".into(),
                    "max=32".into(),
                    "value=Basement".into(),
                    "restart=1".into(),
                ],
            ];
        }
        let again = fake.clone();
        let options = Options::default()
            .reopening(Box::new(move |_| {
                FakeDevice::connect(&again).map_err(OpenError::Io)
            }))
            .over(Transport::Serial);
        let osrp = manage(device, options).unwrap();
        (osrp, fake)
    }

    #[test]
    fn managing_configures_nothing_and_changes_settings() {
        let (osrp, fake) = managed();
        assert!(state(&fake).received_starting("CFG").is_empty());
        assert!(state(&fake).received_starting("OUT").is_empty());
        let settings = osrp.controller.known_settings().unwrap();
        assert_eq!(settings.len(), 2);
        let restart = osrp
            .controller
            .change_settings(&[("brightness".into(), "80".into())], None)
            .unwrap();
        assert!(!restart);
        let restart = osrp
            .controller
            .change_settings(&[("wifi_ssid".into(), "Track".into())], None)
            .unwrap();
        assert!(restart);
        assert!(matches!(
            osrp.controller
                .change_settings(&[("brightness".into(), "500".into())], None),
            Err(SettingsError::Value(..))
        ));
        osrp.controller.set_name("Basement", None).unwrap();
        assert_eq!(state(&fake).name, "Basement");
        osrp.controller.close();
        assert_eq!(state(&fake).received_starting("BYE").len(), 1);
    }

    #[test]
    fn the_clock_of_a_managed_device_follows_it_through_a_restart() {
        let (device, fake) = FakeDevice::new();
        state(&fake).now = LONG_RUNNING_US;
        let again = fake.clone();
        let options = Options::default().reopening(Box::new(move |_| {
            FakeDevice::connect(&again).map_err(OpenError::Io)
        }));
        let osrp = manage(device, options).unwrap();
        let long_running = Timestamp::from_duration(Duration::from_micros(LONG_RUNNING_US));
        wait_until("the device time", || osrp.controller.now() >= long_running);
        // A new boot: the device's clock begins again near 0.
        state(&fake).crash();
        wait_until("the restart", || osrp.controller.restarts() == 1);
        wait_until("the new device time", || {
            osrp.controller.now() < long_running
        });
        let after = osrp.controller.now();
        wait_until("time going on", || osrp.controller.now() > after);
        osrp.controller.close();
    }

    #[test]
    fn a_restart_that_ends_the_connection_sends_nothing_after_it() {
        let (osrp, fake) = managed();
        let boot = state(&fake).boot.clone();
        osrp.controller.restart_and_close(None).unwrap();
        wait_until("the restart", || state(&fake).boot != boot);
        wait_until("the end", || osrp.controller.ended().is_some());
        osrp.controller.close();
        assert_eq!(osrp.controller.ended(), Some(Ended::Closed));
        let fake = state(&fake);
        assert_eq!(fake.connections, 1, "not connected again");
        assert_eq!(fake.received.last().map(String::as_str), Some("RESTART"));
    }

    #[test]
    fn a_guard_that_says_no_keeps_a_command_back() {
        let (osrp, fake) = managed();
        let no: Guard = Arc::new(|| false);
        assert!(matches!(
            osrp.controller.set_name("X", Some(no)),
            Err(SettingsError::Request(RequestError::NotNow))
        ));
        assert!(state(&fake).received_starting("NAME").is_empty());
        osrp.controller.close();
    }

    #[test]
    fn a_device_with_a_foreign_configuration_is_left_without_bye() {
        let (osrp, fake) = open_fake(config());
        drop(osrp.connection);
        std::mem::forget(osrp.controller);
        state(&fake).cfg = Some("other".into());
        let device = FakeDevice::connect(&fake).unwrap();
        let osrp = manage(device, Options::default()).unwrap();
        assert_eq!(osrp.controller.hello().cfg.as_deref(), Some("other"));
        osrp.controller.close();
        assert!(state(&fake).received_starting("BYE").is_empty());
    }

    #[test]
    fn a_firmware_update_runs_on_trial_until_kept() {
        let (osrp, fake) = managed();
        state(&fake).image_firmware = Some("0.2.0".into());
        let image: Vec<u8> = (0..1000u32).map(|i| i as u8).collect();
        let mut steps = Vec::new();
        osrp.controller
            .update(&image, None, &mut |progress| steps.push(progress))
            .unwrap();
        assert_eq!(steps.last(), Some(&UpdateProgress::Applying));
        // The device restarts: the managed connection goes on with it.
        wait_until("the new firmware", || {
            osrp.controller
                .shared
                .lock()
                .hello
                .as_ref()
                .unwrap()
                .firmware
                == "0.2.0"
        });
        assert_eq!(osrp.controller.hello().trial, Some(true));
        osrp.controller.watch_events();
        wait_until("KEPT", || osrp.controller.kept());
        assert!(!state(&fake).trial);
        osrp.controller.close();
    }

    /// A port that notes what the connection does with it: the lines
    /// written, and `idle` for a read without news.
    struct Noted(FakeDevice, Arc<Mutex<Vec<String>>>);

    impl Read for Noted {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let read = self.0.read(buffer);
            if read.is_err() {
                self.1.lock().unwrap().push("idle".into());
            }
            read
        }
    }

    impl Write for Noted {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let line = String::from_utf8_lossy(bytes).into_owned();
            self.1.lock().unwrap().push(line);
            self.0.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }

    /// What `Noted` noted, in order.
    type Notes = Arc<Mutex<Vec<String>>>;

    /// The device of `managed` on a port that notes what is done with it.
    fn managed_noted() -> (Osrp, Arc<Mutex<FakeState>>, Notes) {
        let (device, fake) = FakeDevice::new();
        state(&fake).caps = vec!["io".into(), "update max=65536".into()];
        let noted = Arc::new(Mutex::new(Vec::new()));
        let port = Noted(device, noted.clone());
        let osrp = manage(port, Options::default().over(Transport::Serial)).unwrap();
        (osrp, fake, noted)
    }

    #[test]
    fn a_block_goes_out_as_soon_as_the_one_before_is_answered() {
        let (osrp, fake, noted) = managed_noted();
        let image = vec![0x5A; 20_000];
        osrp.controller.update(&image, None, &mut |_| {}).unwrap();
        let noted = noted.lock().unwrap();
        let data = |line: &String| line.contains("UPDATE DATA");
        let first = noted.iter().position(data).unwrap();
        let last = noted.iter().rposition(data).unwrap();
        let blocks = image.len().div_ceil(state(&fake).update_chunk);
        assert_eq!(
            noted[first..=last].iter().filter(|l| data(l)).count(),
            blocks
        );
        // No read of the port waited for news in between.
        let idle = noted[first..=last].iter().filter(|l| *l == "idle").count();
        assert_eq!(idle, 0);
        osrp.controller.close();
    }

    #[test]
    fn a_long_update_leaves_room_for_the_pings() {
        let (osrp, _fake, noted) = managed_noted();
        let begun = Instant::now();
        // Slow enough for a ping to fall due meanwhile.
        let slow: Guard = Arc::new(|| {
            thread::sleep(Duration::from_millis(15));
            true
        });
        osrp.controller
            .update(&vec![0x5A; 14_400], Some(slow), &mut |_| {})
            .unwrap();
        let took = begun.elapsed();
        let noted = noted.lock().unwrap();
        let data = |line: &String| line.contains("UPDATE DATA");
        let first = noted.iter().position(data).unwrap();
        let last = noted.iter().rposition(data).unwrap();
        assert!(took >= Duration::from_millis(1_100), "{took:?}");
        assert!(noted[first..=last].iter().any(|l| l.contains("PING")));
        osrp.controller.close();
    }

    #[test]
    fn a_block_refused_is_the_last_one_sent() {
        let (osrp, fake, _noted) = managed_noted();
        let asked = std::sync::atomic::AtomicUsize::new(0);
        // `BEGIN` and two blocks, then no more.
        let guard: Guard =
            Arc::new(move || asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 3);
        assert!(matches!(
            osrp.controller
                .update(&vec![0x5A; 14_400], Some(guard), &mut |_| {}),
            Err(SettingsError::Request(RequestError::NotNow))
        ));
        assert_eq!(state(&fake).received_starting("UPDATE DATA").len(), 2);
        // The device refuses the next one: it knows of no update.
        let guard: Guard = {
            let fake = fake.clone();
            Arc::new(move || {
                let mut fake = state(&fake);
                if fake.received_starting("UPDATE DATA").len() == 4 {
                    fake.caps.retain(|cap| !cap.starts_with("update"));
                }
                true
            })
        };
        assert!(matches!(
            osrp.controller
                .update(&vec![0x5A; 14_400], Some(guard), &mut |_| {}),
            Err(SettingsError::Request(RequestError::Refused(..)))
        ));
        thread::sleep(Duration::from_millis(50));
        assert_eq!(state(&fake).received_starting("UPDATE DATA").len(), 5);
        assert!(state(&fake).received_starting("UPDATE END").is_empty());
        osrp.controller.close();
    }

    #[test]
    fn no_firmware_update_over_the_network() {
        let (device, fake) = FakeDevice::new();
        state(&fake).caps = vec!["io".into(), "update max=4096".into()];
        let osrp = manage(device, Options::default().over(Transport::Tcp)).unwrap();
        assert!(matches!(
            osrp.controller.update(&[1, 2, 3], None, &mut |_| {}),
            Err(SettingsError::NotSerial)
        ));
        osrp.controller.close();
    }
}
