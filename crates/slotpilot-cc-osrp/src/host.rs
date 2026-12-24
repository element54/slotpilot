//! The host's side of OSRP as a state machine without I/O: it is told the
//! time, the lines that came and when the connection came up or went down,
//! and says which lines to send and what happened. [`device`](crate::device)
//! runs it on a byte stream; the session vectors' test runs it on a
//! simulated clock.
//!
//! What it does on every connection (section 4.1): greets the device and
//! checks its `uid`; reads its capabilities and pins once per start of the
//! device; configures it unless the `cfg` it reports is the id of this
//! host's configuration; then switches off with `OUT` what is wanted off,
//! takes in the events with `START` (again after a gap, or a tick that
//! shows one), reads the levels with `IO` once it has taken in the events
//! up to the `last` of its `HELLO` and after `LOST`, and only then drives
//! outputs away from their `off` level. It acknowledges what it took in at
//! once, sends a `PING` every second for the clock, and gives a response
//! up after 3 s without a line of it (never sending the command again,
//! but `HELLO` to read the state again) and the connection after 3 s
//! without a valid line.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slotpilot_cc_wiring::Level;

use crate::cfg::{PinProblem, Setup};
use crate::line::{Kind, Line};
use crate::message::{
    Cap, Command, Event, FromDevice, Hello, HelloError, MAJOR, Pin, Pull, Reply, field, level_line,
    number,
};

/// Timeouts and intervals of the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostTiming {
    /// How long a response may go without a line before it counts as
    /// lost (section 2).
    pub response: Duration,
    /// How long without a valid line before the connection counts as
    /// broken (section 4.1).
    pub silence: Duration,
    /// How often a `PING` goes out for a clock sample.
    pub ping_every: Duration,
    /// How long after an `OUT` refused with `chaos` it is tried again.
    pub chaos_retry: Duration,
}

impl Default for HostTiming {
    fn default() -> HostTiming {
        HostTiming {
            response: Duration::from_secs(3),
            silence: Duration::from_secs(3),
            ping_every: Duration::from_secs(1),
            chaos_retry: Duration::from_secs(1),
        }
    }
}

/// Works out the configuration from the device's pins.
pub type Planner = Box<dyn Fn(&[Pin]) -> Result<Setup, (u8, PinProblem)> + Send>;

/// What the host does with the device.
pub enum Mode {
    /// Runs a track: configures the device as the planner says, takes in
    /// its events and switches its outputs.
    Race(Planner),
    /// Only shows and changes what the device is: no configuration, no
    /// outputs; settings read after every `HELLO`; events (`START`) only
    /// once asked for with [`Host::watch_events`], e.g. to see `KEPT`.
    Manage,
}

/// Says whether a request may go to the device now, asked right before.
pub type Guard = Arc<dyn Fn() -> bool + Send + Sync>;

/// A response: its data lines and the fields of its final `OK`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// The words of each data line.
    pub data: Vec<Vec<String>>,
    /// The fields after `OK`.
    pub fields: Vec<String>,
}

/// Why a request got no `OK`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestError {
    /// The device answered `ERR`: its code and text.
    Refused(String, Option<String>),
    /// No response came (section 2); the command is never sent again.
    NoAnswer,
    /// The connection ended, or broke while waiting.
    Closed,
    /// The request's guard said no right before it was sent.
    NotNow,
}

impl std::fmt::Display for RequestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RequestError::Refused(code, Some(text)) => {
                write!(f, "the device refused: {code} ({text})")
            }
            RequestError::Refused(code, None) => write!(f, "the device refused: {code}"),
            RequestError::NoAnswer => write!(f, "the device did not answer"),
            RequestError::Closed => write!(f, "the connection has ended"),
            RequestError::NotNow => write!(f, "not now"),
        }
    }
}

impl std::error::Error for RequestError {}

/// Why the host cannot go on with the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Another device answered than the one wanted; left without `BYE`.
    WrongDevice { expected: String, found: String },
    /// A firmware of the protocol before this one (it answers `HELLO`
    /// with `session=`); it must be updated over USB.
    OldFirmware,
    /// The device speaks another major version.
    Incompatible(String),
    /// The device lacks a capability the host needs.
    Missing(&'static str),
    /// A pin of the wiring does not fit the device.
    Pin(u8, PinProblem),
    /// The device refused a command the host cannot do without.
    Refused {
        command: String,
        code: String,
        text: Option<String>,
    },
    /// An answer made no sense.
    Malformed(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::WrongDevice { expected, found } => {
                write!(f, "device {found} answered instead of {expected}")
            }
            Failure::OldFirmware => write!(
                f,
                "the device runs a firmware of an older OSRP; update it over USB"
            ),
            Failure::Incompatible(proto) => {
                write!(f, "the device speaks OSRP {proto}, not {MAJOR}.x")
            }
            Failure::Missing(cap) => write!(f, "the device lacks the capability {cap}"),
            Failure::Pin(pin, problem) => {
                let why = match problem {
                    PinProblem::NoSuchPin => "does not exist",
                    PinProblem::NotInput => "cannot be an input",
                    PinProblem::NotOutput => "cannot be an output",
                    PinProblem::Twice => "is wired as an input and an output",
                    PinProblem::NoPull => "cannot be pulled so",
                };
                write!(f, "pin {pin} {why}")
            }
            Failure::Refused {
                command,
                code,
                text,
            } => match text {
                Some(text) => write!(f, "the device refused {command}: {code} ({text})"),
                None => write!(f, "the device refused {command}: {code}"),
            },
            Failure::Malformed(what) => write!(f, "the device answered nonsense: {what}"),
        }
    }
}

impl std::error::Error for Failure {}

/// What happened, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// Send this line.
    Send(Line),
    /// The device answered `HELLO` (and is the one wanted).
    Hello(Hello),
    /// The device restarted since the host last saw it: a new `boot`, or
    /// a `last` below the events taken in. Its clock is new; the host
    /// begins afresh.
    Restarted,
    /// The configuration of this host came into force with `CFG END`
    /// (not when the device still had it).
    Configured,
    /// The connection is set up: configured, events taken in up to the
    /// `last` of `HELLO` and the levels read (a race), or the device read
    /// (managing). Once per connection.
    Ready,
    /// An event taken in, in order, each once.
    Event { seq: u32, event: Event },
    /// The levels `IO` gave, by pin.
    Levels(Vec<(u8, Level)>),
    /// A tick: the device clock now.
    Time(u64),
    /// A `PING` answered: sent at `sent`, read by the device at `device`
    /// µs, answered by `received`.
    Clock {
        sent: Instant,
        device: u64,
        received: Instant,
    },
    /// The settings were read (manage): the words of each data line.
    Settings(Vec<Vec<String>>),
    /// The answer to a request.
    Answer {
        ticket: u64,
        result: Result<Response, RequestError>,
    },
    /// The connection counts as broken: close it and connect again.
    Broken,
    /// The host cannot go on with this device; close the connection.
    Failed(Failure),
    /// Closing is done: `BYE` answered, or none was due.
    Closed,
}

/// What a command in flight is for.
#[derive(Debug, Clone)]
enum What {
    Hello,
    Caps,
    Pins,
    CfgBegin,
    CfgLine(usize),
    CfgEnd,
    Start,
    Out(Vec<(u8, Level)>),
    Io,
    Ping,
    Settings,
    Bye,
    Request(u64),
}

struct Pending {
    number: u16,
    what: What,
    /// The command for messages, see [`Command::described`].
    command: String,
    sent_at: Instant,
    /// When the last line of its response came, or it was sent.
    last_line: Instant,
    /// `WAIT` came: no limit until its final line.
    waiting: bool,
    data: Vec<Vec<String>>,
}

struct Request {
    ticket: u64,
    command: Command,
    guard: Option<Guard>,
}

/// The host's side of one device.
pub struct Host {
    mode: Mode,
    /// The device wanted, by `uid` (any case).
    uid: Option<String>,
    timing: HostTiming,

    // The connection.
    up: bool,
    next_number: u16,
    last_valid: Instant,
    /// Whether a valid line came on this connection.
    heard: bool,
    pending: Option<Pending>,
    /// `HELLO` is due (a new connection, or a response lost).
    need_hello: bool,
    /// The device's answer to the latest `HELLO` on this connection.
    hello: Option<Hello>,
    ready: bool,
    failed: bool,
    closing: Option<Instant>,

    // What is known of this start of the device.
    boot: Option<String>,
    caps: Option<Vec<Cap>>,
    pins: Option<Vec<Pin>>,
    /// The last event taken in; `None` until the first `START` answers.
    taken: Option<u32>,
    acked: u32,
    /// The configuration the device has in force, as far as known.
    device_cfg: Option<String>,

    // Race.
    setup: Option<Setup>,
    id: Option<String>,
    /// Lines of the configuration answered so far (`None`: not begun).
    cfg_step: Option<usize>,
    started: bool,
    start_answered: bool,
    need_start: bool,
    caught_up: bool,
    need_io: bool,
    /// The output levels wanted; an output not here is wanted off.
    wanted: BTreeMap<u8, Level>,
    /// The output levels known, as last set or read.
    known: BTreeMap<u8, Level>,
    /// The input levels known.
    inputs: BTreeMap<u8, Level>,
    chaos_retry_at: Option<Instant>,

    // Manage.
    settings_due: bool,
    watch_events: bool,

    last_ping: Option<Instant>,
    requests: VecDeque<Request>,
    next_ticket: u64,
    notes: VecDeque<Note>,
}

impl Host {
    /// A host in `mode` for the device with `uid`, if one is wanted; not
    /// connected yet.
    pub fn new(mode: Mode, uid: Option<&str>, timing: HostTiming, now: Instant) -> Host {
        Host {
            mode,
            uid: uid.map(str::to_owned),
            timing,
            up: false,
            next_number: 1,
            last_valid: now,
            heard: false,
            pending: None,
            need_hello: false,
            hello: None,
            ready: false,
            failed: false,
            closing: None,
            boot: None,
            caps: None,
            pins: None,
            taken: None,
            acked: 0,
            device_cfg: None,
            setup: None,
            id: None,
            cfg_step: None,
            started: false,
            start_answered: false,
            need_start: false,
            caught_up: false,
            need_io: false,
            wanted: BTreeMap::new(),
            known: BTreeMap::new(),
            inputs: BTreeMap::new(),
            chaos_retry_at: None,
            settings_due: false,
            watch_events: false,
            last_ping: None,
            requests: VecDeque::new(),
            next_ticket: 1,
            notes: VecDeque::new(),
        }
    }

    fn race(&self) -> bool {
        matches!(self.mode, Mode::Race(_))
    }

    /// What happened since the last call, in order.
    pub fn take_notes(&mut self) -> Vec<Note> {
        self.notes.drain(..).collect()
    }

    /// The device's answer to the latest `HELLO`, if any.
    pub fn hello(&self) -> Option<&Hello> {
        self.hello.as_ref()
    }

    /// The capabilities of the device, once read.
    pub fn caps(&self) -> Option<&[Cap]> {
        self.caps.as_deref()
    }

    /// The pins of the device, once read.
    pub fn pins(&self) -> Option<&[Pin]> {
        self.pins.as_deref()
    }

    /// The configuration, once worked out.
    pub fn setup(&self) -> Option<&Setup> {
        self.setup.as_ref()
    }

    /// The id of the configuration of this host, once worked out.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The configuration the device has in force, as far as known.
    pub fn device_cfg(&self) -> Option<&str> {
        self.device_cfg.as_deref()
    }

    /// The output levels known, as last set or read.
    pub fn outputs(&self) -> &BTreeMap<u8, Level> {
        &self.known
    }

    /// The last event taken in.
    pub fn taken(&self) -> Option<u32> {
        self.taken
    }

    /// Whether the connection is set up (see [`Note::Ready`]).
    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Whether a valid line came since the connection is up.
    pub fn heard(&self) -> bool {
        self.heard
    }

    /// Whether the connection is up.
    pub fn is_up(&self) -> bool {
        self.up
    }

    /// The output levels wanted: those not given are wanted off.
    pub fn want(&mut self, levels: BTreeMap<u8, Level>) {
        self.wanted = levels;
    }

    /// Takes in events with `START` also when managing, e.g. to see `KEPT`
    /// after an update.
    pub fn watch_events(&mut self) {
        self.watch_events = true;
    }

    /// Queues `command`; its answer comes as [`Note::Answer`] with the
    /// ticket returned. Sent once the connection is set up, never again.
    pub fn request(&mut self, command: Command, guard: Option<Guard>) -> u64 {
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        self.requests.push_back(Request {
            ticket,
            command,
            guard,
        });
        ticket
    }

    /// Sends what is due without running the timers, e.g. a request just
    /// queued; nothing while a command is in flight.
    pub fn send_due(&mut self, now: Instant) {
        self.drive(now);
    }

    /// Takes a request back that has not gone out yet; whether it was.
    pub fn cancel(&mut self, ticket: u64) -> bool {
        let before = self.requests.len();
        self.requests.retain(|request| request.ticket != ticket);
        self.requests.len() != before
    }

    /// Ends: `BYE` if this host's configuration is in force (race) or the
    /// device has none (managing), then [`Note::Closed`].
    pub fn close(&mut self, now: Instant) {
        if self.closing.is_none() {
            self.closing = Some(now);
        }
        self.fail_requests(RequestError::Closed);
        if !self.up || self.failed {
            return self.closed();
        }
        self.drive(now);
    }

    /// A new connection is up: greets the device.
    pub fn connected(&mut self, now: Instant) {
        self.up = true;
        self.next_number = 1;
        self.last_valid = now;
        self.heard = false;
        self.pending = None;
        self.need_hello = true;
        self.hello = None;
        self.ready = false;
        self.drive(now);
    }

    /// The connection is gone.
    pub fn disconnected(&mut self, now: Instant) {
        self.up = false;
        self.hello = None;
        self.ready = false;
        if let Some(Pending {
            what: What::Request(ticket),
            ..
        }) = self.pending.take()
        {
            self.notes.push_back(Note::Answer {
                ticket,
                result: Err(RequestError::Closed),
            });
        }
        self.fail_requests(RequestError::Closed);
        if self.closing.is_some() {
            self.closed();
        }
        let _ = now;
    }

    fn fail_requests(&mut self, error: RequestError) {
        for request in self.requests.drain(..) {
            self.notes.push_back(Note::Answer {
                ticket: request.ticket,
                result: Err(error.clone()),
            });
        }
    }

    fn closed(&mut self) {
        if !self.notes.iter().any(|note| *note == Note::Closed) {
            self.notes.push_back(Note::Closed);
        }
        self.closing = None;
        self.up = false;
        self.failed = true;
    }

    fn fail(&mut self, failure: Failure) {
        self.failed = true;
        self.notes.push_back(Note::Failed(failure));
    }

    /// Runs the timers and sends what is due.
    pub fn poll(&mut self, now: Instant) {
        if !self.up || self.failed {
            return;
        }
        if now.duration_since(self.last_valid) >= self.timing.silence {
            self.broken(now);
            return;
        }
        if let Some(pending) = &self.pending
            && !pending.waiting
            && now.duration_since(pending.last_line) >= self.timing.response
        {
            let pending = self.pending.take().expect("pending");
            self.lost(pending);
        }
        if let Some(since) = self.closing
            && now.duration_since(since) >= self.timing.response * 2
        {
            self.closed();
            return;
        }
        self.drive(now);
    }

    fn broken(&mut self, now: Instant) {
        self.disconnected(now);
        if !self.failed {
            self.notes.push_back(Note::Broken);
        }
    }

    /// A response was lost: never sent again; `HELLO` reads the state
    /// again (section 2).
    fn lost(&mut self, pending: Pending) {
        tracing::debug!("OSRP: no response to {}", pending.command);
        match pending.what {
            What::Request(ticket) => self.notes.push_back(Note::Answer {
                ticket,
                result: Err(RequestError::NoAnswer),
            }),
            What::Bye => {
                self.closed();
                return;
            }
            _ => {}
        }
        self.need_hello = true;
    }

    /// A line came, without its line end.
    pub fn receive(&mut self, now: Instant, bytes: &[u8]) {
        if !self.up || self.failed {
            return;
        }
        let Ok(line) = Line::parse_bytes(bytes) else {
            return;
        };
        if !line.kind.from_device() {
            return;
        }
        self.last_valid = now;
        self.heard = true;
        let Ok(message) = FromDevice::from_line(line) else {
            return;
        };
        match message {
            FromDevice::Reply { id, reply } => self.reply(now, id, reply),
            FromDevice::Event { seq, event } => self.event(seq, event),
            FromDevice::Tick { at, last } => {
                self.notes.push_back(Note::Time(at));
                if self.start_answered && self.taken.is_some_and(|taken| last > taken) {
                    self.need_start = true;
                }
            }
        }
        self.acknowledge();
        self.check_ready();
        self.drive(now);
    }

    fn acknowledge(&mut self) {
        if let Some(taken) = self.taken
            && taken > self.acked
        {
            self.acked = taken;
            self.notes
                .push_back(Note::Send(Line::new(Kind::Ack, Some(taken), Vec::new())));
        }
    }

    fn event(&mut self, seq: u32, event: Event) {
        let Some(taken) = self.taken else {
            return;
        };
        if seq <= taken {
            return;
        }
        if seq != taken + 1 {
            if self.start_answered {
                self.need_start = true;
            }
            return;
        }
        self.taken = Some(seq);
        match &event {
            Event::Input { pin, level, .. } => {
                self.inputs.insert(*pin, *level);
                let fired = self.setup.as_ref().is_some_and(|setup| {
                    setup.inputs.get(pin).and_then(|i| i.chaos) == Some(*level)
                });
                if fired {
                    // The device switched every output but those with
                    // `chaos=0` off (section 4.3).
                    let setup = self.setup.as_ref().expect("fired");
                    for output in setup.outputs.values().filter(|output| output.chaos) {
                        self.known.insert(output.pin, output.off);
                    }
                }
            }
            // An event that cannot be read may have been a change of an
            // input, a chaos one too: as after one lost.
            Event::Lost { .. } | Event::Unreadable(_) => {
                self.need_io = true;
                self.known.clear();
            }
            Event::Kept { .. } | Event::Unknown(_) => {}
        }
        self.notes.push_back(Note::Event { seq, event });
    }

    fn check_ready(&mut self) {
        if self.start_answered
            && let (Some(taken), Some(hello)) = (self.taken, &self.hello)
            && taken >= hello.last
        {
            self.caught_up = true;
        }
        if self.ready || self.hello.is_none() {
            return;
        }
        let ready = match self.mode {
            Mode::Race(_) => self.caught_up && !self.need_io && self.config_ok(),
            Mode::Manage => {
                self.caps.is_some() && !self.settings_due && (!self.watch_events || self.caught_up)
            }
        };
        if ready {
            self.ready = true;
            self.notes.push_back(Note::Ready);
        }
    }

    fn config_ok(&self) -> bool {
        self.id.is_some() && self.device_cfg == self.id
    }

    fn reply(&mut self, now: Instant, id: u16, reply: Reply) {
        let Some(pending) = &mut self.pending else {
            return;
        };
        // Late responses to commands given up are dropped (section 2).
        if pending.number != id {
            return;
        }
        pending.last_line = now;
        match reply {
            Reply::Data(words) if words.len() == 1 && words[0] == "WAIT" => {
                pending.waiting = true;
            }
            Reply::Data(words) => pending.data.push(words),
            Reply::Ok(fields) => {
                let pending = self.pending.take().expect("pending");
                self.answered(now, pending, Ok(fields));
            }
            Reply::Err { code, text, .. } => {
                let pending = self.pending.take().expect("pending");
                self.answered(now, pending, Err((code, text)));
            }
        }
    }

    fn refused(&mut self, pending: &Pending, code: String, text: Option<String>) {
        self.fail(Failure::Refused {
            command: pending.command.clone(),
            code,
            text,
        });
    }

    fn answered(
        &mut self,
        now: Instant,
        pending: Pending,
        result: Result<Vec<String>, (String, Option<String>)>,
    ) {
        match (pending.what.clone(), result) {
            (What::Hello, Ok(fields)) => self.greeted(fields),
            (What::Hello, Err((code, text))) => {
                if code == "unsupported" {
                    let proto = text.unwrap_or_else(|| "of another major version".into());
                    self.fail(Failure::Incompatible(proto));
                } else {
                    self.refused(&pending, code, text);
                }
            }
            (What::Caps, Ok(_)) => {
                let caps = pending
                    .data
                    .iter()
                    .filter_map(|words| Cap::from_words(words))
                    .collect();
                self.caps = Some(caps);
            }
            (What::Pins, Ok(_)) => {
                let mut pins: Vec<Pin> = pending
                    .data
                    .iter()
                    .filter_map(|words| Pin::from_words(words))
                    .collect();
                pins.sort_by_key(|pin| pin.id);
                self.pins = Some(pins);
            }
            (What::CfgBegin, Ok(_)) => self.cfg_step = Some(0),
            (What::CfgLine(index), Ok(_)) => self.cfg_step = Some(index + 1),
            (What::CfgEnd, Ok(_)) => {
                self.cfg_step = None;
                self.device_cfg = self.id.clone();
                // Outputs kept their levels, new ones are at off (section
                // 4.3): what is wanted off is switched off next.
                self.known.clear();
                self.notes.push_back(Note::Configured);
            }
            (What::CfgBegin | What::CfgLine(_) | What::CfgEnd, Err((code, text))) => {
                // The pin of the line and what it cannot do, should it be
                // refused `pin_cannot`.
                let pin = match &pending.what {
                    What::CfgLine(index) => self
                        .setup
                        .as_ref()
                        .and_then(|setup| setup.lines().get(*index).cloned())
                        .and_then(|line| match line {
                            Command::CfgIn(input) => {
                                // Offered as an input, so the pull asked
                                // is what it cannot make.
                                let pulled = input.pull != Pull::None
                                    && self
                                        .pins
                                        .iter()
                                        .flatten()
                                        .any(|pin| pin.id == input.pin && pin.input);
                                let cannot = if pulled {
                                    PinProblem::NoPull
                                } else {
                                    PinProblem::NotInput
                                };
                                Some((input.pin, cannot))
                            }
                            Command::CfgOut(output) => Some((output.pin, PinProblem::NotOutput)),
                            _ => None,
                        }),
                    _ => None,
                };
                match (pin, code.as_str()) {
                    (Some((pin, _)), "no_such_pin") => {
                        self.fail(Failure::Pin(pin, PinProblem::NoSuchPin))
                    }
                    (Some((pin, cannot)), "pin_cannot") => self.fail(Failure::Pin(pin, cannot)),
                    _ => self.refused(&pending, code, text),
                }
            }
            (What::Start, Ok(fields)) => {
                let Some(first) = field(&fields, "first").and_then(number::<u32>) else {
                    self.fail(Failure::Malformed("START answered without first=".into()));
                    return;
                };
                // Events before `first` were acknowledged (section 4.4).
                let before = first.saturating_sub(1);
                self.taken = Some(self.taken.map_or(before, |taken| taken.max(before)));
                self.acked = self.acked.max(before);
                self.start_answered = true;
            }
            (What::Out(levels), Ok(_)) => {
                for (pin, level) in levels {
                    self.known.insert(pin, level);
                }
            }
            (What::Out(levels), Err((code, _))) if code == "chaos" => {
                // A chaos input holds them off (section 4.3).
                if let Some(setup) = &self.setup {
                    for (pin, _) in levels {
                        if let Some(output) = setup.outputs.get(&pin) {
                            self.known.insert(pin, output.off);
                        }
                    }
                }
                self.chaos_retry_at = Some(now + self.timing.chaos_retry);
            }
            (What::Io, Ok(_)) => {
                let levels: Vec<(u8, Level)> = pending
                    .data
                    .iter()
                    .filter_map(|words| level_line(words))
                    .collect();
                for &(pin, level) in &levels {
                    if self
                        .setup
                        .as_ref()
                        .is_some_and(|setup| setup.outputs.contains_key(&pin))
                    {
                        self.known.insert(pin, level);
                    } else {
                        self.inputs.insert(pin, level);
                    }
                }
                self.need_io = false;
                self.notes.push_back(Note::Levels(levels));
            }
            (What::Ping, Ok(fields)) => {
                if let Some(device) = fields.first().and_then(|time| number(time)) {
                    self.notes.push_back(Note::Clock {
                        sent: pending.sent_at,
                        device,
                        received: now,
                    });
                }
            }
            (What::Settings, Ok(_)) => {
                self.settings_due = false;
                self.notes.push_back(Note::Settings(pending.data));
            }
            (What::Settings, Err(_)) => self.settings_due = false,
            (What::Bye, _) => {
                self.device_cfg = None;
                self.closed();
            }
            (What::Request(ticket), result) => {
                let result = result
                    .map(|fields| Response {
                        data: pending.data,
                        fields,
                    })
                    .map_err(|(code, text)| RequestError::Refused(code, text));
                self.notes.push_back(Note::Answer { ticket, result });
            }
            (_, Err((code, text))) => self.refused(&pending, code, text),
        }
    }

    fn greeted(&mut self, fields: Vec<String>) {
        let hello = match Hello::from_fields(&fields) {
            Ok(hello) => hello,
            Err(HelloError::OldFirmware) => return self.fail(Failure::OldFirmware),
            Err(HelloError::Malformed(what)) => return self.fail(Failure::Malformed(what)),
        };
        if hello.proto.0 != MAJOR {
            let proto = format!("{}.{}", hello.proto.0, hello.proto.1);
            return self.fail(Failure::Incompatible(proto));
        }
        if let Some(expected) = &self.uid
            && !expected.eq_ignore_ascii_case(&hello.uid)
        {
            // Another device: left without BYE, which switches nothing
            // there (section 4.1).
            let failure = Failure::WrongDevice {
                expected: expected.clone(),
                found: hello.uid.clone(),
            };
            return self.fail(failure);
        }
        let restarted = self.boot.as_ref().is_some_and(|boot| *boot != hello.boot)
            || self.taken.is_some_and(|taken| hello.last < taken);
        if self.boot.as_ref() != Some(&hello.boot) || restarted {
            self.caps = None;
            self.pins = None;
            self.taken = None;
            self.acked = 0;
        }
        if restarted {
            self.notes.push_back(Note::Restarted);
        }
        self.boot = Some(hello.boot.clone());
        self.device_cfg = hello.cfg.clone();
        self.cfg_step = None;
        self.started = false;
        self.start_answered = false;
        self.need_start = false;
        self.caught_up = false;
        self.need_io = self.race();
        self.known.clear();
        self.settings_due = !self.race();
        self.notes.push_back(Note::Hello(hello.clone()));
        self.hello = Some(hello);
    }

    fn has(&self, cap: &str) -> bool {
        self.caps
            .as_ref()
            .is_some_and(|caps| caps.iter().any(|c| c.name == cap))
    }

    /// Sends the next command if none is in flight.
    fn drive(&mut self, now: Instant) {
        if !self.up || self.failed || self.pending.is_some() {
            return;
        }
        if self.need_hello {
            self.need_hello = false;
            return self.send(now, What::Hello, Command::Hello);
        }
        if self.closing.is_some() {
            let bye = self.hello.is_some()
                && match self.mode {
                    Mode::Race(_) => self.config_ok(),
                    Mode::Manage => self.hello.as_ref().is_some_and(|h| h.cfg.is_none()),
                };
            if bye {
                return self.send(now, What::Bye, Command::Bye);
            }
            return self.closed();
        }
        if self.hello.is_none() {
            return;
        }
        // After a gap, START is the next command (section 4.4).
        if self.need_start {
            self.need_start = false;
            self.started = true;
            self.start_answered = false;
            return self.send(now, What::Start, Command::Start);
        }
        if self.caps.is_none() {
            return self.send(now, What::Caps, Command::Caps);
        }
        if self.pins.is_none() && (self.race() || self.has("io")) {
            if !self.has("io") {
                return self.fail(Failure::Missing("io"));
            }
            return self.send(now, What::Pins, Command::Pins);
        }
        match self.mode {
            Mode::Race(_) => {
                if let Some(next) = self.race_step(now) {
                    let (what, command) = next;
                    return self.send(now, what, command);
                }
                if self.failed {
                    return;
                }
            }
            Mode::Manage => {
                if self.settings_due {
                    if self.has("settings") {
                        return self.send(now, What::Settings, Command::Settings { key: None });
                    }
                    self.settings_due = false;
                }
                if self.watch_events && !self.started {
                    self.started = true;
                    return self.send(now, What::Start, Command::Start);
                }
                self.check_ready();
            }
        }
        if !self.ready {
            return;
        }
        while let Some(request) = self.requests.pop_front() {
            if request.guard.as_ref().is_some_and(|guard| !guard()) {
                self.notes.push_back(Note::Answer {
                    ticket: request.ticket,
                    result: Err(RequestError::NotNow),
                });
                continue;
            }
            return self.send(now, What::Request(request.ticket), request.command);
        }
        if self
            .last_ping
            .is_none_or(|at| now.duration_since(at) >= self.timing.ping_every)
        {
            self.last_ping = Some(now);
            self.send(now, What::Ping, Command::Ping);
        }
    }

    /// The next command of a race, if one is due.
    fn race_step(&mut self, now: Instant) -> Option<(What, Command)> {
        if self.setup.is_none() {
            let Mode::Race(planner) = &self.mode else {
                return None;
            };
            match planner(self.pins.as_deref().unwrap_or_default()) {
                Ok(setup) => {
                    self.id = Some(setup.id());
                    self.setup = Some(setup);
                }
                Err((pin, problem)) => {
                    self.fail(Failure::Pin(pin, problem));
                    return None;
                }
            }
        }
        let setup = self.setup.as_ref().expect("planned");
        if !self.config_ok() {
            let lines = setup.lines();
            return Some(match self.cfg_step {
                None => (What::CfgBegin, Command::CfgBegin),
                Some(index) if index < lines.len() => (What::CfgLine(index), lines[index].clone()),
                Some(_) => (
                    What::CfgEnd,
                    Command::CfgEnd {
                        id: self.id.clone().expect("planned"),
                    },
                ),
            });
        }
        // Switching off never waits (section 4.1).
        let off: Vec<(u8, Level)> = setup
            .outputs
            .values()
            .filter(|output| {
                self.wanted
                    .get(&output.pin)
                    .is_none_or(|w| *w == output.off)
            })
            .filter(|output| self.known.get(&output.pin) != Some(&output.off))
            .map(|output| (output.pin, output.off))
            .collect();
        if !off.is_empty() {
            return Some((What::Out(off.clone()), Command::Out(off)));
        }
        if !self.started {
            self.started = true;
            self.start_answered = false;
            return Some((What::Start, Command::Start));
        }
        if !self.caught_up {
            return None;
        }
        if self.need_io {
            return Some((What::Io, Command::Io));
        }
        // Away from off only after the events up to HELLO's last, so that
        // a chaos input that fired meanwhile is seen (section 4.1), and
        // not while one stands at its level.
        let chaos_stands = setup
            .chaos_inputs()
            .any(|(pin, level)| self.inputs.get(&pin) == Some(&level));
        let retry_due = self.chaos_retry_at.is_none_or(|at| now >= at);
        if !chaos_stands && retry_due {
            let on: Vec<(u8, Level)> = setup
                .outputs
                .values()
                .filter_map(|output| {
                    let wanted = *self.wanted.get(&output.pin)?;
                    (wanted != output.off && self.known.get(&output.pin) != Some(&wanted))
                        .then_some((output.pin, wanted))
                })
                .collect();
            if !on.is_empty() {
                self.chaos_retry_at = None;
                return Some((What::Out(on.clone()), Command::Out(on)));
            }
        }
        None
    }

    fn send(&mut self, now: Instant, what: What, command: Command) {
        let number = self.next_number;
        self.next_number = self.next_number.checked_add(1).unwrap_or(1);
        let line = command.line(number);
        self.pending = Some(Pending {
            number,
            what,
            command: command.described(),
            sent_at: now,
            last_line: now,
            waiting: false,
            data: Vec::new(),
        });
        self.notes.push_back(Note::Send(line));
    }
}
