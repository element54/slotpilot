//! The Arduino Due controller (32 inputs / 15 outputs, or 47 inputs
//! without outputs), running its original firmware and connected over USB
//! serial.
//!
//! The layers, from the wire up:
//! - [`protocol`] encodes commands and decodes answers, without I/O.
//! - the shared [`tracker`](slotpilot_cc_wiring::tracker) turns the controller's input
//!   changes into passes and button presses on the controller clock.
//! - [`start`] and [`open`] run the connection on a thread of its own and
//!   hand out a [`CockpitXpDue`]: the common [`Connection`] plus the events and
//!   controls specific to this controller.
//! - [`Unconnected`] is the controller while nothing is connected to it: it
//!   can say which inputs and outputs the board has.

#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod link;
mod pins;
pub mod protocol;
mod unconnected;

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{ClockSample, Connection, PinName, TrackEvent};
use slotpilot_core::Timestamp;

pub use link::Timing;
pub use protocol::{Board, Firmware};
pub use unconnected::Unconnected;

use crate::shared::{CHAOS_SETTLE, Shared, cockpitxp_inputs, forward, numbered_pins};
use crate::{CockpitXpDevice, CockpitXpHandle};
use link::{Link, is_timeout};
use protocol::Command;
use slotpilot_cc_wiring::Ended;
use slotpilot_cc_wiring::clock::ControllerClock;
use slotpilot_cc_wiring::serial;
use slotpilot_cc_wiring::tracker::Tracker;
use slotpilot_cc_wiring::{ConfigError, InputEvent, WiringConfig};

/// The controller's name in the log.
const NAME: &str = "Cockpit-XP Arduino Due";

/// Half a tick of the controller's clock, which counts whole
/// milliseconds: a poll answered at tick `n` was read, on average, half way
/// through it.
const HALF_TICK: Duration = Duration::from_micros(500);

/// Most records fetched at start to empty the controller's event buffer;
/// it holds 30.
const MAX_STALE_RECORDS: usize = 64;

/// An open connection to the Cockpit-XP controller.
pub struct CockpitXpDue {
    /// Passes and freed sensors on the controller clock, as every connector
    /// delivers them.
    pub connection: Connection,
    /// The same controller as in `connection`, with its extra controls.
    pub controller: Arc<CockpitXpDueController>,
    /// Everything else the controller reports: sensors freed, refuel
    /// points reached and left, chaos buttons pressed and released, raw
    /// input changes and lost events. Passes are only in `connection`;
    /// freed sensors, refuel points and pressed chaos buttons are in both.
    /// Nobody has to read this; it may be dropped.
    pub inputs: Receiver<InputEvent>,
}

/// Why the controller could not be opened.
#[derive(Debug)]
pub enum OpenError {
    /// The serial port could not be opened.
    Port(serialport::Error),
    /// Reading or writing failed.
    Io(io::Error),
    /// The controller did not answer in time.
    NoAnswer,
    /// The controller reported a board configuration this connector does
    /// not know.
    UnknownBoard([u8; 2]),
    /// The configuration does not fit the board.
    Config(ConfigError),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Port(e) => write!(f, "cannot open the serial port: {e}"),
            OpenError::Io(e) => write!(f, "serial I/O failed: {e}"),
            OpenError::NoAnswer => write!(f, "the controller does not answer"),
            OpenError::UnknownBoard([a, b]) => {
                write!(f, "unknown board configuration {a:#04x} {b:#04x}")
            }
            OpenError::Config(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for OpenError {}

impl From<io::Error> for OpenError {
    fn from(e: io::Error) -> OpenError {
        OpenError::Io(e)
    }
}

/// Opens the controller on the serial port `path` (e.g. `/dev/ttyACM0` or
/// `COM3`). Blocks for a few seconds while the board starts up.
pub fn open(path: &str, config: WiringConfig) -> Result<CockpitXpDue, OpenError> {
    start_at(path, open_port(path)?, config, Timing::default())
}

/// How the service tells the controller on the serial port `path` apart
/// from others: `cockpitxp-due:<path>`. The board's own number is always 1,
/// so the port is all there is.
pub fn device_id(path: &str) -> String {
    format!("cockpitxp-due:{path}")
}

/// Opens the serial port `path` with the controller's settings, e.g. to
/// wrap it in a [`Tap`](slotpilot_cc_wiring::Tap) before handing it to
/// [`start_at`].
pub fn open_port(path: &str) -> Result<Box<dyn serialport::SerialPort>, OpenError> {
    // DTR raised, so the board behaves the same on every system. (The
    // controller's original software lowers DTR right after opening; how
    // the board takes that is untested.)
    serial::open(path, protocol::BAUD_RATE, true).map_err(OpenError::Port)
}

/// Sets up the controller on an already open byte stream and starts
/// reading it on a thread of its own.
///
/// Waits for the board to answer, asks for its firmware version, checks
/// `config` against it, switches to analog mode, turns off the controller's
/// own chaos handling (chaos is handled by the race logic), drops events
/// buffered from before and switches all lane power on. Knowing no port,
/// the controller has no device id; see [`start_at`].
pub fn start<P>(port: P, config: WiringConfig, timing: Timing) -> Result<CockpitXpDue, OpenError>
where
    P: Read + Write + Send + 'static,
{
    start_with_id(None, port, config, timing)
}

/// Sets up the controller as [`start`] does, on the byte stream of the
/// serial port `path`, so that it is told apart by its port
/// ([`device_id`]).
pub fn start_at<P>(
    path: &str,
    port: P,
    config: WiringConfig,
    timing: Timing,
) -> Result<CockpitXpDue, OpenError>
where
    P: Read + Write + Send + 'static,
{
    start_with_id(Some(device_id(path)), port, config, timing)
}

fn start_with_id<P>(
    device_id: Option<String>,
    port: P,
    config: WiringConfig,
    timing: Timing,
) -> Result<CockpitXpDue, OpenError>
where
    P: Read + Write + Send + 'static,
{
    let (worker, controller, switched_on) = set_up(device_id, port, config, timing)?;
    let (passes, passes_rx) = mpsc::channel();
    let (inputs, inputs_rx) = mpsc::channel();
    thread::Builder::new()
        .name("cockpitxp-due".into())
        .spawn(move || worker.run(switched_on, &passes, &inputs))
        .map_err(OpenError::Io)?;
    Ok(CockpitXpDue {
        connection: Connection {
            controller: controller.clone(),
            events: passes_rx,
        },
        controller,
        inputs: inputs_rx,
    })
}

/// The reader thread's state, the controller and the events of the first
/// input state.
type SetUp<P> = (Worker<P>, Arc<CockpitXpDueController>, Vec<InputEvent>);

/// Sets up the controller as [`start`] says.
fn set_up<P: Read + Write>(
    device_id: Option<String>,
    port: P,
    config: WiringConfig,
    timing: Timing,
) -> Result<SetUp<P>, OpenError> {
    let mut link = Link::new(port, timing.response_timeout);
    let Identity { board, firmware } = identify(&mut link, timing.startup_timeout)?;
    check_wiring(&config, board).map_err(OpenError::Config)?;
    tracing::info!(
        "{NAME}: {} inputs, {} outputs, firmware {}",
        board.inputs(),
        board.outputs(),
        firmware.map_or("unknown".to_owned(), |f| f.to_string())
    );
    link.command(Command::AnalogMode)?;
    if board.outputs() > 0 {
        link.command(Command::ClearChaos)?;
        link.command(Command::ChaosLogic(false))?;
    }
    let mut tracker =
        Tracker::new(&config, ControllerClock::new(config.tick)).settle_chaos(CHAOS_SETTLE);
    let (state, last_event) = current_state(&mut link)?;
    let polled_at = state.polled_at;
    let switched_on = tracker.sample(&state.sample());

    let shared = Arc::new(Shared::new(
        config.lanes.len(),
        tracker.now().unwrap_or(Timestamp::from_millis(0)),
        cockpitxp_inputs(tracker.inputs().unwrap_or(0)),
    ));
    let controller = Arc::new(CockpitXpDueController::new(
        shared.clone(),
        Identity { board, firmware },
        &config,
        device_id,
    ));
    let mut worker = Worker {
        link,
        tracker,
        config,
        board,
        timing,
        shared,
        last_outputs: None,
        last_event,
        polled_at,
    };
    worker.send_outputs()?;
    Ok((worker, controller, switched_on))
}

/// Asks the controller what it is, once it has started up: only its board
/// and firmware version, which changes nothing on it.
fn identify<P: Read + Write>(
    link: &mut Link<P>,
    startup_timeout: Duration,
) -> Result<Identity, OpenError> {
    let board = wait_for_board(link, startup_timeout)?;
    if let Board::Unknown(bytes) = board {
        return Err(OpenError::UnknownBoard(bytes));
    }
    // Every firmware known answers; one that does not still works.
    let firmware = match link.version() {
        Ok(firmware) => Some(firmware),
        Err(e) if is_timeout(&e) || e.kind() == io::ErrorKind::InvalidData => None,
        Err(e) => return Err(e.into()),
    };
    Ok(Identity { board, firmware })
}

/// Checks that `board` has every input and output `config` wires.
fn check_wiring(config: &WiringConfig, board: Board) -> Result<(), ConfigError> {
    config.validate(board.last_input(), board.outputs())?;
    match config.inputs().find(|input| !board.has_input(input.number)) {
        Some(input) => Err(ConfigError::NoSuchInput(input.number)),
        None => Ok(()),
    }
}

/// Asks for the board until it answers or `timeout` passes.
fn wait_for_board<P: Read + Write>(
    link: &mut Link<P>,
    timeout: Duration,
) -> Result<Board, OpenError> {
    let deadline = Instant::now() + timeout;
    loop {
        match link.board() {
            Ok(board) => return Ok(board),
            Err(e) if is_timeout(&e) && Instant::now() < deadline => {}
            Err(e) if is_timeout(&e) => return Err(OpenError::NoAnswer),
            Err(e) => return Err(e.into()),
        }
    }
}

/// Fetches and drops buffered events until the controller reports none,
/// and returns that last record with the current input state, and the
/// number of the last event dropped (0 for none).
fn current_state<P: Read + Write>(link: &mut Link<P>) -> io::Result<(protocol::EventRecord, u8)> {
    let mut last_event = 0;
    let mut record = link.next_event()?;
    for _ in 0..MAX_STALE_RECORDS {
        if !record.is_event() {
            break;
        }
        last_event = record.sequence;
        record = link.next_event()?;
    }
    Ok((record, last_event))
}

/// What the controller says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    pub board: Board,
    /// `None` if the controller did not answer the question.
    pub firmware: Option<Firmware>,
}

impl CockpitXpDevice for Identity {
    fn inputs(&self) -> u8 {
        self.board.inputs()
    }

    fn outputs(&self) -> u8 {
        self.board.outputs()
    }

    fn pins(&self) -> Vec<PinName> {
        let mut pins = numbered_pins(self.board.last_input(), self.board.outputs());
        for pin in &mut pins {
            let input = pins::input(self.board, pin.number);
            pin.input = input.is_some();
            pin.label = input.unwrap_or_default().to_owned();
            pin.output_label = pins::output(self.board, pin.number).map(str::to_owned);
        }
        pins.retain(|pin| pin.input || pin.output);
        pins
    }

    fn firmware(&self) -> Option<String> {
        self.firmware.map(|firmware| firmware.to_string())
    }
}

/// The Cockpit-XP controller: its clock and its lane power relays.
///
/// It is polled every few milliseconds, so a relay switched with
/// [`set_power`](CockpitXpHandle::set_power) switches within a few
/// milliseconds. An open input reads 1 in
/// [`inputs`](CockpitXpHandle::inputs); an output set in
/// [`outputs`](CockpitXpHandle::outputs) is high.
pub type CockpitXpDueController = CockpitXpHandle<Identity>;

impl CockpitXpDueController {
    /// The board configuration the controller reported.
    pub fn board(&self) -> Board {
        self.device().board
    }

    /// The firmware version the controller reported, if it answered.
    pub fn firmware(&self) -> Option<Firmware> {
        self.device().firmware
    }
}

/// The reader thread's state.
struct Worker<P> {
    link: Link<P>,
    tracker: Tracker,
    config: WiringConfig,
    board: Board,
    timing: Timing,
    shared: Arc<Shared>,
    /// The output mask last sent, and when.
    last_outputs: Option<(u16, Instant)>,
    /// The number of the last event fetched, 0 before the first.
    last_event: u8,
    /// The controller time of the last record fetched.
    polled_at: u32,
}

impl<P: Read + Write> Worker<P> {
    /// Polls the controller until it stops answering, the port fails or
    /// nobody uses the connection any more, and notes why. Dropping the
    /// senders then ends the connection's event streams. The events `first`
    /// go before all others.
    fn run(
        mut self,
        first: Vec<InputEvent>,
        passes: &Sender<TrackEvent>,
        inputs: &Sender<InputEvent>,
    ) {
        let ended = if forward(first, &self.config, passes, inputs) {
            self.poll_until_end(passes, inputs)
        } else {
            Ended::Closed
        };
        let shared = self.shared.clone();
        drop(self);
        shared.set_ended(NAME, ended);
    }

    fn poll_until_end(
        &mut self,
        passes: &Sender<TrackEvent>,
        inputs: &Sender<InputEvent>,
    ) -> Ended {
        let mut missed = 0;
        while self.shared.in_use() {
            match self.poll(passes, inputs) {
                Ok(Poll::Idle) => {
                    missed = 0;
                    thread::sleep(self.timing.idle_poll);
                }
                Ok(Poll::Busy) => missed = 0,
                Ok(Poll::Closed) => return Ended::Closed,
                Err(e) if is_timeout(&e) => {
                    missed += 1;
                    tracing::debug!("{NAME}: no answer ({missed} in a row)");
                    if missed >= self.timing.max_missed {
                        return Ended::NoAnswer { missed };
                    }
                }
                Err(e) => return e.into(),
            }
        }
        Ended::Closed
    }

    /// Sends the outputs if due and fetches one record, which is also a
    /// clock sample: the controller's time when it was polled. Not so one
    /// that came late or soon after, whose answer may have been sent for
    /// an earlier request. Events whose records were dropped show as a
    /// gap in the events' numbers and are reported lost.
    fn poll(
        &mut self,
        passes: &Sender<TrackEvent>,
        inputs: &Sender<InputEvent>,
    ) -> io::Result<Poll> {
        self.send_outputs()?;
        let sent = Instant::now();
        let mut record = self.link.next_event()?;
        let received = Instant::now();
        let in_step = self.link.in_step();
        // The controller's clock never goes back, also not in an answer
        // to an earlier request: one that does restarted without the port
        // noticing, and is back in its first state, its events numbered
        // anew. Opened again, it is set up again.
        if (record.polled_at.wrapping_sub(self.polled_at) as i32) < 0 {
            return Err(io::Error::other("the controller restarted"));
        }
        self.polled_at = record.polled_at;
        let skipped = record.skipped_since(self.last_event);
        if record.is_event() {
            self.last_event = record.sequence;
        }
        record.lost = record.lost.saturating_add(skipped);
        let events = self.tracker.sample(&record.sample());
        if let Some(now) = self.tracker.now() {
            self.shared.set_now(now);
        }
        if in_step {
            let polled = self.tracker.timestamp(record.polled_at);
            self.shared.sampled(ClockSample {
                sent,
                device: Timestamp::from_duration(polled.since_origin() + HALF_TICK),
                received,
            });
        }
        self.shared.set_inputs(record.inputs);
        if !forward(events, &self.config, passes, inputs) {
            return Ok(Poll::Closed);
        }
        Ok(if record.is_event() {
            Poll::Busy
        } else {
            Poll::Idle
        })
    }

    /// Sends the output mask when it changed or the refresh is due. The
    /// controller applies its outputs only when they are sent.
    fn send_outputs(&mut self) -> io::Result<()> {
        if self.board.outputs() == 0 {
            return Ok(());
        }
        let mask = self.shared.wanted_outputs(&self.config);
        let due = match self.last_outputs {
            None => true,
            Some((last, at)) => last != mask || at.elapsed() >= self.timing.output_refresh,
        };
        if due {
            self.link.command(Command::SetOutputs(mask))?;
            self.last_outputs = Some((mask, Instant::now()));
            self.shared.sent_outputs(mask);
        }
        Ok(())
    }
}

enum Poll {
    /// No event was buffered.
    Idle,
    /// An event was fetched; more may be waiting.
    Busy,
    /// Nobody listens for passes any more.
    Closed,
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, MutexGuard};

    use super::*;
    use crate::PowerError;
    use fake::{FakeBoard, FakeState, IDLE};
    use slotpilot_cc::{Controller, Lanes, Lights};
    use slotpilot_cc_wiring::{
        ChaosButton, Input, LaneConfig, Level, Output, RefuelInputs, StartLightOutputs, Tap,
        Traffic,
    };

    const WAIT: Duration = Duration::from_secs(2);

    fn timing() -> Timing {
        Timing {
            response_timeout: Duration::from_millis(30),
            startup_timeout: Duration::from_millis(300),
            idle_poll: Duration::from_millis(1),
            output_refresh: Duration::from_millis(20),
            max_missed: 3,
        }
    }

    fn low(number: u8) -> Input {
        Input {
            number,
            active: Level::Low,
        }
    }

    /// Two lanes on inputs 1 and 2 with relays on outputs 3 and 4 (high =
    /// power on), chaos buttons on inputs 5 (lane 2) and 6 (no lane).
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
        config.chaos_buttons = vec![
            ChaosButton {
                input: low(5),
                lane: Some(1),
                switch: false,
            },
            ChaosButton {
                input: low(6),
                lane: None,
                switch: false,
            },
        ];
        config
    }

    /// Milliseconds an input is held long enough to count.
    const HELD: u32 = 40;

    fn fake() -> (FakeBoard, Arc<Mutex<FakeState>>) {
        FakeBoard::new()
    }

    fn lock(state: &Arc<Mutex<FakeState>>) -> MutexGuard<'_, FakeState> {
        state.lock().unwrap()
    }

    /// Waits until `condition` holds on the fake's state.
    fn wait_for(state: &Arc<Mutex<FakeState>>, condition: impl Fn(&FakeState) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !condition(&lock(state)) {
            assert!(Instant::now() < deadline, "condition not met in time");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn start_sets_up_the_controller() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        assert_eq!(cockpitxp.controller.board(), Board::Inputs32Outputs15);
        assert_eq!(
            cockpitxp.controller.firmware().map(|f| f.to_string()),
            Some("1.5".to_owned())
        );
        let info = cockpitxp.controller.info();
        assert_eq!(info.firmware.as_deref(), Some("1.5"));
        assert_eq!((info.inputs, info.outputs), (Some(32), Some(15)));
        assert_eq!(info.features, config().features());
        let state = lock(&state);
        assert_eq!(&state.commands[..6], b"I0acMt");
        assert_eq!(state.chaos_logic, Some(0));
        // No lane power until the service asks for it.
        assert_eq!(state.outputs.first(), Some(&0));
    }

    #[test]
    fn names_its_numbered_pins_and_its_port() {
        let (board, _) = fake();
        let cockpitxp = start_at("/dev/ttyACM0", board, config(), timing()).unwrap();
        let info = cockpitxp.controller.info();
        assert_eq!(
            info.device_id.as_deref(),
            Some("cockpitxp-due:/dev/ttyACM0")
        );
        assert_eq!(info.pins.len(), 32);
        // Input and output 3 are different pins of the Arduino.
        let third = &info.pins[2];
        assert_eq!((third.number, third.label.as_str()), (3, "D8"));
        assert_eq!(third.output_label.as_deref(), Some("D27"));
        let last = &info.pins[31];
        assert!(last.input && !last.output);
        assert_eq!((last.label.as_str(), &last.output_label), ("D43", &None));
        let outputs: Vec<u8> = info
            .pins
            .iter()
            .filter(|pin| pin.output)
            .map(|pin| pin.number)
            .collect();
        assert_eq!(outputs, (1..=15).collect::<Vec<_>>());
        // Without its port, nothing tells it apart.
        let (board, _) = fake();
        let unnamed = start(board, config(), timing()).unwrap();
        assert_eq!(unnamed.controller.info().device_id, None);
    }

    #[test]
    fn a_board_without_outputs_names_only_inputs() {
        let (board, state) = fake();
        lock(&state).board = [0x0E, 0x0E];
        let config = WiringConfig::new(vec![LaneConfig::new(low(1), None)]);
        let cockpitxp = start_at("COM3", board, config, timing()).unwrap();
        let pins = cockpitxp.controller.info().pins;
        assert_eq!(pins.len(), 47);
        assert!(pins.iter().all(|pin| pin.input && !pin.output));
        assert!(pins.iter().all(|pin| pin.output_label.is_none()));
        assert_eq!(pins.last().map(|pin| pin.label.as_str()), Some("D43"));
        // Input 27 is wired to nothing; the last one is 48.
        assert!(
            pins.iter()
                .map(|pin| pin.number)
                .eq((1..=26).chain(28..=48))
        );
        assert_eq!(cockpitxp.controller.info().inputs, Some(47));
    }

    #[test]
    fn takes_every_input_of_a_board_without_outputs_but_27() {
        let open = |number| {
            let (board, state) = fake();
            lock(&state).board = [0x0E, 0x0E];
            let config = WiringConfig::new(vec![LaneConfig::new(low(number), None)]);
            start(board, config, timing()).map(|_| ())
        };
        for number in [26, 28, 48] {
            assert!(open(number).is_ok(), "input {number}");
        }
        for number in [27, 49] {
            assert!(
                matches!(
                    open(number),
                    Err(OpenError::Config(ConfigError::NoSuchInput(n))) if n == number
                ),
                "input {number}"
            );
        }
    }

    #[test]
    fn waits_for_a_board_that_is_still_starting() {
        let (board, state) = fake();
        lock(&state).ignore_board_requests = 3;
        assert!(start(board, config(), timing()).is_ok());
        assert_eq!(&lock(&state).commands[..5], b"IIII0");
    }

    #[test]
    fn connects_to_a_board_that_does_not_tell_its_version() {
        let (board, state) = fake();
        lock(&state).without_version = true;
        let cockpitxp = start(board, config(), timing()).unwrap();
        assert_eq!(cockpitxp.controller.firmware(), None);
    }

    #[test]
    fn gives_up_when_the_board_never_answers() {
        let (board, state) = fake();
        lock(&state).unplugged = true;
        assert!(matches!(
            start(board, config(), timing()),
            Err(OpenError::NoAnswer)
        ));
    }

    #[test]
    fn refuses_an_unknown_board() {
        let (board, state) = fake();
        lock(&state).board = [0x01, 0x01];
        assert!(matches!(
            start(board, config(), timing()),
            Err(OpenError::UnknownBoard([0x01, 0x01]))
        ));
    }

    #[test]
    fn refuses_a_config_that_does_not_fit_the_board() {
        let (board, state) = fake();
        lock(&state).board = [0x0E, 0x0E];
        assert!(matches!(
            start(board, config(), timing()),
            Err(OpenError::Config(ConfigError::NoSuchOutput(3)))
        ));
    }

    #[test]
    fn reports_a_pass_with_the_controller_time() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        let at = {
            let mut state = lock(&state);
            state.event(IDLE & !0b10);
            state.now
        };
        assert_eq!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass {
                lane: 1,
                at: Timestamp::from_millis(u64::from(at))
            })
        );
    }

    #[test]
    fn reports_a_car_leaving_the_sensor() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        lock(&state).event(IDLE & !0b10);
        assert!(matches!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 1, .. })
        ));
        let at = {
            let mut state = lock(&state);
            state.event(IDLE);
            state.now
        };
        assert_eq!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Leave {
                lane: 1,
                at: Timestamp::from_millis(u64::from(at))
            })
        );
    }

    #[test]
    fn survives_noise_and_small_chunks() {
        let (board, state) = fake();
        {
            let mut state = lock(&state);
            state.noise = vec![0x00, b't', 0x7F];
            state.chunk = 3;
        }
        let cockpitxp = start(board, config(), timing()).unwrap();
        lock(&state).event(IDLE & !0b01);
        assert!(matches!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
    }

    #[test]
    fn drops_events_buffered_before_the_start() {
        let (board, state) = fake();
        {
            let mut state = lock(&state);
            state.event(IDLE & !0b01);
            state.event(IDLE);
            state.event(IDLE & !0b10);
        }
        let cockpitxp = start(board, config(), timing()).unwrap();
        lock(&state).event(IDLE);
        assert_eq!(
            cockpitxp
                .inputs
                .recv_timeout(WAIT)
                .map(|e| matches!(e, InputEvent::SensorFree { lane: 1, .. })),
            Ok(true)
        );
        // No stale pass, only the sensor coming free.
        assert!(matches!(
            cockpitxp.connection.events.try_recv(),
            Ok(TrackEvent::Leave { lane: 1, .. })
        ));
        assert!(cockpitxp.connection.events.try_recv().is_err());
    }

    #[test]
    fn reports_chaos_buttons_and_free_sensors_on_the_extra_stream() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        {
            let mut state = lock(&state);
            for inputs in [IDLE & !0b1_0000, IDLE & !0b1_0001, IDLE] {
                state.event(inputs);
                state.now += HELD;
            }
        }
        let events: Vec<InputEvent> =
            std::iter::from_fn(|| cockpitxp.inputs.recv_timeout(WAIT).ok())
                .filter(|e| !matches!(e, InputEvent::InputsChanged { .. }))
                .take(3)
                .collect();
        assert_eq!(events.len(), 3);
        assert!(matches!(
            events[0],
            InputEvent::ChaosPressed { button: 0, .. }
        ));
        assert!(matches!(events[1], InputEvent::SensorFree { lane: 0, .. }));
        assert!(matches!(
            events[2],
            InputEvent::ChaosReleased { button: 0, .. }
        ));
        // The common stream has the press too, before the pass.
        assert!(matches!(
            cockpitxp.connection.events.try_recv(),
            Ok(TrackEvent::Chaos { lanes, .. }) if lanes == Lanes::from(1)
        ));
        assert!(matches!(
            cockpitxp.connection.events.try_recv(),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
    }

    #[test]
    fn reports_a_car_at_its_refuel_sensor() {
        let (board, state) = fake();
        let mut config = config();
        config.lanes[1].refuel = Some(RefuelInputs::Sensor(low(8)));
        let cockpitxp = start(board, config, timing()).unwrap();
        lock(&state).event(IDLE & !0b1000_0000);
        assert!(matches!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::RefuelEnter { lane: 1, .. })
        ));
        lock(&state).event(IDLE);
        assert!(matches!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::RefuelExit { lane: 1, .. })
        ));
    }

    #[test]
    fn a_start_button_held_is_a_track_event() {
        let mut config = config();
        config.start_buttons = vec![low(8)];
        config.start_hold = Duration::from_millis(100);
        let (fake, state) = fake();
        let cockpitxp = start(fake, config, timing()).unwrap();
        {
            let mut state = lock(&state);
            state.event(IDLE & !0b1000_0000);
            state.now += 400;
        }
        assert!(matches!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::StartButton { button: 0, .. })
        ));
    }

    #[test]
    fn a_ready_button_pressed_is_a_track_event_of_its_lane() {
        let mut config = config();
        config.ready_buttons = vec![slotpilot_cc_wiring::ReadyButton {
            input: low(8),
            lane: 1,
        }];
        let (fake, state) = fake();
        let cockpitxp = start(fake, config, timing()).unwrap();
        lock(&state).event(IDLE & !0b1000_0000);
        assert!(matches!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Ready { lane: 1, .. })
        ));
    }

    #[test]
    fn chaos_buttons_are_track_events_with_their_lane() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        {
            let mut state = lock(&state);
            for inputs in [IDLE & !0b1_0000, IDLE, IDLE & !0b10_0000, IDLE] {
                state.event(inputs);
                state.now += HELD;
            }
        }
        let events = &cockpitxp.connection.events;
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Chaos { lanes, .. }) if lanes == Lanes::from(1)
        ));
        // Releasing a button is no event.
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Chaos { lanes, .. }) if lanes.is_empty()
        ));
    }

    #[test]
    fn no_relay_is_on_before_the_service_asks_for_power() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        wait_for(&state, |s| s.outputs.len() >= 3);
        assert!(lock(&state).outputs.iter().all(|mask| mask & 0b1100 == 0));
        cockpitxp.connection.controller.set_power(&[true, true]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1100));
    }

    #[test]
    fn switches_lane_power_as_every_controller_does() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        cockpitxp.connection.controller.set_power(&[false, true]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1000));
        assert_eq!(cockpitxp.controller.power(0), Some(false));
        // Lanes past the end are ignored.
        cockpitxp
            .connection
            .controller
            .set_power(&[true, true, false]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1100));
    }

    #[test]
    fn shows_the_start_lights_on_their_outputs() {
        let (board, state) = fake();
        let mut config = config();
        let high = |number| Output {
            number,
            on: Level::High,
        };
        // Two start lights showing the same.
        config.start_lights = vec![
            StartLightOutputs {
                red: vec![high(1), high(2)],
                green: Some(high(5)),
                yellow: None,
                ..StartLightOutputs::default()
            },
            StartLightOutputs {
                red: vec![high(6), high(7)],
                green: Some(high(8)),
                yellow: None,
                ..StartLightOutputs::default()
            },
        ];
        let cockpitxp = start(board, config, timing()).unwrap();
        let controller = &cockpitxp.connection.controller;
        controller.set_power(&[false, false]);
        controller.set_lights(Lights::f1(2, false, false));
        wait_for(&state, |s| s.outputs.last() == Some(&0b0110_0011));
        controller.set_power(&[true, true]);
        controller.set_lights(Lights::f1(0, true, false));
        wait_for(&state, |s| s.outputs.last() == Some(&0b1001_1100));
    }

    #[test]
    fn a_lane_with_only_a_relay_is_switched_but_makes_no_passes() {
        let (board, state) = fake();
        let mut config = config();
        config.lanes[1].sensor = None;
        let cockpitxp = start(board, config, timing()).unwrap();
        lock(&state).event(IDLE & !0b10);
        lock(&state).event(IDLE & !0b11);
        assert!(matches!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
        cockpitxp.connection.controller.set_power(&[false, true]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1000));
        assert_eq!(cockpitxp.controller.power(1), Some(true));
        assert!(!matches!(
            cockpitxp.connection.events.try_recv(),
            Ok(TrackEvent::Pass { .. })
        ));
    }

    #[test]
    fn every_poll_is_a_clock_sample_of_the_polled_time() {
        let (board, state) = fake();
        lock(&state).now = 5_000_000;
        let cockpitxp = start(board, config(), timing()).unwrap();
        wait_for(&state, |s| s.polls.len() > 10);
        let sample = cockpitxp.connection.controller.clock_sample().unwrap();
        assert!(sample.sent <= sample.received);
        // The clock counts whole milliseconds: the poll was read in the
        // middle of one.
        let polled = lock(&state)
            .polls
            .iter()
            .find(|(_, ms)| {
                Timestamp::from_duration(Duration::from_micros(u64::from(*ms) * 1_000 + 500))
                    == sample.device
            })
            .copied()
            .expect("a poll answered with the sample's time");
        assert!(sample.sent <= polled.0 && polled.0 <= sample.received);
        // Taken: the next one comes with the next poll.
        let taken = lock(&state).polls.len();
        wait_for(&state, |s| s.polls.len() > taken + 2);
        let next = cockpitxp.connection.controller.clock_sample().unwrap();
        assert!(next.device > sample.device);
    }

    #[test]
    fn a_late_answer_is_passed_on_with_its_event() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        // A first event, whose number the next ones follow.
        lock(&state).event(IDLE & !0b01);
        assert!(matches!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
        let at = {
            let mut state = lock(&state);
            // Comes after the poll's time is up, but before the port is
            // quiet for as long.
            state.late_event = Some(Duration::from_millis(45));
            state.event(IDLE);
            state.event(IDLE & !0b10);
            state.now
        };
        let passes: Vec<TrackEvent> =
            std::iter::from_fn(|| cockpitxp.connection.events.recv_timeout(WAIT).ok())
                .take_while(|event| !matches!(event, TrackEvent::Pass { lane: 1, .. }))
                .collect();
        assert!(passes.len() <= 1, "{passes:?}");
        let reported: Vec<InputEvent> = std::iter::from_fn(|| {
            cockpitxp
                .inputs
                .recv_timeout(Duration::from_millis(100))
                .ok()
        })
        .collect();
        assert!(
            !reported
                .iter()
                .any(|event| matches!(event, InputEvent::EventsLost { .. })),
            "{reported:?}"
        );
        assert!(reported.contains(&InputEvent::SensorFree {
            lane: 0,
            at: Timestamp::from_millis(u64::from(at))
        }));
    }

    #[test]
    fn a_late_answer_and_those_soon_after_are_no_clock_samples() {
        let (board, state) = fake();
        let (mut worker, controller, _) = set_up(None, board, config(), timing()).unwrap();
        let (passes, _passes) = mpsc::channel();
        let (inputs, _inputs) = mpsc::channel();
        {
            let mut state = lock(&state);
            state.late_event = Some(Duration::from_millis(45));
            state.event(IDLE & !0b01);
        }
        // Late: taken, but no clock sample, nor are those soon after.
        assert!(worker.poll(&passes, &inputs).is_ok());
        assert_eq!(controller.clock_sample(), None);
        assert!(worker.poll(&passes, &inputs).is_ok());
        assert_eq!(controller.clock_sample(), None);
        for _ in 0..3 {
            assert!(worker.poll(&passes, &inputs).is_ok());
        }
        assert!(controller.clock_sample().is_some());
    }

    #[test]
    fn now_follows_the_controller_clock() {
        let (board, state) = fake();
        lock(&state).now = 5_000_000;
        let cockpitxp = start(board, config(), timing()).unwrap();
        let first = cockpitxp.connection.controller.now();
        assert!(first >= Timestamp::from_millis(5_000_000));
        wait_for(&state, |s| s.now > 5_000_050);
        let later = cockpitxp.connection.controller.now();
        assert!(later > first);
        assert!(later <= Timestamp::from_millis(u64::from(lock(&state).now)));
    }

    #[test]
    fn shows_the_current_inputs() {
        let (board, state) = fake();
        lock(&state).inputs = IDLE & !0b100;
        let cockpitxp = start(board, config(), timing()).unwrap();
        assert_eq!(cockpitxp.controller.inputs(), IDLE & !0b100);
        lock(&state).event(IDLE & !0b1000);
        assert!(cockpitxp.inputs.recv_timeout(WAIT).is_ok());
        assert_eq!(cockpitxp.controller.inputs(), IDLE & !0b1000);
    }

    #[test]
    fn switches_lane_power() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        assert_eq!(cockpitxp.controller.power(0), Some(false));
        cockpitxp.controller.set_all_power(true);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1100));
        assert_eq!(cockpitxp.controller.set_power(0, false), Ok(()));
        assert_eq!(cockpitxp.controller.power(0), Some(false));
        wait_for(&state, |s| s.outputs.last() == Some(&0b1000));
        cockpitxp.controller.set_all_power(false);
        wait_for(&state, |s| s.outputs.last() == Some(&0));
    }

    #[test]
    fn shows_inputs_and_outputs_as_every_controller_does() {
        let (board, state) = fake();
        lock(&state).inputs = IDLE & !0b1;
        let cockpitxp = start(board, config(), timing()).unwrap();
        cockpitxp.connection.controller.set_power(&[true, true]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1100));
        let io = cockpitxp.connection.controller.io().unwrap();
        assert_eq!(io.inputs.len(), 32);
        assert_eq!(io.inputs[..3], [false, true, true]);
        assert_eq!(io.outputs.len(), 15);
        assert_eq!(io.outputs[..5], [false, false, true, true, false]);
    }

    #[test]
    fn a_board_without_outputs_shows_none() {
        let (board, state) = fake();
        lock(&state).board = [0x0E, 0x0E];
        lock(&state).inputs = IDLE & !(1 << 47);
        let mut config = config();
        config.lanes[0].power = None;
        config.lanes[1].power = None;
        let cockpitxp = start(board, config, timing()).unwrap();
        let io = cockpitxp.connection.controller.io().unwrap();
        // The levels are by number, so up to input 48.
        assert_eq!((io.inputs.len(), io.outputs.len()), (48, 0));
        assert_eq!(io.inputs[46..], [true, false]);
    }

    #[test]
    fn outputs_can_be_set_directly() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        cockpitxp.controller.set_outputs(Some(0x100));
        wait_for(&state, |s| s.outputs.last() == Some(&0x100));
        assert_eq!(cockpitxp.controller.outputs(), 0x100);
        // Lane power waits until the outputs are no longer set directly.
        cockpitxp.controller.set_all_power(false);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(lock(&state).outputs.last(), Some(&0x100));
        cockpitxp.controller.set_outputs(None);
        wait_for(&state, |s| s.outputs.last() == Some(&0));
    }

    #[test]
    fn a_tap_sees_every_byte_sent_and_received() {
        let (board, _state) = fake();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let tap = Tap::new(board, move |traffic| sink.lock().unwrap().push(traffic));
        let _cockpitxp = start(tap, config(), timing()).unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], Traffic::Sent(b"I".to_vec()));
        assert_eq!(seen[1], Traffic::Received(vec![b'I', 0x0F, 0x0F]));
    }

    #[test]
    fn refreshes_the_outputs_regularly() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        cockpitxp.connection.controller.set_power(&[true, true]);
        wait_for(&state, |s| {
            s.outputs.iter().filter(|&&mask| mask == 0b1100).count() >= 3
        });
    }

    #[test]
    fn refuses_power_for_unknown_lanes_and_lanes_without_relay() {
        let (board, _state) = fake();
        let mut config = config();
        config.lanes[1].power = None;
        let cockpitxp = start(board, config, timing()).unwrap();
        assert_eq!(
            cockpitxp.controller.set_power(2, true),
            Err(PowerError::UnknownLane)
        );
        assert_eq!(
            cockpitxp.controller.set_power(1, true),
            Err(PowerError::NoRelay)
        );
        assert_eq!(cockpitxp.controller.power(1), None);
    }

    #[test]
    fn never_sends_outputs_to_a_board_without_outputs() {
        let (board, state) = fake();
        lock(&state).board = [0x0E, 0x0E];
        let mut config = config();
        config.lanes[0].power = None;
        config.lanes[1].power = None;
        let cockpitxp = start(board, config, timing()).unwrap();
        lock(&state).event(IDLE & !0b01);
        assert!(cockpitxp.connection.events.recv_timeout(WAIT).is_ok());
        let state = lock(&state);
        assert!(state.outputs.is_empty());
        assert!(!state.commands.contains(&b'M'));
    }

    #[test]
    fn ends_the_connection_when_the_board_stops_answering() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        lock(&state).unplugged = true;
        assert_eq!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert_eq!(
            cockpitxp.controller.ended(),
            Some(Ended::NoAnswer { missed: 3 })
        );
    }

    #[test]
    fn ends_the_connection_when_the_board_restarts_unseen() {
        let (board, state) = fake();
        lock(&state).now = 5_000_000;
        let cockpitxp = start(board, config(), timing()).unwrap();
        wait_for(&state, |s| s.polls.len() > 3);
        {
            // A restart without a new USB connection: its clock starts
            // anew, and so do its events' numbers.
            let mut state = lock(&state);
            state.now = 10;
            state.event(IDLE & !0b01);
        }
        assert_eq!(
            cockpitxp.connection.events.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert_eq!(
            cockpitxp.controller.ended(),
            Some(Ended::Failed("the controller restarted".into()))
        );
        let lost = std::iter::from_fn(|| cockpitxp.inputs.try_recv().ok())
            .any(|event| matches!(event, InputEvent::EventsLost { .. }));
        assert!(!lost);
    }

    #[test]
    fn stops_polling_when_the_connection_is_dropped() {
        let (board, state) = fake();
        let cockpitxp = start(board, config(), timing()).unwrap();
        drop(cockpitxp);
        let deadline = Instant::now() + WAIT;
        // The reader thread owns the board; it is dropped when it ends.
        while Arc::strong_count(&state) > 1 {
            assert!(Instant::now() < deadline, "reader thread still running");
            thread::sleep(Duration::from_millis(1));
        }
    }
}
