//! The connection to a Control Unit over any [`Transport`]: the lock-step
//! poll loop on a thread of its own, and the controller the service holds.
//!
//! The Control Unit only ever answers, so the loop keeps exactly one
//! request open: a command waiting in the queue, a press of the start key
//! the [`Starter`] wants, else a poll (`?`). An answer, or a second
//! without one, lets the next request go. A poll gives the oldest pass the
//! Control Unit holds, else its status. What the answers mean goes to the
//! service as track events:
//!
//! - a pass of car 1 to 6 at the finish line is a pass (and a leave at
//!   once) on lane 0 to 5, one at a check lane's timing point (sensor
//!   group 2 or 3) a sector; the ghost car (7) and the pace car (8) are
//!   left out. The Control Unit may hand out the same pass twice, so one
//!   with the same car, sensor and time as the last of that car and
//!   sensor is dropped.
//! - the status's start lights as red lights, lights out and false starts
//!   ([`Lamps`]), and a press of the start key at the track as a key;
//! - its fuel mode switch (once it stood for a moment, as switching
//!   passes through the other positions), each car's fuel and the pit
//!   lane flags, when they change and once at first.
//!
//! An answer to an earlier request that comes late is still read for what
//! it says. The times come from [`CuClock`].

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{
    Connection, Controller, ControllerInfo, Drive, Features, FuelMode, Interruption,
    InterruptionFlag, Key as TrackKey, TrackEvent,
};
use slotpilot_cc_wiring::Ended;
use slotpilot_core::{LockExt, Timestamp};

use crate::clock::{CuClock, Jump};
use crate::codec::{Key, Program, Reply, Request, Status, Timer, Version, parse};
use crate::lights::{Lamps, LightChange, PRESS_WAIT, Starter};
use crate::link::Transport;

/// The Control Unit's name in the log.
const NAME: &str = "Control Unit";

/// The cars that are lanes: 1 to 6 (7 is the ghost car, 8 the pace car).
pub const LANES: u8 = 6;

/// The most commands waiting; more are dropped.
const MAX_QUEUED: usize = 64;

/// How the connection is timed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// How long an answer may take.
    pub answer: Duration,
    /// How many requests in a row may go unanswered before the connection
    /// counts as lost.
    pub missed: u32,
    /// The pause after each answer.
    pub gap: Duration,
    /// How long a press of the start key may take to show in the status.
    pub press_wait: Duration,
    /// How long the fuel mode switch must stand before it counts.
    pub mode_settle: Duration,
    /// How often the version is asked on opening.
    pub version_tries: u32,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            answer: Duration::from_secs(1),
            missed: 3,
            gap: Duration::from_millis(5),
            press_wait: PRESS_WAIT,
            mode_settle: Duration::from_millis(250),
            version_tries: 3,
        }
    }
}

/// How a connection is made.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub timing: Timing,
    /// What tells this Control Unit apart where it is connected (see
    /// [`ControllerInfo::device_id`]).
    pub device_id: Option<String>,
}

/// Why a Control Unit could not be opened.
#[derive(Debug)]
pub enum OpenError {
    /// The serial port could not be opened.
    Port(serialport::Error),
    /// Bluetooth LE failed or found no Control Unit.
    Ble(crate::ble::BleError),
    /// Reading or writing failed.
    Io(io::Error),
    /// Nothing answered the version request as a Control Unit does.
    NoAnswer,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Port(e) => write!(f, "cannot open the serial port: {e}"),
            OpenError::Ble(e) => write!(f, "{e}"),
            OpenError::Io(e) => write!(f, "I/O failed: {e}"),
            OpenError::NoAnswer => write!(f, "no Control Unit answers"),
        }
    }
}

impl std::error::Error for OpenError {}

impl From<io::Error> for OpenError {
    fn from(e: io::Error) -> OpenError {
        OpenError::Io(e)
    }
}

/// What is known of the Control Unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CuState {
    pub version: Version,
    /// Its latest status, once one came.
    pub status: Option<Status>,
}

/// An open connection to a Control Unit.
pub struct Cu {
    /// What every connector hands the service.
    pub connection: Connection,
    /// The same controller as in `connection`, with what only a Control
    /// Unit can do.
    pub controller: Arc<CuController>,
}

/// State shared by the controller handles and the poll thread.
struct Shared {
    clock: Mutex<CuClock>,
    starter: Mutex<Starter>,
    commands: Mutex<VecDeque<Request>>,
    mask: AtomicU8,
    state: Mutex<CuState>,
    device_id: Option<String>,
    closing: AtomicBool,
    ended: Mutex<Option<Ended>>,
    /// The break the transport is bridging, if it does so itself.
    interruption: Arc<InterruptionFlag>,
}

impl Shared {
    /// Whether the poll thread, which holds one reference itself, is to go
    /// on: until it is told to stop or no controller handle is left.
    fn in_use(self: &Arc<Shared>) -> bool {
        Arc::strong_count(self) > 1 && !self.closing.load(Ordering::Relaxed)
    }

    /// Queues `request`, unless the same is waiting already; a mask
    /// replaces one waiting.
    fn queue(&self, request: Request) {
        let mut commands = self.commands.lock_or_recover();
        if let Request::Mask(_) = request {
            commands.retain(|waiting| !matches!(waiting, Request::Mask(_)));
        } else if commands.contains(&request) && !matches!(request, Request::Program(_)) {
            return;
        }
        if commands.len() >= MAX_QUEUED {
            tracing::warn!("{NAME}: too many commands waiting, {request:?} dropped");
            return;
        }
        commands.push_back(request);
    }
}

/// The controller of a Control Unit connection.
pub struct CuController {
    shared: Arc<Shared>,
}

impl Controller for CuController {
    fn now(&self) -> Timestamp {
        self.shared.clock.lock_or_recover().now(Instant::now())
    }

    /// Presses the start key as needed: a countdown begins the Control
    /// Unit's start lights, halting interrupts the race (every car stops,
    /// all reds on), and cars this connection halted are released with a
    /// countdown. Cars halted with the key at the track stay so.
    fn set_drive(&self, drive: Drive) {
        self.shared.starter.lock_or_recover().want(drive);
    }

    fn info(&self) -> ControllerInfo {
        let version = self.shared.state.lock_or_recover().version.clone();
        ControllerInfo {
            firmware: Some(version.0),
            features: Features {
                halts: true,
                own_start_lights: true,
                sectors: true,
                ..Features::default()
            },
            device_id: self.shared.device_id.clone(),
            ..ControllerInfo::default()
        }
    }

    fn interruption(&self) -> Option<Interruption> {
        self.shared.interruption.get()
    }
}

impl CuController {
    /// Resets the Control Unit's timer to 0 (which also clears its pit
    /// lane flags); the controller clock runs on.
    pub fn reset_timer(&self) {
        self.shared.queue(Request::ResetTimer);
    }

    /// Has the Control Unit ignore the finish line passes of the cars
    /// whose bit is set (bit 0 is car 1), sent again whenever the start
    /// lights clear it.
    pub fn set_mask(&self, mask: u8) {
        self.shared.mask.store(mask, Ordering::Relaxed);
        self.shared.queue(Request::Mask(mask));
    }

    /// Sends a data word to the cars, e.g. a position for the position
    /// tower. Slow: the Control Unit sends one in about 75 ms.
    pub fn program(&self, program: Program) {
        self.shared.queue(Request::Program(program));
    }

    /// Presses `key` on the Control Unit; not the start key, which
    /// [`Controller::set_drive`] presses. `false` for that one.
    pub fn press(&self, key: Key) -> bool {
        if key == Key::Start {
            return false;
        }
        self.shared.queue(Request::Press(key));
        true
    }

    /// What is known of the Control Unit now.
    pub fn state(&self) -> CuState {
        self.shared.state.lock_or_recover().clone()
    }

    /// Why the connection ended, once it has.
    pub fn ended(&self) -> Option<Ended> {
        self.shared.ended.lock_or_recover().clone()
    }

    /// Stops the poll thread, which then lets go of the transport.
    pub fn close(&self) {
        self.shared.closing.store(true, Ordering::Relaxed);
    }
}

/// Asks the version and starts polling on a thread of its own.
pub fn start<T: Transport + 'static>(mut transport: T, options: Options) -> Result<Cu, OpenError> {
    let origin = Instant::now();
    let timing = options.timing;
    let version = ask_version(&mut transport, &timing)?;
    tracing::info!("{NAME}: firmware {version}");
    let shared = Arc::new(Shared {
        clock: Mutex::new(CuClock::new(origin)),
        starter: Mutex::new(Starter::new(timing.press_wait)),
        commands: Mutex::new(VecDeque::new()),
        mask: AtomicU8::new(0),
        state: Mutex::new(CuState {
            version,
            status: None,
        }),
        device_id: options.device_id,
        closing: AtomicBool::new(false),
        ended: Mutex::new(None),
        interruption: transport.interruptions().unwrap_or_default(),
    });
    // Clears a mask another program left.
    shared.queue(Request::Mask(0));
    let (events, receiver) = mpsc::channel();
    let poller = Poller {
        transport,
        shared: shared.clone(),
        events,
        timing,
        lamps: Lamps::default(),
        seen: BTreeMap::new(),
        last: None,
        mode: ModeWatch::default(),
    };
    thread::Builder::new()
        .name("carrera-cu".into())
        .spawn(move || poller.run())?;
    let controller = Arc::new(CuController { shared });
    Ok(Cu {
        connection: Connection {
            controller: controller.clone(),
            events: receiver,
        },
        controller,
    })
}

/// Asks the version up to `timing.version_tries` times; other answers
/// (late ones of another program, say) are passed over.
fn ask_version(transport: &mut impl Transport, timing: &Timing) -> Result<Version, OpenError> {
    for _ in 0..timing.version_tries.max(1) {
        transport.send(&Request::Version.encode())?;
        let until = Instant::now() + timing.answer;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let Some(frame) = transport.receive(left)? else {
                break;
            };
            if let Ok(Reply::Version(version)) = parse(&frame) {
                return Ok(version);
            }
        }
    }
    Err(OpenError::NoAnswer)
}

/// Why the poll loop stops.
enum Stop {
    /// Nobody listens to the events any more.
    Closed,
    Io(io::Error),
}

impl From<io::Error> for Stop {
    fn from(e: io::Error) -> Stop {
        Stop::Io(e)
    }
}

/// Whether an exchange got its answer.
#[derive(Debug, PartialEq, Eq)]
enum Answered {
    Yes,
    No,
}

/// The fuel mode switch as reported: where it stands, and whether a pit
/// lane adapter is connected.
type Mode = (FuelMode, bool);

fn mode_of(status: &Status) -> Mode {
    let mode = if status.real() {
        FuelMode::Real
    } else if status.fuel_on() {
        FuelMode::On
    } else {
        FuelMode::Off
    };
    (mode, status.pit_lane())
}

/// Reports the fuel mode switch once it stood for a moment.
#[derive(Debug, Default)]
struct ModeWatch {
    reported: Option<Mode>,
    pending: Option<(Mode, Instant)>,
}

impl ModeWatch {
    /// The mode is `mode` at host time `at`: the one to report, if any.
    fn seen(&mut self, mode: Mode, at: Instant, settle: Duration) -> Option<Mode> {
        if self.reported.is_none() || self.reported == Some(mode) {
            self.pending = None;
            return (self.reported.replace(mode) != Some(mode)).then_some(mode);
        }
        let since = match self.pending {
            Some((pending, since)) if pending == mode => since,
            _ => {
                self.pending = Some((mode, at));
                at
            }
        };
        if at.saturating_duration_since(since) >= settle {
            self.pending = None;
            self.reported = Some(mode);
            return Some(mode);
        }
        None
    }
}

/// The poll loop's state.
struct Poller<T> {
    transport: T,
    shared: Arc<Shared>,
    events: Sender<TrackEvent>,
    timing: Timing,
    lamps: Lamps,
    /// The time of the last pass of each car and sensor.
    seen: BTreeMap<(u8, u8), u32>,
    last: Option<Status>,
    mode: ModeWatch,
}

impl<T: Transport> Poller<T> {
    /// Polls until the end and notes why. It lets go of the transport
    /// first, so that the Control Unit can be opened again, and ends the
    /// event stream last, so that whoever stops at its end finds why.
    fn run(mut self) {
        let ended = self.poll_until_end();
        let Poller {
            transport,
            shared,
            events,
            ..
        } = self;
        drop(transport);
        ended.log(NAME);
        *shared.ended.lock_or_recover() = Some(ended);
        shared.interruption.end();
        drop(events);
    }

    fn poll_until_end(&mut self) -> Ended {
        let mut missed = 0;
        while self.shared.in_use() {
            let request = self.next_request();
            match self.exchange(request) {
                Ok(Answered::Yes) => {
                    missed = 0;
                    self.shared.interruption.end();
                }
                Ok(Answered::No) => {
                    missed += 1;
                    tracing::debug!("{NAME}: no answer to {request:?} ({missed} in a row)");
                    if missed >= self.timing.missed {
                        return Ended::NoAnswer { missed };
                    }
                }
                Err(Stop::Closed) => return Ended::Closed,
                Err(Stop::Io(e)) => return e.into(),
            }
            if self.transport.renewed() {
                let mask = self.shared.mask.load(Ordering::Relaxed);
                self.shared.queue(Request::Mask(mask));
            }
            thread::sleep(self.timing.gap);
        }
        Ended::Closed
    }

    /// A command waiting, else a press of the start key, else a poll.
    fn next_request(&self) -> Request {
        if let Some(command) = self.shared.commands.lock_or_recover().pop_front() {
            return command;
        }
        if self.shared.starter.lock_or_recover().press(Instant::now()) {
            return Request::Press(Key::Start);
        }
        Request::Poll
    }

    /// Sends `request` and reads answers until its own came, or none in
    /// time.
    fn exchange(&mut self, request: Request) -> Result<Answered, Stop> {
        let sent = Instant::now();
        if request == Request::ResetTimer {
            self.shared.clock.lock_or_recover().reset_sent(sent);
            self.seen.clear();
        }
        self.transport.send(&request.encode())?;
        let until = sent + self.timing.answer;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(Answered::No);
            }
            let Some(frame) = self.transport.receive(left)? else {
                return Ok(Answered::No);
            };
            let arrived = Instant::now();
            let reply = match parse(&frame) {
                Ok(reply) => reply,
                Err(e) => {
                    tracing::debug!(
                        "{NAME}: {e} in {:?}, the answer to {request:?}",
                        String::from_utf8_lossy(&frame)
                    );
                    return Ok(Answered::No);
                }
            };
            let answers = match reply.letter() {
                Some(letter) => letter == request.letter(),
                None => {
                    tracing::debug!("{NAME}: {request:?} is not known");
                    true
                }
            };
            self.take(reply, arrived)?;
            if answers {
                return Ok(Answered::Yes);
            }
        }
    }

    fn send(&self, event: TrackEvent) -> Result<(), Stop> {
        self.events.send(event).map_err(|_| Stop::Closed)
    }

    /// What an answer says, arrived at host time `arrived`.
    fn take(&mut self, reply: Reply, arrived: Instant) -> Result<(), Stop> {
        match reply {
            Reply::Timer(timer) => self.pass(timer, arrived),
            Reply::Status(status) => self.status(status, arrived),
            Reply::Version(version) => {
                self.shared.state.lock_or_recover().version = version;
                Ok(())
            }
            Reply::Ack(_) | Reply::Unknown => Ok(()),
        }
    }

    fn pass(&mut self, timer: Timer, arrived: Instant) -> Result<(), Stop> {
        let key = (timer.car, timer.group);
        if self.seen.get(&key) == Some(&timer.time) {
            tracing::trace!("{NAME}: {timer:?} again");
            return Ok(());
        }
        let (at, jump) = self
            .shared
            .clock
            .lock_or_recover()
            .pass(timer.time, arrived);
        if jump != Jump::None {
            tracing::debug!("{NAME}: the timer jumped ({jump:?}) to {}", timer.time);
            self.seen.clear();
        }
        self.seen.insert(key, timer.time);
        if !(1..=LANES).contains(&timer.car) {
            return Ok(());
        }
        let lane = usize::from(timer.car - 1);
        match timer.group {
            1 => {
                self.send(TrackEvent::Pass { lane, at })?;
                self.send(TrackEvent::Leave { lane, at })
            }
            2 | 3 => self.send(TrackEvent::Sector {
                lane,
                sector: usize::from(timer.group - 1),
                at,
            }),
            group => {
                tracing::debug!("{NAME}: a pass at sensor group {group}");
                Ok(())
            }
        }
    }

    fn status(&mut self, status: Status, arrived: Instant) -> Result<(), Stop> {
        let at = self.shared.clock.lock_or_recover().now(arrived);
        let before = self.last.replace(status);
        self.shared.state.lock_or_recover().status = Some(status);

        let by_key = self
            .shared
            .starter
            .lock_or_recover()
            .seen(status.start, arrived);
        if by_key {
            self.send(TrackEvent::Key {
                key: TrackKey::Start,
                at,
            })?;
        }
        for change in self.lamps.seen(status.start) {
            self.send(match change {
                LightChange::Red(red) => TrackEvent::StartLights { red, at },
                LightChange::Out => TrackEvent::LightsOut { at },
                LightChange::FalseStart => TrackEvent::FalseStart { lane: None, at },
            })?;
        }
        let mask = self.shared.mask.load(Ordering::Relaxed);
        if status.start != 0 && before.is_some_and(|b| b.start != status.start) && mask != 0 {
            // The start lights clear the mask.
            self.shared.queue(Request::Mask(mask));
        }

        if let Some((mode, pit_lane)) =
            self.mode
                .seen(mode_of(&status), arrived, self.timing.mode_settle)
        {
            self.send(TrackEvent::FuelMode { mode, pit_lane, at })?;
        }
        for car in 1..=LANES {
            let lane = usize::from(car - 1);
            let level = status.fuel[lane];
            if before.is_none_or(|b| b.fuel[lane] != level) {
                self.send(TrackEvent::Fuel { lane, level, at })?;
            }
            let in_pit = status.in_pit(car);
            if before.map_or(in_pit, |b| b.in_pit(car) != in_pit) {
                self.send(TrackEvent::PitLane { lane, in_pit, at })?;
            }
        }
        if status.lap_counter() && before.is_none_or(|b| !b.lap_counter()) {
            tracing::warn!("{NAME}: a lap counter on its own socket turns the timing off");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;

    use super::*;
    use crate::codec::Version;
    use crate::tests::until_the_end;

    /// What a script answers to a request.
    type Answer = Box<dyn FnMut(&[u8]) -> Vec<Vec<u8>> + Send>;

    /// Answers each request with what `answer` says, and keeps them.
    struct Scripted {
        answer: Answer,
        pending: VecDeque<Vec<u8>>,
        sent: Arc<Mutex<Vec<Vec<u8>>>>,
    }

    impl Transport for Scripted {
        fn send(&mut self, frame: &[u8]) -> io::Result<()> {
            self.sent.lock().unwrap().push(frame.to_vec());
            let answers = (self.answer)(frame);
            self.pending.extend(answers);
            Ok(())
        }

        fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>> {
            match self.pending.pop_front() {
                Some(frame) => Ok(Some(frame)),
                None => {
                    thread::sleep(wait.min(Duration::from_millis(2)));
                    Ok(None)
                }
            }
        }
    }

    fn timing() -> Timing {
        Timing {
            answer: Duration::from_millis(50),
            gap: Duration::from_millis(1),
            mode_settle: Duration::ZERO,
            ..Timing::default()
        }
    }

    fn status(start: u8) -> Status {
        Status {
            fuel: [15; 8],
            start,
            mode: 0,
            pit: 0,
            display: 8,
            extra: Some(*b"00"),
        }
    }

    /// A script: version 5337; polls hand out `polls` in turn, then the
    /// last status; commands are acknowledged.
    fn script(polls: Vec<Vec<u8>>) -> (Scripted, Arc<Mutex<Vec<Vec<u8>>>>) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut polls = VecDeque::from(polls);
        let mut idle = status(0).encode();
        let scripted = Scripted {
            answer: Box::new(move |frame| match frame[0] {
                b'0' => vec![Version("5337".into()).encode()],
                b'?' => {
                    if let Some(next) = polls.pop_front() {
                        if next.starts_with(b"?:") {
                            idle = next.clone();
                        }
                        vec![next]
                    } else {
                        vec![idle.clone()]
                    }
                }
                letter => vec![vec![letter]],
            }),
            pending: VecDeque::new(),
            sent: sent.clone(),
        };
        (scripted, sent)
    }

    fn events_until(events: &Receiver<TrackEvent>, n: usize) -> Vec<TrackEvent> {
        (0..n)
            .map(|_| {
                events
                    .recv_timeout(Duration::from_secs(2))
                    .expect("an event")
            })
            .collect()
    }

    fn pass(car: u8, time: u32, group: u8) -> Vec<u8> {
        Timer { car, time, group }.encode()
    }

    /// Drops the first status's events: fuel mode and six fuel levels.
    fn skip_first_status(events: &Receiver<TrackEvent>) {
        events_until(events, 7);
    }

    #[test]
    fn opening_asks_the_version() {
        let (scripted, sent) = script(vec![]);
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: Some("cu".into()),
            },
        )
        .unwrap();
        let info = cu.connection.controller.info();
        assert_eq!(info.firmware.as_deref(), Some("5337"));
        assert_eq!(info.device_id.as_deref(), Some("cu"));
        assert!(info.features.halts && info.features.own_start_lights);
        assert!(!info.features.lane_power && !info.features.start_lights);
        assert_eq!(sent.lock().unwrap()[0], b"0");
    }

    #[test]
    fn nothing_answering_is_no_control_unit() {
        let scripted = Scripted {
            answer: Box::new(|_| Vec::new()),
            pending: VecDeque::new(),
            sent: Arc::default(),
        };
        let error = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .err();
        assert!(matches!(error, Some(OpenError::NoAnswer)), "{error:?}");
    }

    #[test]
    fn passes_become_lanes_and_sectors_and_duplicates_are_dropped() {
        let (scripted, _) = script(vec![
            status(0).encode(),
            pass(2, 10_000, 1),
            pass(2, 10_000, 1),
            pass(2, 10_300, 2),
            pass(7, 10_350, 1),
            pass(2, 10_600, 3),
            pass(2, 11_000, 1),
        ]);
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let events = &cu.connection.events;
        skip_first_status(events);
        let got = events_until(events, 6);
        let at = |event: &TrackEvent| event.at().as_millis();
        let first = at(&got[0]);
        assert!(matches!(got[0], TrackEvent::Pass { lane: 1, .. }));
        assert!(matches!(got[1], TrackEvent::Leave { lane: 1, .. }));
        assert!(matches!(
            got[2],
            TrackEvent::Sector {
                lane: 1,
                sector: 1,
                ..
            }
        ));
        assert_eq!(at(&got[2]) - first, 300);
        assert!(matches!(
            got[3],
            TrackEvent::Sector {
                lane: 1,
                sector: 2,
                ..
            }
        ));
        assert!(matches!(got[4], TrackEvent::Pass { lane: 1, .. }));
        assert_eq!(at(&got[4]) - first, 1_000);
        assert!(matches!(got[5], TrackEvent::Leave { lane: 1, .. }));
    }

    #[test]
    fn the_first_status_reports_fuel_mode_fuel_and_cars_in_the_pit_lane() {
        let mut first = status(0);
        first.mode = 5;
        first.fuel = [15, 12, 0, 3, 7, 9, 0, 0];
        first.pit = 0b0000_0100;
        let (scripted, _) = script(vec![first.encode()]);
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let got = events_until(&cu.connection.events, 8);
        assert!(matches!(
            got[0],
            TrackEvent::FuelMode {
                mode: FuelMode::On,
                pit_lane: true,
                ..
            }
        ));
        let levels: Vec<_> = got
            .iter()
            .filter_map(|event| match event {
                TrackEvent::Fuel { lane, level, .. } => Some((*lane, *level)),
                _ => None,
            })
            .collect();
        assert_eq!(levels, [(0, 15), (1, 12), (2, 0), (3, 3), (4, 7), (5, 9)]);
        assert!(got.iter().any(|event| matches!(
            event,
            TrackEvent::PitLane {
                lane: 2,
                in_pit: true,
                ..
            }
        )));
    }

    #[test]
    fn changes_of_fuel_and_pit_lane_are_reported() {
        let mut later = status(0);
        later.fuel[3] = 9;
        later.pit = 0b10;
        let mut left = later;
        left.pit = 0;
        let (scripted, _) = script(vec![status(0).encode(), later.encode(), left.encode()]);
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let events = &cu.connection.events;
        skip_first_status(events);
        let got = events_until(events, 3);
        assert!(matches!(
            got[0],
            TrackEvent::PitLane {
                lane: 1,
                in_pit: true,
                ..
            }
        ));
        assert!(matches!(
            got[1],
            TrackEvent::Fuel {
                lane: 3,
                level: 9,
                ..
            }
        ));
        assert!(matches!(
            got[2],
            TrackEvent::PitLane {
                lane: 1,
                in_pit: false,
                ..
            }
        ));
    }

    #[test]
    fn the_fuel_mode_counts_once_it_stood() {
        let mut watch = ModeWatch::default();
        let at = Instant::now();
        let settle = Duration::from_millis(250);
        let off = (FuelMode::Off, true);
        let real = (FuelMode::Real, true);
        let on = (FuelMode::On, true);
        assert_eq!(watch.seen(off, at, settle), Some(off));
        assert_eq!(watch.seen(off, at, settle), None);
        // Passing through ON on its way to REAL.
        assert_eq!(watch.seen(on, at, settle), None);
        let later = at + Duration::from_millis(100);
        assert_eq!(watch.seen(real, later, settle), None);
        assert_eq!(watch.seen(real, later + settle, settle), Some(real));
        assert_eq!(watch.seen(real, later + settle * 2, settle), None);
    }

    #[test]
    fn the_start_lights_are_reported_and_the_key_at_the_track() {
        let (scripted, _) = script(
            [0, 1, 2, 3, 4, 5, 6, 7, 0]
                .map(|start| status(start).encode())
                .to_vec(),
        );
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let events = &cu.connection.events;
        skip_first_status(events);
        let got = events_until(events, 8);
        // Nobody asked for a countdown: both presses were at the track.
        assert!(matches!(
            got[0],
            TrackEvent::Key {
                key: TrackKey::Start,
                ..
            }
        ));
        assert!(matches!(
            got[1],
            TrackEvent::Key {
                key: TrackKey::Start,
                ..
            }
        ));
        for red in 1..=5 {
            assert!(
                matches!(got[1 + red as usize], TrackEvent::StartLights { red: r, .. } if r == red)
            );
        }
        assert!(matches!(got[7], TrackEvent::LightsOut { .. }));
    }

    #[test]
    fn a_false_start_has_no_car() {
        let (scripted, _) = script([0, 1, 2, 8, 9].map(|start| status(start).encode()).to_vec());
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let events = &cu.connection.events;
        skip_first_status(events);
        let got = events_until(events, 4);
        assert!(matches!(got[3], TrackEvent::FalseStart { lane: None, .. }));
    }

    #[test]
    fn commands_go_between_polls_and_the_mask_after_each_light() {
        let mut polls: Vec<_> = (0..30).map(|_| status(0).encode()).collect();
        polls.extend([status(1).encode(), status(1).encode()]);
        let (scripted, sent) = script(polls);
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        cu.controller.set_mask(0b1100_0000);
        cu.controller.reset_timer();
        cu.controller.program(Program::new(6, 0, 9, 1).unwrap());
        assert!(!cu.controller.press(Key::Start));
        assert!(cu.controller.press(Key::PaceCar));
        let events = &cu.connection.events;
        skip_first_status(events);
        events_until(events, 1);
        thread::sleep(Duration::from_millis(50));
        let sent = sent.lock().unwrap().clone();
        // The mask cleared on opening may have been replaced while it
        // waited.
        let commands: Vec<_> = sent
            .iter()
            .filter(|frame| frame[0] != b'?' && frame != &b":000")
            .collect();
        assert_eq!(
            commands,
            [
                &b"0".to_vec(),
                &b":0<<".to_vec(),
                &b"=101".to_vec(),
                &b"J60910".to_vec(),
                &b"T11".to_vec(),
                &b":0<<".to_vec(),
            ]
        );
    }

    #[test]
    fn halting_presses_the_start_key_once() {
        let mut halted = false;
        let sent = Arc::new(Mutex::new(Vec::new()));
        let scripted = Scripted {
            answer: Box::new(move |frame| match frame {
                b"0" => vec![Version("5337".into()).encode()],
                b"T22" => {
                    halted = true;
                    vec![b"T".to_vec()]
                }
                b"?" => vec![status(u8::from(halted)).encode()],
                other => vec![vec![other[0]]],
            }),
            pending: VecDeque::new(),
            sent: sent.clone(),
        };
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let events = &cu.connection.events;
        skip_first_status(events);
        cu.connection.controller.set_drive(Drive::Halted);
        thread::sleep(Duration::from_millis(100));
        let presses = sent.lock().unwrap().iter().filter(|f| f == &b"T22").count();
        assert_eq!(presses, 1);
        // Its own press is no key at the track.
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn late_answers_are_still_read() {
        let mut polls = 0;
        let scripted = Scripted {
            answer: Box::new(move |frame| match frame {
                b"0" => vec![Version("5337".into()).encode()],
                b"?" => {
                    polls += 1;
                    match polls {
                        1 => vec![status(0).encode()],
                        // The answer to the second poll comes with the
                        // third's, after a version answer of nobody's.
                        2 => Vec::new(),
                        3 => vec![
                            Version("5337".into()).encode(),
                            pass(1, 5_000, 1),
                            status(0).encode(),
                        ],
                        _ => vec![status(0).encode()],
                    }
                }
                other => vec![vec![other[0]]],
            }),
            pending: VecDeque::new(),
            sent: Arc::default(),
        };
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let events = &cu.connection.events;
        skip_first_status(events);
        let got = events_until(events, 2);
        assert!(matches!(got[0], TrackEvent::Pass { lane: 0, .. }));
    }

    #[test]
    fn a_control_unit_gone_quiet_ends_the_connection() {
        let mut polls = 0;
        let scripted = Scripted {
            answer: Box::new(move |frame| match frame {
                b"0" => vec![Version("5337".into()).encode()],
                _ => {
                    polls += 1;
                    if polls < 3 {
                        vec![status(0).encode()]
                    } else {
                        Vec::new()
                    }
                }
            }),
            pending: VecDeque::new(),
            sent: Arc::default(),
        };
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let events = &cu.connection.events;
        until_the_end(events);
        assert_eq!(cu.controller.ended(), Some(Ended::NoAnswer { missed: 3 }));
    }

    #[test]
    fn dropping_the_controller_stops_the_thread() {
        let (scripted, _) = script(vec![]);
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let Cu {
            connection,
            controller,
        } = cu;
        let Connection {
            controller: shared,
            events,
        } = connection;
        let state = controller.state();
        assert_eq!(state.version.0, "5337");
        drop((controller, shared));
        until_the_end(&events);
    }

    #[test]
    fn the_clock_follows_the_passes() {
        let (scripted, _) = script(vec![status(0).encode(), pass(1, 1_000_000, 1)]);
        let cu = start(
            scripted,
            Options {
                timing: timing(),
                device_id: None,
            },
        )
        .unwrap();
        let events = &cu.connection.events;
        skip_first_status(events);
        let got = events_until(events, 1);
        let now = cu.connection.controller.now();
        assert!(now >= got[0].at());
        assert!(now.as_millis() < got[0].at().as_millis() + 1_000);
    }
}
