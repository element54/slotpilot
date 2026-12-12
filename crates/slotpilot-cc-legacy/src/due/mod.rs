//! The Arduino Due controller (32 inputs / 15 outputs, or 47 inputs
//! without outputs), running its original firmware and connected over USB
//! serial.
//!
//! The layers, from the wire up:
//! - [`protocol`] encodes commands and decodes answers, without I/O.
//! - the shared [`tracker`](slotpilot_cc_wiring::tracker) turns the controller's input
//!   changes into passes and button presses on the controller clock.
//! - [`start`] and [`open`] run the connection on a thread of its own and
//!   hand out a [`Legacy`]: the common [`Connection`] plus the events and
//!   controls specific to this controller.

#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod link;
pub mod protocol;

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{Connection, Controller, ControllerInfo, Io, Lights, TrackEvent};
use slotpilot_core::Timestamp;

pub use link::Timing;
pub use protocol::{Board, Firmware};

use crate::PowerError;
use crate::shared::{Shared, forward, legacy_inputs, levels};
use link::{Link, is_timeout};
use protocol::Command;
use slotpilot_cc_wiring::Ended;
use slotpilot_cc_wiring::clock::ControllerClock;
use slotpilot_cc_wiring::tracker::Tracker;
use slotpilot_cc_wiring::{ConfigError, InputEvent, LaneConfig, WiringConfig};

/// The controller's name in the log.
const NAME: &str = "Legacy Arduino Due";

/// Most records fetched at start to empty the controller's event buffer;
/// it holds 30.
const MAX_STALE_RECORDS: usize = 64;

/// An open connection to the legacy controller.
pub struct Legacy {
    /// Passes and freed sensors on the controller clock, as every connector
    /// delivers them.
    pub connection: Connection,
    /// The same controller as in `connection`, with its extra controls.
    pub controller: Arc<LegacyController>,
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

/// The names of the serial ports on this machine, for choosing one.
pub fn available_ports() -> Vec<String> {
    serialport::available_ports()
        .map(|ports| usable_ports(ports.into_iter().map(|p| p.port_name).collect()))
        .unwrap_or_default()
}

/// The ports worth offering: macOS lists every port twice, as
/// `/dev/cu.*` (for calling out, which is what a program wants) and
/// `/dev/tty.*` (for answering, which waits for the other side); only the
/// first of such a pair is kept.
pub fn usable_ports(names: Vec<String>) -> Vec<String> {
    let callout = |name: &str| {
        name.strip_prefix("/dev/tty.")
            .map(|rest| format!("/dev/cu.{rest}"))
    };
    names
        .iter()
        .filter(|name| callout(name).is_none_or(|twin| !names.contains(&twin)))
        .cloned()
        .collect()
}

/// Opens the controller on the serial port `path` (e.g. `/dev/ttyACM0` or
/// `COM3`). Blocks for a few seconds while the board starts up.
pub fn open(path: &str, config: WiringConfig) -> Result<Legacy, OpenError> {
    start(open_port(path)?, config, Timing::default())
}

/// Opens the serial port `path` with the controller's settings, e.g. to
/// wrap it in a [`Tap`](slotpilot_cc_wiring::Tap) before handing it to [`start`].
pub fn open_port(path: &str) -> Result<Box<dyn serialport::SerialPort>, OpenError> {
    serialport::new(path, protocol::BAUD_RATE)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(serialport::StopBits::One)
        .flow_control(serialport::FlowControl::None)
        // Linux raises DTR on every open; Windows and macOS leave it as it
        // was. Raised everywhere, the board behaves the same on all of them.
        // (The controller's original software lowers DTR right after
        // opening; how the board takes that is untested.)
        .dtr_on_open(true)
        .timeout(Duration::from_millis(20))
        .open()
        .map_err(OpenError::Port)
}

/// Sets up the controller on an already open byte stream and starts
/// reading it on a thread of its own.
///
/// Waits for the board to answer, asks for its firmware version, checks
/// `config` against it, switches to analog mode, turns off the controller's
/// own chaos handling (chaos is handled by the race logic), drops events
/// buffered from before and switches all lane power on.
pub fn start<P>(port: P, config: WiringConfig, timing: Timing) -> Result<Legacy, OpenError>
where
    P: Read + Write + Send + 'static,
{
    let mut link = Link::new(port, timing.response_timeout);
    let board = wait_for_board(&mut link, timing.startup_timeout)?;
    if let Board::Unknown(bytes) = board {
        return Err(OpenError::UnknownBoard(bytes));
    }
    // Every firmware known answers; one that does not still works.
    let firmware = match link.version() {
        Ok(firmware) => Some(firmware),
        Err(e) if is_timeout(&e) || e.kind() == io::ErrorKind::InvalidData => None,
        Err(e) => return Err(e.into()),
    };
    config
        .validate(board.inputs(), board.outputs())
        .map_err(OpenError::Config)?;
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
    let mut tracker = Tracker::new(&config, ControllerClock::new(config.tick));
    tracker.sample(&current_state(&mut link)?.sample());

    let shared = Arc::new(Shared::new(
        config.lanes.len(),
        tracker.now().unwrap_or(Timestamp::from_millis(0)),
        legacy_inputs(tracker.inputs().unwrap_or(0)),
    ));
    let controller = Arc::new(LegacyController {
        shared: shared.clone(),
        board,
        firmware,
        lanes: config.lanes.clone(),
        info: ControllerInfo {
            firmware: firmware.map(|firmware| firmware.to_string()),
            inputs: Some(usize::from(board.inputs())),
            outputs: Some(usize::from(board.outputs())),
            features: config.features(),
            ..ControllerInfo::default()
        },
    });
    let mut worker = Worker {
        link,
        tracker,
        config,
        board,
        timing,
        shared,
        last_outputs: None,
    };
    worker.send_outputs()?;

    let (passes, passes_rx) = mpsc::channel();
    let (inputs, inputs_rx) = mpsc::channel();
    thread::Builder::new()
        .name("legacy-controller".into())
        .spawn(move || worker.run(&passes, &inputs))
        .map_err(OpenError::Io)?;
    Ok(Legacy {
        connection: Connection {
            controller: controller.clone(),
            events: passes_rx,
        },
        controller,
        inputs: inputs_rx,
    })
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
/// and returns that last record with the current input state.
fn current_state<P: Read + Write>(link: &mut Link<P>) -> io::Result<protocol::EventRecord> {
    let mut record = link.next_event()?;
    for _ in 0..MAX_STALE_RECORDS {
        if !record.is_event() {
            break;
        }
        record = link.next_event()?;
    }
    Ok(record)
}

/// The legacy controller: its clock and its lane power relays.
pub struct LegacyController {
    shared: Arc<Shared>,
    board: Board,
    firmware: Option<Firmware>,
    lanes: Vec<LaneConfig>,
    info: ControllerInfo,
}

impl Controller for LegacyController {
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
            inputs: levels(self.inputs(), self.board.inputs()),
            outputs: levels(u64::from(self.outputs()), self.board.outputs()),
        })
    }

    fn info(&self) -> ControllerInfo {
        self.info.clone()
    }
}

impl LegacyController {
    /// Why the connection ended, once it has; `None` while it runs.
    pub fn ended(&self) -> Option<Ended> {
        self.shared.ended()
    }

    /// The board configuration the controller reported.
    pub fn board(&self) -> Board {
        self.board
    }

    /// The firmware version the controller reported, if it answered.
    pub fn firmware(&self) -> Option<Firmware> {
        self.firmware
    }

    /// The latest state of all inputs: input `n` is bit `n - 1`, an open
    /// input reads 1. For showing the inputs live while wiring a track.
    pub fn inputs(&self) -> u64 {
        self.shared.inputs()
    }

    /// Switches the track power of `lane` (counting from 0) on or off. The
    /// relay switches within a few milliseconds.
    pub fn set_power(&self, lane: usize, on: bool) -> Result<(), PowerError> {
        self.shared.set_lane_power(&self.lanes, lane, on)
    }

    /// Switches the track power of all lanes with a relay on or off.
    pub fn set_all_power(&self, on: bool) {
        self.shared.set_all_power(on);
    }

    /// The output mask last sent: output `n` is bit `n - 1`, set for high.
    pub fn outputs(&self) -> u16 {
        self.shared.outputs()
    }

    /// Sets every output directly to `mask` (output `n` is bit `n - 1`,
    /// set for high), e.g. to find out where a relay or light is wired,
    /// until `None` hands the outputs back to the lane power.
    pub fn set_outputs(&self, mask: Option<u16>) {
        self.shared.set_direct_outputs(mask);
    }

    /// Whether the power of `lane` is requested on.
    pub fn power(&self, lane: usize) -> Option<bool> {
        self.shared.power(&self.lanes, lane)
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
}

impl<P: Read + Write> Worker<P> {
    /// Polls the controller until it stops answering, the port fails or
    /// nobody uses the connection any more, and notes why. Dropping the
    /// senders then ends the connection's event streams.
    fn run(mut self, passes: &Sender<TrackEvent>, inputs: &Sender<InputEvent>) {
        let ended = self.poll_until_end(passes, inputs);
        self.shared.set_ended(NAME, ended);
    }

    fn poll_until_end(
        &mut self,
        passes: &Sender<TrackEvent>,
        inputs: &Sender<InputEvent>,
    ) -> Ended {
        let mut missed = 0;
        // The worker holds one reference; the controller handle the other.
        while Arc::strong_count(&self.shared) > 1 {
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

    /// Sends the outputs if due and fetches one record.
    fn poll(
        &mut self,
        passes: &Sender<TrackEvent>,
        inputs: &Sender<InputEvent>,
    ) -> io::Result<Poll> {
        self.send_outputs()?;
        let record = self.link.next_event()?;
        let events = self.tracker.sample(&record.sample());
        if let Some(now) = self.tracker.now() {
            self.shared.set_now(now);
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
    use fake::{FakeBoard, FakeState, IDLE};
    use slotpilot_cc_wiring::{ChaosButton, Input, Level, Output, RefuelInputs, Tap, Traffic};

    const WAIT: Duration = Duration::from_secs(2);

    #[test]
    fn macos_ports_are_offered_once_for_calling_out() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert_eq!(
            usable_ports(names(&[
                "/dev/cu.usbmodem1101",
                "/dev/tty.usbmodem1101",
                "/dev/tty.Bluetooth-Incoming-Port",
            ])),
            names(&["/dev/cu.usbmodem1101", "/dev/tty.Bluetooth-Incoming-Port"])
        );
        // Other systems' names stay as they are.
        assert_eq!(
            usable_ports(names(&["/dev/ttyACM0", "/dev/ttyUSB0", "COM3", "COM12"])),
            names(&["/dev/ttyACM0", "/dev/ttyUSB0", "COM3", "COM12"])
        );
    }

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
        let legacy = start(board, config(), timing()).unwrap();
        assert_eq!(legacy.controller.board(), Board::Inputs32Outputs15);
        assert_eq!(
            legacy.controller.firmware().map(|f| f.to_string()),
            Some("1.5".to_owned())
        );
        let info = legacy.controller.info();
        assert_eq!(info.firmware.as_deref(), Some("1.5"));
        assert_eq!((info.inputs, info.outputs), (Some(32), Some(15)));
        assert_eq!(info.features, config().features());
        let state = lock(&state);
        assert_eq!(&state.commands[..6], b"I0acMt");
        assert_eq!(state.chaos_logic, Some(0));
        assert_eq!(state.outputs.first(), Some(&0b1100));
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
        let legacy = start(board, config(), timing()).unwrap();
        assert_eq!(legacy.controller.firmware(), None);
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
        let legacy = start(board, config(), timing()).unwrap();
        let at = {
            let mut state = lock(&state);
            state.event(IDLE & !0b10);
            state.now
        };
        assert_eq!(
            legacy.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass {
                lane: 1,
                at: Timestamp::from_millis(u64::from(at))
            })
        );
    }

    #[test]
    fn reports_a_car_leaving_the_sensor() {
        let (board, state) = fake();
        let legacy = start(board, config(), timing()).unwrap();
        lock(&state).event(IDLE & !0b10);
        assert!(matches!(
            legacy.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 1, .. })
        ));
        let at = {
            let mut state = lock(&state);
            state.event(IDLE);
            state.now
        };
        assert_eq!(
            legacy.connection.events.recv_timeout(WAIT),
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
        let legacy = start(board, config(), timing()).unwrap();
        lock(&state).event(IDLE & !0b01);
        assert!(matches!(
            legacy.connection.events.recv_timeout(WAIT),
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
        let legacy = start(board, config(), timing()).unwrap();
        lock(&state).event(IDLE);
        assert_eq!(
            legacy
                .inputs
                .recv_timeout(WAIT)
                .map(|e| matches!(e, InputEvent::SensorFree { lane: 1, .. })),
            Ok(true)
        );
        // No stale pass, only the sensor coming free.
        assert!(matches!(
            legacy.connection.events.try_recv(),
            Ok(TrackEvent::Leave { lane: 1, .. })
        ));
        assert!(legacy.connection.events.try_recv().is_err());
    }

    #[test]
    fn reports_chaos_buttons_and_free_sensors_on_the_extra_stream() {
        let (board, state) = fake();
        let legacy = start(board, config(), timing()).unwrap();
        {
            let mut state = lock(&state);
            state.event(IDLE & !0b1_0000);
            state.event(IDLE & !0b1_0001);
            state.event(IDLE);
        }
        let events: Vec<InputEvent> = std::iter::from_fn(|| legacy.inputs.recv_timeout(WAIT).ok())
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
            legacy.connection.events.try_recv(),
            Ok(TrackEvent::Chaos { lane: Some(1), .. })
        ));
        assert!(matches!(
            legacy.connection.events.try_recv(),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
    }

    #[test]
    fn reports_a_car_at_its_refuel_sensor() {
        let (board, state) = fake();
        let mut config = config();
        config.lanes[1].refuel = Some(RefuelInputs::Sensor(low(8)));
        let legacy = start(board, config, timing()).unwrap();
        lock(&state).event(IDLE & !0b1000_0000);
        assert!(matches!(
            legacy.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::RefuelEnter { lane: 1, .. })
        ));
        lock(&state).event(IDLE);
        assert!(matches!(
            legacy.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::RefuelExit { lane: 1, .. })
        ));
    }

    #[test]
    fn chaos_buttons_are_track_events_with_their_lane() {
        let (board, state) = fake();
        let legacy = start(board, config(), timing()).unwrap();
        {
            let mut state = lock(&state);
            state.event(IDLE & !0b1_0000);
            state.event(IDLE);
            state.event(IDLE & !0b10_0000);
            state.event(IDLE);
        }
        let events = &legacy.connection.events;
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Chaos { lane: Some(1), .. })
        ));
        // Releasing a button is no event.
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Chaos { lane: None, .. })
        ));
    }

    #[test]
    fn switches_lane_power_as_every_controller_does() {
        let (board, state) = fake();
        let legacy = start(board, config(), timing()).unwrap();
        legacy.connection.controller.set_power(&[false, true]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1000));
        assert_eq!(legacy.controller.power(0), Some(false));
        // Lanes past the end are ignored.
        legacy.connection.controller.set_power(&[true, true, false]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1100));
    }

    #[test]
    fn shows_the_start_lights_on_their_outputs() {
        let (board, state) = fake();
        let mut config = config();
        config.start_lights.red = vec![
            Output {
                number: 1,
                on: Level::High,
            },
            Output {
                number: 2,
                on: Level::High,
            },
        ];
        config.start_lights.green = Some(Output {
            number: 5,
            on: Level::High,
        });
        let legacy = start(board, config, timing()).unwrap();
        let controller = &legacy.connection.controller;
        controller.set_power(&[false, false]);
        controller.set_lights(Lights {
            red: 2,
            green: false,
            yellow: false,
        });
        wait_for(&state, |s| s.outputs.last() == Some(&0b0_0011));
        controller.set_power(&[true, true]);
        controller.set_lights(Lights {
            red: 0,
            green: true,
            yellow: false,
        });
        wait_for(&state, |s| s.outputs.last() == Some(&0b1_1100));
    }

    #[test]
    fn now_follows_the_controller_clock() {
        let (board, state) = fake();
        lock(&state).now = 5_000_000;
        let legacy = start(board, config(), timing()).unwrap();
        let first = legacy.connection.controller.now();
        assert!(first >= Timestamp::from_millis(5_000_000));
        wait_for(&state, |s| s.now > 5_000_050);
        let later = legacy.connection.controller.now();
        assert!(later > first);
        assert!(later <= Timestamp::from_millis(u64::from(lock(&state).now)));
    }

    #[test]
    fn shows_the_current_inputs() {
        let (board, state) = fake();
        lock(&state).inputs = IDLE & !0b100;
        let legacy = start(board, config(), timing()).unwrap();
        assert_eq!(legacy.controller.inputs(), IDLE & !0b100);
        lock(&state).event(IDLE & !0b1000);
        assert!(legacy.inputs.recv_timeout(WAIT).is_ok());
        assert_eq!(legacy.controller.inputs(), IDLE & !0b1000);
    }

    #[test]
    fn switches_lane_power() {
        let (board, state) = fake();
        let legacy = start(board, config(), timing()).unwrap();
        assert_eq!(legacy.controller.power(0), Some(true));
        assert_eq!(legacy.controller.set_power(0, false), Ok(()));
        assert_eq!(legacy.controller.power(0), Some(false));
        wait_for(&state, |s| s.outputs.last() == Some(&0b1000));
        legacy.controller.set_all_power(false);
        wait_for(&state, |s| s.outputs.last() == Some(&0));
    }

    #[test]
    fn shows_inputs_and_outputs_as_every_controller_does() {
        let (board, state) = fake();
        lock(&state).inputs = IDLE & !0b1;
        let legacy = start(board, config(), timing()).unwrap();
        let io = legacy.connection.controller.io().unwrap();
        assert_eq!(io.inputs.len(), 32);
        assert_eq!(io.inputs[..3], [false, true, true]);
        assert_eq!(io.outputs.len(), 15);
        assert_eq!(io.outputs[..5], [false, false, true, true, false]);
    }

    #[test]
    fn a_board_without_outputs_shows_none() {
        let (board, state) = fake();
        lock(&state).board = [0x0E, 0x0E];
        let mut config = config();
        config.lanes[0].power = None;
        config.lanes[1].power = None;
        let legacy = start(board, config, timing()).unwrap();
        let io = legacy.connection.controller.io().unwrap();
        assert_eq!((io.inputs.len(), io.outputs.len()), (47, 0));
    }

    #[test]
    fn outputs_can_be_set_directly() {
        let (board, state) = fake();
        let legacy = start(board, config(), timing()).unwrap();
        legacy.controller.set_outputs(Some(0x100));
        wait_for(&state, |s| s.outputs.last() == Some(&0x100));
        assert_eq!(legacy.controller.outputs(), 0x100);
        // Lane power waits until the outputs are no longer set directly.
        legacy.controller.set_all_power(false);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(lock(&state).outputs.last(), Some(&0x100));
        legacy.controller.set_outputs(None);
        wait_for(&state, |s| s.outputs.last() == Some(&0));
    }

    #[test]
    fn a_tap_sees_every_byte_sent_and_received() {
        let (board, _state) = fake();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let tap = Tap::new(board, move |traffic| sink.lock().unwrap().push(traffic));
        let _legacy = start(tap, config(), timing()).unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], Traffic::Sent(b"I".to_vec()));
        assert_eq!(seen[1], Traffic::Received(vec![b'I', 0x0F, 0x0F]));
    }

    #[test]
    fn refreshes_the_outputs_regularly() {
        let (board, state) = fake();
        let _legacy = start(board, config(), timing()).unwrap();
        wait_for(&state, |s| s.outputs.len() >= 3);
        assert!(lock(&state).outputs.iter().all(|mask| *mask == 0b1100));
    }

    #[test]
    fn refuses_power_for_unknown_lanes_and_lanes_without_relay() {
        let (board, _state) = fake();
        let mut config = config();
        config.lanes[1].power = None;
        let legacy = start(board, config, timing()).unwrap();
        assert_eq!(
            legacy.controller.set_power(2, true),
            Err(PowerError::UnknownLane)
        );
        assert_eq!(
            legacy.controller.set_power(1, true),
            Err(PowerError::NoRelay)
        );
        assert_eq!(legacy.controller.power(1), None);
    }

    #[test]
    fn never_sends_outputs_to_a_board_without_outputs() {
        let (board, state) = fake();
        lock(&state).board = [0x0E, 0x0E];
        let mut config = config();
        config.lanes[0].power = None;
        config.lanes[1].power = None;
        let legacy = start(board, config, timing()).unwrap();
        lock(&state).event(IDLE & !0b01);
        assert!(legacy.connection.events.recv_timeout(WAIT).is_ok());
        let state = lock(&state);
        assert!(state.outputs.is_empty());
        assert!(!state.commands.contains(&b'M'));
    }

    #[test]
    fn ends_the_connection_when_the_board_stops_answering() {
        let (board, state) = fake();
        let legacy = start(board, config(), timing()).unwrap();
        lock(&state).unplugged = true;
        assert_eq!(
            legacy.connection.events.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert_eq!(
            legacy.controller.ended(),
            Some(Ended::NoAnswer { missed: 3 })
        );
    }

    #[test]
    fn stops_polling_when_the_connection_is_dropped() {
        let (board, state) = fake();
        let legacy = start(board, config(), timing()).unwrap();
        drop(legacy);
        let deadline = Instant::now() + WAIT;
        // The reader thread owns the board; it is dropped when it ends.
        while Arc::strong_count(&state) > 1 {
            assert!(Instant::now() < deadline, "reader thread still running");
            thread::sleep(Duration::from_millis(1));
        }
    }
}
