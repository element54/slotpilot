//! The USB box (8 inputs / 8 outputs, 12 inputs / 4 outputs, 16 inputs or
//! 16 outputs), running its original firmware and connected over USB with
//! two interrupt endpoints.
//!
//! The layers, from the wire up:
//! - [`protocol`] encodes requests and decodes answers, without I/O.
//! - a [`Transport`] sends one request and returns its answer: [`usb`]
//!   over USB, or a fake box in tests.
//! - the shared [`tracker`](slotpilot_cc_wiring::tracker) turns the box's input changes
//!   into passes and button presses on the box clock.
//! - [`start`] and [`open`] run the connection on a thread of its own and
//!   hand out a [`CockpitXpUsbBox`]: the common [`Connection`] plus the events and
//!   controls specific to this controller.
//! - [`Unconnected`] is a box while nothing is connected to it: it can say
//!   which inputs and outputs it has.
//!
//! Each poll sends the outputs and fetches the buffered input events, each
//! stamped by the box clock (46,875 ticks a second); the answer ends with a
//! record of the current time once the buffer is empty. Such a poll is
//! also a clock sample, from before the request to after the answer;
//! since the box serves its endpoints every 32 ms, its round trip is
//! some 32 to 64 ms.

#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod protocol;
mod unconnected;
pub mod usb;

use std::io::{self, ErrorKind};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{ClockSample, Connection, TrackEvent};
use slotpilot_core::Timestamp;

pub use unconnected::Unconnected;

use crate::shared::{CHAOS_SETTLE, Shared, cockpitxp_inputs, forward};
use crate::{CockpitXpDevice, CockpitXpHandle};
use protocol::{AnswerError, Command, Kind, Record, Sequence, TICKS_PER_SECOND, Version};
use slotpilot_cc_wiring::Ended;
use slotpilot_cc_wiring::Tap;
use slotpilot_cc_wiring::clock::ControllerClock;
use slotpilot_cc_wiring::tracker::Tracker;
use slotpilot_cc_wiring::{ConfigError, InputEvent, WiringConfig};

/// Most polls at start to empty the box's event buffer.
const MAX_STALE_POLLS: usize = 64;

/// The controller's name in the log.
const NAME: &str = "Cockpit-XP USB-Box";

/// How long to wait for one answer over USB.
pub const RESPONSE_TIMEOUT: Duration = Duration::from_millis(200);

/// Sends one request to the box and returns its answer.
pub trait Transport {
    /// Fails with [`ErrorKind::TimedOut`] if no answer arrives in time.
    fn transfer(&mut self, request: &[u8]) -> io::Result<Vec<u8>>;

    /// Reads and drops an answer that a transfer cut off by its timeout
    /// left behind, so that it is not taken for the next one's; returns
    /// how many bytes that was.
    fn drain(&mut self) -> usize {
        0
    }
}

impl<T: Transport> Transport for Tap<T> {
    fn transfer(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        self.exchange(request, |inner, request| inner.transfer(request))
    }

    fn drain(&mut self) -> usize {
        self.get_mut().drain()
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn transfer(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        (**self).transfer(request)
    }

    fn drain(&mut self) -> usize {
        (**self).drain()
    }
}

/// Intervals of the connection. The host clock is used only for these,
/// never for race timing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// Pause between polls while no events are buffered.
    pub idle_poll: Duration,
    /// Unanswered requests in a row after which the box counts as
    /// disconnected.
    pub max_missed: u32,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            idle_poll: Duration::from_millis(5),
            max_missed: 5,
        }
    }
}

/// An open connection to a USB box.
pub struct CockpitXpUsbBox {
    /// Passes and freed sensors on the box clock, as every connector
    /// delivers them.
    pub connection: Connection,
    /// The same controller as in `connection`, with its extra controls.
    pub controller: Arc<CockpitXpUsbBoxController>,
    /// Everything else the box reports, as for the Arduino Due controller:
    /// sensors freed, refuel points, chaos buttons, raw input changes and
    /// lost events. Nobody has to read this; it may be dropped.
    pub inputs: Receiver<InputEvent>,
}

/// Why a box could not be opened.
#[derive(Debug)]
pub enum OpenError {
    /// No USB box is plugged in.
    NotFound,
    /// No box plugged in has this box number.
    NoSuchBox(u8),
    /// No box number was given, but this many boxes are plugged in.
    SeveralBoxes(usize),
    /// Talking to the box failed.
    Io(io::Error),
    /// The box gave an answer that does not fit the request.
    Answer(AnswerError),
    /// The box is a kind of device this connector does not drive.
    UnknownKind(u8),
    /// The configuration does not fit the box.
    Config(ConfigError),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::NotFound => write!(f, "no Cockpit-XP USB-Box is plugged in"),
            OpenError::NoSuchBox(n) => write!(f, "no Cockpit-XP USB-Box has box number {n}"),
            OpenError::SeveralBoxes(n) => {
                write!(
                    f,
                    "{n} Cockpit-XP USB-Boxes are plugged in; which one needs a box number"
                )
            }
            OpenError::Io(e) if e.kind() == ErrorKind::TimedOut => {
                write!(f, "the Cockpit-XP USB-Box does not answer")
            }
            OpenError::Io(e) => write!(f, "USB I/O failed: {e}"),
            OpenError::Answer(e) => write!(f, "{e}"),
            OpenError::UnknownKind(code) => write!(f, "unknown kind of box {code}"),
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

impl From<AnswerError> for OpenError {
    fn from(e: AnswerError) -> OpenError {
        OpenError::Answer(e)
    }
}

/// Opens the USB box with box number `box_number` and starts reading it.
/// A box whose firmware does not know its number counts as number 1.
/// Without a number, the only box plugged in is taken, whatever its
/// number; with several plugged in, which one is meant needs a number.
pub fn open(box_number: Option<u8>, config: WiringConfig) -> Result<CockpitXpUsbBox, OpenError> {
    open_with(box_number, config, |transport| transport)
}

/// Opens the USB box with box number `box_number` as [`open`] does, but
/// reads it through what `wrap` makes of its transport, e.g. a
/// [`Tap`] that watches every request and answer.
pub fn open_with<T>(
    box_number: Option<u8>,
    config: WiringConfig,
    wrap: impl FnOnce(usb::UsbTransport) -> T,
) -> Result<CockpitXpUsbBox, OpenError>
where
    T: Transport + Send + 'static,
{
    let transport = open_transport(box_number)?;
    start(wrap(transport), config, Timing::default())
}

/// Opens the USB box that [`open`] takes for `box_number`, without setting
/// it up.
pub fn open_transport(box_number: Option<u8>) -> Result<usb::UsbTransport, OpenError> {
    let opened = usb::find()?
        .into_iter()
        .map(|found| found.open(RESPONSE_TIMEOUT));
    pick(opened, box_number)
}

/// The box with `box_number` among the boxes `opened` one by one, or the
/// only one without a number. A box
/// that cannot be opened (no rights to it, or in use by another program)
/// is skipped, but its error is what is reported if no box fits, since it
/// may be the box wanted.
fn pick<T: Transport>(
    opened: impl IntoIterator<Item = io::Result<T>>,
    box_number: Option<u8>,
) -> Result<T, OpenError> {
    let Some(box_number) = box_number else {
        let mut opened: Vec<_> = opened.into_iter().collect();
        return match opened.len() {
            0 => Err(OpenError::NotFound),
            1 => opened.remove(0).map_err(OpenError::Io),
            several => Err(OpenError::SeveralBoxes(several)),
        };
    };
    let mut any = false;
    let mut failure = None;
    for candidate in opened {
        any = true;
        let mut transport = match candidate {
            Ok(transport) => transport,
            Err(error) => {
                tracing::debug!("{NAME}: skipped one that cannot be opened: {error}");
                failure.get_or_insert(error);
                continue;
            }
        };
        let found = identify(&mut transport)?.box_number.unwrap_or(1);
        if found == box_number {
            return Ok(transport);
        }
        tracing::debug!("{NAME}: skipped box {found}, looking for box {box_number}");
    }
    match failure {
        Some(error) => Err(OpenError::Io(error)),
        None if any => Err(OpenError::NoSuchBox(box_number)),
        None => Err(OpenError::NotFound),
    }
}

/// What a box says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    pub kind: Kind,
    pub version: Version,
    /// `None` if the firmware is too old to know it.
    pub box_number: Option<u8>,
}

impl Identity {
    /// How the service tells this box apart from others:
    /// `cockpitxp-usb-box:<box number>`, a box whose firmware does not know
    /// its number counting as number 1, as when it is looked for.
    pub fn device_id(&self) -> String {
        format!("cockpitxp-usb-box:{}", self.box_number.unwrap_or(1))
    }
}

impl CockpitXpDevice for Identity {
    fn inputs(&self) -> u8 {
        self.kind.inputs()
    }

    fn outputs(&self) -> u8 {
        self.kind.outputs()
    }

    fn firmware(&self) -> Option<String> {
        Some(self.version.to_string())
    }
}

/// Asks the box what it is.
pub fn identify<T: Transport>(transport: &mut T) -> Result<Identity, OpenError> {
    let version = protocol::parse_version(&transport.transfer(&Command::Version.encode())?)?;
    let kind = protocol::parse_kind(&transport.transfer(&Command::Kind.encode())?)?;
    let box_number = if version.has_box_number() {
        Some(protocol::parse_box_number(
            &transport.transfer(&Command::BoxNumber.encode())?,
        )?)
    } else {
        None
    };
    Ok(Identity {
        kind,
        version,
        box_number,
    })
}

/// Asks the box what it is and refuses a kind this connector does not
/// drive.
fn identify_known<T: Transport>(transport: &mut T) -> Result<Identity, OpenError> {
    let identity = identify(transport)?;
    match identity.kind {
        Kind::Unknown(code) => Err(OpenError::UnknownKind(code)),
        _ => Ok(identity),
    }
}

/// Sets up the box on an open transport and starts reading it on a thread
/// of its own.
///
/// Asks what the box is, checks `config` against it, turns its inputs into
/// plain analog inputs, drops events buffered from before and switches all
/// lane power on.
pub fn start<T>(
    mut transport: T,
    config: WiringConfig,
    timing: Timing,
) -> Result<CockpitXpUsbBox, OpenError>
where
    T: Transport + Send + 'static,
{
    let identity = identify_known(&mut transport)?;
    let kind = identity.kind;
    config
        .validate(kind.inputs(), kind.outputs())
        .map_err(OpenError::Config)?;
    match identity.box_number {
        Some(number) => tracing::info!("{NAME} {number}: {kind:?}, firmware {}", identity.version),
        None => tracing::info!("{NAME}: {kind:?}, firmware {}", identity.version),
    }
    if kind.inputs() > 0 {
        let commands = [
            Command::NoDigitalInputs {
                wide: identity.version.wide_digital_mask(),
            },
            Command::Mode(0),
        ];
        for command in commands {
            protocol::parse_echo(command, &transport.transfer(&command.encode())?)?;
        }
    }

    let shared = Arc::new(Shared::new(
        config.lanes.len(),
        Timestamp::from_millis(0),
        0,
    ));
    let mut worker = Worker {
        transport,
        tracker: Tracker::new(&config, ControllerClock::per_second(TICKS_PER_SECOND))
            .settle_chaos(CHAOS_SETTLE),
        sequence: Sequence::default(),
        config,
        kind,
        timing,
        shared: shared.clone(),
        cut_off: false,
    };
    let switched_on = worker.drop_stale_events()?;
    let controller = Arc::new(CockpitXpUsbBoxController::new(
        shared,
        identity,
        &worker.config,
        Some(identity.device_id()),
    ));

    let (passes, passes_rx) = mpsc::channel();
    let (inputs, inputs_rx) = mpsc::channel();
    thread::Builder::new()
        .name("cockpitxp-box".into())
        .spawn(move || worker.run(switched_on, &passes, &inputs))
        .map_err(OpenError::Io)?;
    Ok(CockpitXpUsbBox {
        connection: Connection {
            controller: controller.clone(),
            events: passes_rx,
        },
        controller,
        inputs: inputs_rx,
    })
}

/// The USB box: its clock and its lane power relays.
///
/// A relay switched with [`set_power`](CockpitXpHandle::set_power) switches
/// with the next poll.
pub type CockpitXpUsbBoxController = CockpitXpHandle<Identity>;

impl CockpitXpUsbBoxController {
    /// What the box said about itself.
    pub fn identity(&self) -> Identity {
        self.device()
    }
}

/// The reader thread's state.
struct Worker<T> {
    transport: T,
    tracker: Tracker,
    sequence: Sequence,
    config: WiringConfig,
    kind: Kind,
    timing: Timing,
    shared: Arc<Shared>,
    /// The last transfer timed out, and its answer may still be waiting.
    cut_off: bool,
}

impl<T: Transport> Worker<T> {
    /// Polls until the box has no more buffered events and takes only the
    /// final state, so events from before the start are not reported.
    /// Returns the chaos switches that are on.
    fn drop_stale_events(&mut self) -> Result<Vec<InputEvent>, OpenError> {
        for _ in 0..MAX_STALE_POLLS {
            let (records, _, _) = self.poll_records()?;
            for record in records.iter().filter(|record| record.is_event()) {
                self.sequence.next(record.sequence);
            }
            if let Some(now) = records.iter().find(|record| !record.is_event()) {
                return Ok(self.take(&[*now]));
            }
        }
        Err(OpenError::Io(ErrorKind::InvalidData.into()))
    }

    /// Sends the outputs and returns the records of the answer, with the
    /// host time before the request and after the answer.
    fn poll_records(&mut self) -> io::Result<(Vec<Record>, Instant, Instant)> {
        let outputs = if self.kind.outputs() > 0 {
            self.shared.wanted_outputs(&self.config)
        } else {
            0
        };
        let command = Command::Poll {
            outputs,
            bytes: self.kind.output_bytes(),
        };
        let sent = Instant::now();
        let answer = self.transport.transfer(&command.encode())?;
        let received = Instant::now();
        self.shared.sent_outputs(outputs);
        let records =
            protocol::parse_poll(&answer).map_err(|e| io::Error::new(ErrorKind::InvalidData, e))?;
        Ok((records, sent, received))
    }

    /// Feeds records to the tracker and returns what they report.
    fn take(&mut self, records: &[Record]) -> Vec<InputEvent> {
        let mut events = Vec::new();
        for record in records {
            let lost = if record.is_event() {
                self.sequence.next(record.sequence)
            } else {
                0
            };
            events.extend(self.tracker.sample(&record.sample(lost)));
        }
        if let Some(now) = self.tracker.now() {
            self.shared.set_now(now);
        }
        if let Some(inputs) = self.tracker.inputs() {
            self.shared.set_inputs(cockpitxp_inputs(inputs));
        }
        events
    }

    /// Polls the box until it stops answering, the transfer fails or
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
            // After a timeout the answer cut off may still wait at the
            // box, to be read for the next request's: it is dropped, and
            // the next answer is no clock sample all the same.
            let in_step = !std::mem::take(&mut self.cut_off);
            if !in_step {
                let dropped = self.transport.drain();
                if dropped > 0 {
                    tracing::debug!("{NAME}: dropped an answer of {dropped} bytes that came late");
                }
            }
            let (records, sent, received) = match self.poll_records() {
                Ok(polled) => polled,
                Err(e) if e.kind() == ErrorKind::TimedOut => {
                    self.cut_off = true;
                    missed += 1;
                    tracing::debug!("{NAME}: no answer ({missed} in a row)");
                    if missed >= self.timing.max_missed {
                        return Ended::NoAnswer { missed };
                    }
                    continue;
                }
                Err(e) => return e.into(),
            };
            missed = 0;
            let more = records.last().is_some_and(Record::is_event);
            let events = self.take(&records);
            // Only an answer that ends with the current time tells when
            // the box answered.
            if in_step && let Some(now) = records.last().filter(|record| !record.is_event()) {
                self.shared.sampled(ClockSample {
                    sent,
                    device: self.tracker.timestamp(now.time),
                    received,
                });
            }
            if !forward(events, &self.config, passes, inputs) {
                return Ended::Closed;
            }
            if !more {
                thread::sleep(self.timing.idle_poll);
            }
        }
        Ended::Closed
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Mutex, MutexGuard};

    use super::*;
    use crate::PowerError;
    use fake::{FakeBox, FakeBoxState, IDLE, TICKS_PER_POLL};
    use slotpilot_cc::{Controller, Lanes, Lights};
    use slotpilot_cc_wiring::{
        ChaosButton, Input, LaneConfig, Level, Output, StartLightOutputs, Tap, Traffic,
    };

    const WAIT: Duration = Duration::from_secs(2);

    fn timing() -> Timing {
        Timing {
            idle_poll: Duration::from_millis(1),
            max_missed: 3,
        }
    }

    fn low(number: u8) -> Input {
        Input {
            number,
            active: Level::Low,
        }
    }

    /// Two lanes on inputs 1 and 2 with relays on outputs 3 and 4 (on =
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

    fn lock(state: &Arc<Mutex<FakeBoxState>>) -> MutexGuard<'_, FakeBoxState> {
        state.lock().unwrap()
    }

    fn wait_for(state: &Arc<Mutex<FakeBoxState>>, condition: impl Fn(&FakeBoxState) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !condition(&lock(state)) {
            assert!(Instant::now() < deadline, "condition not met in time");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// The timestamp of `ticks` on the box clock.
    fn at(ticks: u32) -> Timestamp {
        Timestamp::from_duration(Duration::from_nanos(
            u64::from(ticks) * 1_000_000_000 / u64::from(TICKS_PER_SECOND),
        ))
    }

    fn numbered(number: u8) -> io::Result<FakeBox> {
        let (fake, state) = FakeBox::new();
        lock(&state).box_number = number;
        Ok(fake)
    }

    #[test]
    fn picks_the_box_with_the_wanted_number() {
        let picked = pick([numbered(1), numbered(2)], Some(2)).unwrap();
        assert_eq!(lock(&picked.0).box_number, 2);
        // A box whose firmware does not know its number is number 1.
        let (old, state) = FakeBox::new();
        lock(&state).firmware = (3, 5);
        assert!(pick([Ok(old)], Some(1)).is_ok());

        assert!(matches!(
            pick(Vec::<io::Result<FakeBox>>::new(), Some(1)),
            Err(OpenError::NotFound)
        ));
        assert!(matches!(
            pick([numbered(1)], Some(2)),
            Err(OpenError::NoSuchBox(2))
        ));
    }

    #[test]
    fn without_a_number_picks_the_only_box_whatever_its_number() {
        let picked = pick([numbered(3)], None).unwrap();
        assert_eq!(lock(&picked.0).box_number, 3);
        assert!(matches!(
            pick(Vec::<io::Result<FakeBox>>::new(), None),
            Err(OpenError::NotFound)
        ));
        // Which of several is meant cannot be guessed.
        assert!(matches!(
            pick([numbered(1), numbered(2)], None),
            Err(OpenError::SeveralBoxes(2))
        ));
        // Not even if one of them cannot be opened.
        let denied = || Err(io::Error::from(ErrorKind::PermissionDenied));
        assert!(matches!(
            pick([denied(), numbered(2)], None),
            Err(OpenError::SeveralBoxes(2))
        ));
        assert!(matches!(
            pick([denied()], None),
            Err(OpenError::Io(e)) if e.kind() == ErrorKind::PermissionDenied
        ));
    }

    #[test]
    fn a_box_that_cannot_be_opened_tells_why() {
        // Without the rights to the device, saying there is no such box
        // would hide the cause.
        let denied = || Err(io::Error::from(ErrorKind::PermissionDenied));
        assert!(matches!(
            pick([denied()], Some(1)),
            Err(OpenError::Io(e)) if e.kind() == ErrorKind::PermissionDenied
        ));
        assert!(pick([denied(), numbered(2)], Some(2)).is_ok());
        assert!(matches!(
            pick([denied(), numbered(1)], Some(2)),
            Err(OpenError::Io(e)) if e.kind() == ErrorKind::PermissionDenied
        ));
    }

    #[test]
    fn start_sets_up_the_box() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        let identity = usb_box.controller.identity();
        assert_eq!(identity.kind, Kind::Inputs8Outputs8);
        assert_eq!(identity.version.to_string(), "3.10");
        assert_eq!(identity.box_number, Some(1));
        let info = usb_box.controller.info();
        assert_eq!(info.firmware.as_deref(), Some("3.10"));
        assert_eq!((info.inputs, info.outputs), (Some(8), Some(8)));
        assert_eq!(info.features, config().features());
        let state = lock(&state);
        assert_eq!(state.commands()[..6], [0x00, b'B', b'E', b'?', b'C', b'>']);
        assert_eq!(state.requests[3], [b'?', 0]);
        assert_eq!(state.requests[4], [b'C', 0]);
        // No lane power until the service asks for it.
        assert_eq!(state.requests[5], [b'>', 0]);
    }

    #[test]
    fn names_its_numbered_pins_and_its_box_number() {
        let (fake, state) = FakeBox::new();
        lock(&state).box_number = 2;
        let info = start(fake, config(), timing()).unwrap().controller.info();
        assert_eq!(info.device_id.as_deref(), Some("cockpitxp-usb-box:2"));
        assert_eq!(info.pins.len(), 8);
        assert!(
            info.pins
                .iter()
                .all(|pin| pin.input && pin.output && pin.label.is_empty())
        );
        // 12 inputs and 4 outputs.
        let (fake, state) = FakeBox::new();
        lock(&state).kind = 11;
        let pins = start(fake, config(), timing())
            .unwrap()
            .controller
            .info()
            .pins;
        let both: Vec<u8> = pins
            .iter()
            .filter(|pin| pin.input && pin.output)
            .map(|pin| pin.number)
            .collect();
        assert_eq!(both, [1, 2, 3, 4]);
        assert_eq!(pins.len(), 12);
        // 16 outputs, no inputs.
        let (fake, state) = FakeBox::new();
        lock(&state).kind = 10;
        let pins = start(fake, WiringConfig::new(vec![]), timing())
            .unwrap()
            .controller
            .info()
            .pins;
        assert_eq!(pins.len(), 16);
        assert!(pins.iter().all(|pin| pin.output && !pin.input));
    }

    #[test]
    fn a_box_without_a_box_number_counts_as_number_1() {
        let (fake, state) = FakeBox::new();
        lock(&state).firmware = (3, 5);
        lock(&state).box_number = 4;
        let info = start(fake, config(), timing()).unwrap().controller.info();
        assert_eq!(info.device_id.as_deref(), Some("cockpitxp-usb-box:1"));
    }

    #[test]
    fn newer_firmware_takes_a_wide_digital_mask() {
        let (fake, state) = FakeBox::new();
        lock(&state).firmware = (10, 12);
        start(fake, config(), timing()).unwrap();
        assert_eq!(lock(&state).requests[3], [b'?', 0, 0]);
    }

    #[test]
    fn old_firmware_has_no_box_number() {
        let (fake, state) = FakeBox::new();
        lock(&state).firmware = (3, 5);
        let usb_box = start(fake, config(), timing()).unwrap();
        assert_eq!(usb_box.controller.identity().box_number, None);
        assert!(!lock(&state).commands().contains(&b'E'));
    }

    #[test]
    fn refuses_an_unknown_kind_of_box() {
        let (fake, state) = FakeBox::new();
        lock(&state).kind = 15;
        assert!(matches!(
            start(fake, config(), timing()),
            Err(OpenError::UnknownKind(15))
        ));
    }

    #[test]
    fn refuses_a_config_that_does_not_fit_the_box() {
        let (fake, state) = FakeBox::new();
        lock(&state).kind = 5;
        assert!(matches!(
            start(fake, config(), timing()),
            Err(OpenError::Config(ConfigError::NoSuchOutput(3)))
        ));
    }

    #[test]
    fn gives_up_when_the_box_never_answers() {
        let (fake, state) = FakeBox::new();
        lock(&state).unplugged = true;
        assert!(matches!(
            start(fake, config(), timing()),
            Err(OpenError::Io(e)) if e.kind() == ErrorKind::TimedOut
        ));
    }

    #[test]
    fn a_box_without_inputs_is_not_set_up_for_them() {
        let (fake, state) = FakeBox::new();
        lock(&state).kind = 10;
        let config = WiringConfig::new(vec![]);
        start(fake, config, timing()).unwrap();
        let commands = lock(&state).commands();
        assert!(!commands.contains(&b'?') && !commands.contains(&b'C'));
        // Two bytes of outputs.
        assert_eq!(lock(&state).requests[3], [b'>', 0, 0]);
    }

    #[test]
    fn reports_a_pass_with_the_box_time() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        let now = {
            let mut state = lock(&state);
            state.event(IDLE & !0b10);
            state.now
        };
        assert_eq!(
            usb_box.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass {
                lane: 1,
                at: at(now)
            })
        );
    }

    #[test]
    fn a_lane_with_only_a_relay_is_switched_but_makes_no_passes() {
        let (fake, state) = FakeBox::new();
        let mut config = config();
        config.lanes[0].sensor = None;
        let usb_box = start(fake, config, timing()).unwrap();
        lock(&state).event(IDLE & !0b01);
        lock(&state).event(IDLE & !0b11);
        assert!(matches!(
            usb_box.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 1, .. })
        ));
        usb_box.connection.controller.set_power(&[true, false]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b0100));
        assert_eq!(usb_box.controller.power(0), Some(true));
        assert!(!matches!(
            usb_box.connection.events.try_recv(),
            Ok(TrackEvent::Pass { .. })
        ));
    }

    #[test]
    fn reports_a_car_leaving_the_sensor() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        lock(&state).event(IDLE & !0b01);
        lock(&state).now += 2_000;
        let now = {
            let mut state = lock(&state);
            state.event(IDLE);
            state.now
        };
        let events = &usb_box.connection.events;
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
        assert_eq!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Leave {
                lane: 0,
                at: at(now)
            })
        );
    }

    #[test]
    fn drops_events_buffered_before_the_start() {
        let (fake, state) = FakeBox::new();
        {
            let mut state = lock(&state);
            state.max_records = 2;
            state.event(IDLE & !0b01);
            state.event(IDLE);
            state.event(IDLE & !0b10);
        }
        let usb_box = start(fake, config(), timing()).unwrap();
        assert_eq!(usb_box.controller.inputs(), u64::from(IDLE & !0b10));
        lock(&state).event(IDLE);
        assert!(matches!(
            usb_box.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Leave { lane: 1, .. })
        ));
        // No stale pass, and no events counted as lost.
        let extra: Vec<InputEvent> = usb_box.inputs.try_iter().collect();
        assert!(
            !extra
                .iter()
                .any(|e| matches!(e, InputEvent::EventsLost { .. }))
        );
    }

    #[test]
    fn fetches_more_events_than_fit_in_one_answer() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        {
            let mut state = lock(&state);
            state.max_records = 2;
            for _ in 0..3 {
                state.event(IDLE & !0b01);
                state.now += 100;
                state.event(IDLE);
                state.now += 100;
            }
        }
        let passes = std::iter::from_fn(|| usb_box.connection.events.recv_timeout(WAIT).ok())
            .filter(|e| matches!(e, TrackEvent::Pass { .. }))
            .take(3)
            .count();
        assert_eq!(passes, 3);
    }

    #[test]
    fn reports_lost_events_by_their_sequence_numbers() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        {
            let mut state = lock(&state);
            state.event(IDLE & !0b01);
            state.skip = 2;
            state.event(IDLE);
        }
        let lost = std::iter::from_fn(|| usb_box.inputs.recv_timeout(WAIT).ok())
            .find(|e| matches!(e, InputEvent::EventsLost { .. }));
        assert_eq!(lost, Some(InputEvent::EventsLost { count: 2 }));
    }

    #[test]
    fn a_start_button_held_is_a_track_event() {
        let mut config = config();
        config.start_buttons = vec![low(8)];
        config.start_hold = Duration::from_millis(100);
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config, timing()).unwrap();
        {
            let mut state = lock(&state);
            state.event(IDLE & !0b1000_0000);
            state.now += TICKS_PER_SECOND / 5;
        }
        assert!(matches!(
            usb_box.connection.events.recv_timeout(WAIT),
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
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config, timing()).unwrap();
        lock(&state).event(IDLE & !0b1000_0000);
        assert!(matches!(
            usb_box.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Ready { lane: 1, .. })
        ));
    }

    #[test]
    fn chaos_buttons_are_track_events_with_their_lane() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        {
            let mut state = lock(&state);
            for inputs in [IDLE & !0b1_0000, IDLE, IDLE & !0b10_0000] {
                state.event(inputs);
                state.now += HELD;
            }
        }
        let events = &usb_box.connection.events;
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Chaos { lanes, .. }) if lanes == Lanes::from(1)
        ));
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Chaos { lanes, .. }) if lanes.is_empty()
        ));
    }

    #[test]
    fn an_input_with_several_roles_reports_each() {
        let (fake, state) = FakeBox::new();
        let mut config = config();
        // Start/finish of lane 1 ends its refuel zone and is a chaos
        // button of both lanes.
        config.lanes[0].refuel = Some(slotpilot_cc_wiring::RefuelInputs::Zone {
            entry: low(8),
            exit: low(1),
        });
        config.chaos_buttons = [0, 1]
            .map(|lane| ChaosButton {
                input: low(1),
                lane: Some(lane),
                switch: false,
            })
            .to_vec();
        let usb_box = start(fake, config, timing()).unwrap();
        {
            let mut state = lock(&state);
            for inputs in [IDLE & !0b1, IDLE] {
                state.event(inputs);
                state.now += HELD;
            }
        }
        let events = &usb_box.connection.events;
        let next = || events.recv_timeout(WAIT).unwrap();
        assert!(matches!(next(), TrackEvent::RefuelExit { lane: 0, .. }));
        assert!(matches!(next(), TrackEvent::Pass { lane: 0, .. }));
        // The button counts once held long enough, once for both lanes.
        let chaos = loop {
            match next() {
                TrackEvent::Chaos { lanes, .. } => break lanes,
                TrackEvent::Leave { lane: 0, .. } => {}
                other => panic!("not expected: {other:?}"),
            }
        };
        assert_eq!(chaos, Lanes::from([0, 1]));
    }

    /// Ticks an input is held long enough to count: 40 ms.
    const HELD: u32 = TICKS_PER_SECOND / 25;

    /// A chaos switch on input 7 without a lane.
    fn with_switch() -> WiringConfig {
        let mut config = config();
        config.chaos_buttons = vec![ChaosButton {
            input: low(7),
            lane: None,
            switch: true,
        }];
        config
    }

    const SWITCHED: u16 = IDLE & !0b100_0000;

    #[test]
    fn closing_lets_go_of_the_box_while_the_controller_is_still_held() {
        struct Held(FakeBox, #[allow(dead_code)] Arc<()>);
        impl Transport for Held {
            fn transfer(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
                self.0.transfer(request)
            }
        }
        let (fake, _state) = FakeBox::new();
        let open = Arc::new(());
        let usb_box = start(Held(fake, open.clone()), config(), timing()).unwrap();
        usb_box.controller.close();
        assert_eq!(usb_box.controller.ended(), Some(Ended::Closed));
        assert_eq!(Arc::strong_count(&open), 1);
    }

    #[test]
    fn interference_on_a_chaos_switch_is_ignored() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, with_switch(), timing()).unwrap();
        {
            // A pulse of 2 ticks (0.04 ms), as seen on a track.
            let mut state = lock(&state);
            state.event(SWITCHED);
            state.now += 2;
            state.event(IDLE);
            state.now += HELD;
            state.event(IDLE & !0b01);
        }
        assert!(matches!(
            usb_box.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
    }

    #[test]
    fn a_chaos_switch_goes_off_although_its_last_events_were_lost() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, with_switch(), timing()).unwrap();
        let events = &usb_box.connection.events;
        lock(&state).event(SWITCHED);
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::ChaosSwitch { on: true, .. })
        ));
        {
            // Bouncing as it goes off fills the buffer of the box, so only
            // its current state tells that it is off.
            let mut state = lock(&state);
            state.event(IDLE);
            state.now += 2;
            state.event(SWITCHED);
            state.skip = 9;
        }
        wait_for(&state, |s| s.buffer.is_empty());
        lock(&state).inputs = IDLE;
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::ChaosSwitch { on: false, .. })
        ));
    }

    #[test]
    fn a_chaos_switch_on_at_connecting_is_reported() {
        let (fake, state) = FakeBox::new();
        lock(&state).inputs = SWITCHED;
        let usb_box = start(fake, with_switch(), timing()).unwrap();
        assert!(matches!(
            usb_box.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::ChaosSwitch { on: true, .. })
        ));
    }

    #[test]
    fn no_relay_is_on_before_the_service_asks_for_power() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        wait_for(&state, |s| s.outputs.len() >= 3);
        assert!(lock(&state).outputs.iter().all(|mask| mask & 0b1100 == 0));
        usb_box.connection.controller.set_power(&[true, true]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1100));
    }

    #[test]
    fn switches_lane_power_with_the_next_poll() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        usb_box.connection.controller.set_power(&[false, true]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1000));
        assert_eq!(usb_box.controller.power(0), Some(false));
        usb_box.controller.set_all_power(false);
        wait_for(&state, |s| s.outputs.last() == Some(&0));
        assert_eq!(
            usb_box.controller.set_power(2, true),
            Err(PowerError::UnknownLane)
        );
    }

    #[test]
    fn shows_the_start_lights_with_the_next_poll() {
        let (fake, state) = FakeBox::new();
        let mut config = config();
        config.start_lights = vec![StartLightOutputs {
            yellow: Some(Output {
                number: 8,
                on: Level::High,
            }),
            ..StartLightOutputs::default()
        }];
        let usb_box = start(fake, config, timing()).unwrap();
        let controller = &usb_box.connection.controller;
        controller.set_power(&[false, false]);
        controller.set_lights(Lights::f1(0, false, true));
        wait_for(&state, |s| s.outputs.last() == Some(&0x80));
        controller.set_lights(Lights::default());
        wait_for(&state, |s| s.outputs.last() == Some(&0));
    }

    #[test]
    fn outputs_can_be_set_directly() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        usb_box.controller.set_outputs(Some(0x81));
        wait_for(&state, |s| s.outputs.last() == Some(&0x81));
        assert_eq!(usb_box.controller.outputs(), 0x81);
        usb_box.controller.set_all_power(true);
        usb_box.controller.set_outputs(None);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1100));
    }

    #[test]
    fn shows_inputs_and_outputs_as_every_controller_does() {
        let (fake, state) = FakeBox::new();
        lock(&state).inputs = IDLE & !0b1;
        let usb_box = start(fake, config(), timing()).unwrap();
        usb_box.connection.controller.set_power(&[true, true]);
        wait_for(&state, |s| s.outputs.last() == Some(&0b1100));
        let io = usb_box.connection.controller.io().unwrap();
        assert_eq!(io.inputs.len(), 8);
        assert_eq!(io.inputs[..3], [false, true, true]);
        assert_eq!(io.outputs.len(), 8);
        assert_eq!(io.outputs[..5], [false, false, true, true, false]);
    }

    #[test]
    fn now_follows_the_box_clock() {
        let (fake, state) = FakeBox::new();
        lock(&state).now = 46_875 * 60;
        let usb_box = start(fake, config(), timing()).unwrap();
        let first = usb_box.connection.controller.now();
        assert!(first >= Timestamp::from_millis(60_000));
        wait_for(&state, |s| s.now > 46_875 * 60 + 10 * TICKS_PER_POLL);
        let later = usb_box.connection.controller.now();
        assert!(later > first);
        assert!(later <= at(lock(&state).now));
    }

    #[test]
    fn polls_ending_with_the_box_time_are_clock_samples() {
        let (fake, state) = FakeBox::new();
        lock(&state).now = 46_875 * 60;
        let usb_box = start(fake, config(), timing()).unwrap();
        let controller = usb_box.connection.controller.clone();
        wait_for(&state, |s| s.polls.len() > 10);
        let sample = controller.clock_sample().unwrap();
        assert!(sample.sent <= sample.received);
        let polled = lock(&state)
            .polls
            .iter()
            .find(|(_, time)| time.map(at) == Some(sample.device))
            .copied()
            .expect("a poll answered with the sample's time");
        assert!(sample.sent <= polled.0 && polled.0 <= sample.received);

        // Without the record of the current time, a poll is no sample.
        lock(&state).without_time = true;
        let polls = lock(&state).polls.len();
        wait_for(&state, |s| s.polls.len() > polls + 2);
        controller.clock_sample();
        let polls = lock(&state).polls.len();
        wait_for(&state, |s| s.polls.len() > polls + 5);
        assert_eq!(controller.clock_sample(), None);

        lock(&state).without_time = false;
        let polls = lock(&state).polls.len();
        wait_for(&state, |s| s.polls.len() > polls + 2);
        assert!(controller.clock_sample().unwrap().device > sample.device);
    }

    #[test]
    fn an_answer_left_by_a_timeout_is_no_clock_sample() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        let controller = usb_box.connection.controller.clone();
        wait_for(&state, |s| s.polls.len() > 3);
        lock(&state).late = 1;
        wait_for(&state, |s| s.late == 0);
        let polls = lock(&state).polls.len();
        wait_for(&state, |s| s.polls.len() > polls + 2);
        controller.clock_sample();
        for _ in 0..5 {
            let polls = lock(&state).polls.len();
            wait_for(&state, |s| s.polls.len() > polls + 2);
            let sample = controller.clock_sample().expect("a clock sample");
            let polled = lock(&state)
                .polls
                .iter()
                .find(|(_, time)| time.map(at) == Some(sample.device))
                .copied()
                .expect("a poll answered with the sample's time");
            assert!(sample.sent <= polled.0 && polled.0 <= sample.received);
        }
    }

    #[test]
    fn a_tap_sees_every_request_and_answer() {
        let (fake, _state) = FakeBox::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let tap = Tap::new(fake, move |traffic| sink.lock().unwrap().push(traffic));
        let _usb_box = start(tap, config(), timing()).unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], Traffic::Sent(vec![0x00]));
        assert_eq!(seen[1], Traffic::Received(vec![0x00, 0x00, 10, 3]));
    }

    /// Plays back requests and answers recorded from a real box, then
    /// stops answering. A request other than the recorded one gets no
    /// answer either.
    type Script = VecDeque<(&'static [u8], &'static [u8])>;

    struct Recorded(Arc<Mutex<Script>>);

    impl Transport for Recorded {
        fn transfer(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
            let mut script = self.0.lock().unwrap();
            match script.front() {
                Some((expected, answer)) if *expected == request => {
                    let answer = answer.to_vec();
                    script.pop_front();
                    Ok(answer)
                }
                _ => Err(ErrorKind::TimedOut.into()),
            }
        }
    }

    #[test]
    fn connects_as_a_real_box_answered() {
        // Recorded in the connector test from an 8-input, 8-output box with
        // firmware 3.10 and box number 2, nothing configured: the first
        // poll brings one event from before the connection.
        let script: Script = VecDeque::from([
            (&[0x00][..], &[0x00, 0x00, 0x0a, 0x03][..]),
            (&[0x42], &[0x42, 0x01]),
            (&[0x45], &[0x45, 0x02]),
            (&[0x3f, 0x00], &[0x3f]),
            (&[0x43, 0x00], &[0x43]),
            (
                &[0x3e, 0x00],
                &[
                    0x3e, 0x03, 0x00, 0x3f, 0x00, 0x84, 0x11, 0x12, 0x00, //
                    0x00, 0x00, 0x3f, 0x00, 0xf2, 0x28, 0x12, 0x00,
                ],
            ),
            (
                &[0x3e, 0x00],
                &[0x3e, 0x00, 0x00, 0x3f, 0x00, 0xaa, 0x34, 0x12, 0x00],
            ),
            (
                &[0x3e, 0x00],
                &[0x3e, 0x00, 0x00, 0x3f, 0x00, 0x62, 0x40, 0x12, 0x00],
            ),
            (
                &[0x3e, 0x00],
                &[0x3e, 0x00, 0x00, 0x3f, 0x00, 0x1a, 0x4c, 0x12, 0x00],
            ),
        ]);
        let script = Arc::new(Mutex::new(script));
        let usb_box = start(
            Recorded(script.clone()),
            WiringConfig::new(vec![]),
            timing(),
        )
        .unwrap();
        let identity = usb_box.controller.identity();
        assert_eq!(identity.kind, Kind::Inputs8Outputs8);
        assert_eq!(identity.version.to_string(), "3.10");
        assert_eq!(identity.box_number, Some(2));

        // The event from before the connection is dropped, and nothing
        // else happens until the recording ends.
        assert_eq!(
            usb_box.connection.events.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert!(script.lock().unwrap().is_empty());
        assert_eq!(usb_box.controller.inputs(), 0x3f);
        // 3000 ticks between polls: 64 ms on the box clock.
        assert_eq!(usb_box.connection.controller.now(), at(0x0012_4c1a));
        assert_eq!(
            at(0x0012_4c1a).since(at(0x0012_4062)),
            Some(Duration::from_millis(64))
        );
    }

    #[test]
    fn ends_the_connection_when_the_box_stops_answering() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        lock(&state).unplugged = true;
        assert_eq!(
            usb_box.connection.events.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert_eq!(
            usb_box.controller.ended(),
            Some(Ended::NoAnswer { missed: 3 })
        );
    }

    #[test]
    fn says_why_the_connection_ended_when_an_answer_is_unreadable() {
        // The recording ends with a poll answered with the wrong echo.
        let script: Script = VecDeque::from([
            (&[0x00][..], &[0x00, 0x00, 0x0a, 0x03][..]),
            (&[0x42], &[0x42, 0x01]),
            (&[0x45], &[0x45, 0x02]),
            (&[0x3f, 0x00], &[0x3f]),
            (&[0x43, 0x00], &[0x43]),
            (
                &[0x3e, 0x00],
                &[0x3e, 0x00, 0x00, 0x3f, 0x00, 0xaa, 0x34, 0x12, 0x00],
            ),
            (&[0x3e, 0x00], &[0x40]),
        ]);
        let usb_box = start(
            Recorded(Arc::new(Mutex::new(script))),
            WiringConfig::new(vec![]),
            timing(),
        )
        .unwrap();
        assert_eq!(
            usb_box.connection.events.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert!(matches!(
            usb_box.controller.ended(),
            Some(Ended::Failed(message)) if !message.is_empty()
        ));
    }

    #[test]
    fn stops_polling_when_the_connection_is_dropped() {
        let (fake, state) = FakeBox::new();
        let usb_box = start(fake, config(), timing()).unwrap();
        drop(usb_box);
        let deadline = Instant::now() + WAIT;
        // The reader thread owns the fake; it is dropped when it ends.
        while Arc::strong_count(&state) > 1 {
            assert!(Instant::now() < deadline, "reader thread still running");
            thread::sleep(Duration::from_millis(1));
        }
    }
}
