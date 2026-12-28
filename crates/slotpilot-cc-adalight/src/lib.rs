//! Circuit Connector for a start light of addressable LEDs (a strip or a
//! matrix) behind a controller that speaks the open Adalight protocol on a
//! serial port: WLED on its USB port, or a box with an Adalight sketch, as
//! sold with light strips for screens.
//!
//! The device only shows the start lights: it has no inputs, no track
//! power and no clock, so it can never be the main device and its
//! [`Controller`] implements no more than
//! [`set_lights`](Controller::set_lights). Nothing but WLED's version is
//! ever read from it.
//!
//! A thread of its own sends the pictures, each as a whole frame: at once
//! when the lights change, and again about every second though nothing
//! changed, since WLED goes back to its own effects 2.5 s after the last
//! frame and a board that has just restarted knows nothing.
//! [`set_lights`](Controller::set_lights) only says what to show next, so
//! it never waits, and lights that change faster than frames go out are
//! left out rather than queued. The port stays open and its DTR and RTS
//! lines low, since many boards restart when they change. Closed on
//! purpose, the LEDs go dark first; a frame that cannot be written (the
//! device unplugged) ends the connection.

#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod picture;
pub mod wled;

use std::io::{self, ErrorKind, Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serialport::SerialPort;
use slotpilot_cc::{
    Connection, Controller, ControllerInfo, Describe, Features, Lights, TrackEvent,
};
use slotpilot_cc_wiring::{Ended, InputEvent, LedLight, Tap};
use slotpilot_core::{CondvarExt, LockExt, Timestamp};

use picture::Picture;
pub use picture::{HEADER_LEN, Lamp, MAX_FRAME_LEDS};

/// The controller's name in the log.
const NAME: &str = "LED start light";

/// How long [`AdalightController::close`] waits for the LEDs to go dark.
const CLOSE_WAIT: Duration = Duration::from_secs(2);

/// A light while nothing is connected to it. It has no pins, and it says
/// nothing about itself, so it cannot be described.
pub struct Unconnected;

impl Describe for Unconnected {}

/// A serial port whose speed can be changed while it is open.
pub trait Port: Read + Write + Send {
    fn set_baud(&mut self, baud: u32) -> io::Result<()>;
}

impl Port for Box<dyn SerialPort> {
    fn set_baud(&mut self, baud: u32) -> io::Result<()> {
        self.set_baud_rate(baud).map_err(io::Error::from)
    }
}

impl<P: Port> Port for Tap<P> {
    fn set_baud(&mut self, baud: u32) -> io::Result<()> {
        self.get_mut().set_baud(baud)
    }
}

/// Intervals of the connection, on the host's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// How often the picture is sent though it did not change.
    pub refresh: Duration,
    /// A device that takes no byte for this long counts as gone.
    pub stalled: Duration,
    /// How long to keep telling a WLED that does not answer its speed.
    pub wled_answer: Duration,
    /// How long WLED gets to take a command.
    pub wled_settle: Duration,
    /// How long WLED gets to answer with its version.
    pub wled_version: Duration,
    /// The pause between looks at a port that has nothing to read.
    pub poll: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            refresh: Duration::from_secs(1),
            stalled: Duration::from_secs(2),
            wled_answer: Duration::from_secs(4),
            wled_settle: Duration::from_millis(50),
            wled_version: Duration::from_millis(300),
            poll: Duration::from_millis(5),
        }
    }
}

impl Timing {
    /// Short intervals, for tests.
    #[cfg(any(test, feature = "fake"))]
    pub fn quick() -> Timing {
        Timing {
            refresh: Duration::from_millis(50),
            stalled: Duration::from_millis(100),
            wled_answer: Duration::from_millis(100),
            wled_settle: Duration::from_millis(1),
            wled_version: Duration::from_millis(5),
            poll: Duration::from_millis(1),
        }
    }
}

/// Why the device could not be opened.
#[derive(Debug)]
pub enum OpenError {
    /// The serial port could not be opened.
    Port(serialport::Error),
    /// Reading or writing failed.
    Io(io::Error),
    /// The wiring has no LED light, or one with no LEDs or more than a
    /// frame can carry.
    NoLeds,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Port(e) => write!(f, "cannot open the serial port: {e}"),
            OpenError::Io(e) => write!(f, "serial I/O failed: {e}"),
            OpenError::NoLeds => write!(f, "the LED light has no LEDs, or too many"),
        }
    }
}

impl std::error::Error for OpenError {}

impl From<io::Error> for OpenError {
    fn from(e: io::Error) -> OpenError {
        OpenError::Io(e)
    }
}

/// An open connection to an LED start light.
pub struct Adalight {
    /// As every connector gives it; its events are none, they only end
    /// with the connection.
    pub connection: Connection,
    /// The same controller as in `connection`, with its extra controls.
    pub controller: Arc<AdalightController>,
    /// None come; it ends with the connection, as every connector's does.
    pub inputs: Receiver<InputEvent>,
}

/// Opens the LED start light `light` on the serial port `path` (e.g.
/// `/dev/ttyUSB0` or `COM3`).
pub fn open(path: &str, light: Option<LedLight>) -> Result<Adalight, OpenError> {
    let light = light.ok_or(OpenError::NoLeds)?;
    start(open_port(path, &light)?, light, Timing::default())
}

/// Opens the serial port `path` for `light`, e.g. to wrap it in a [`Tap`]
/// before handing it to [`start`]: at WLED's own speed if WLED is to be
/// switched, else at the light's.
pub fn open_port(path: &str, light: &LedLight) -> Result<Box<dyn SerialPort>, OpenError> {
    let baud = if light.switch_wled {
        wled::START_SPEED
    } else {
        light.baud
    };
    let mut port = serialport::new(path, baud)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(serialport::StopBits::One)
        .flow_control(serialport::FlowControl::None)
        .timeout(Duration::from_millis(50))
        .open()
        .map_err(OpenError::Port)?;
    // Linux raises both lines on opening. RTS goes first: RTS up with DTR
    // down holds the usual ESP32 boards in reset. Not every port has the
    // lines; a board without them does not care.
    let _ = port.write_request_to_send(false);
    let _ = port.write_data_terminal_ready(false);
    Ok(port)
}

/// Starts showing the start lights on `light` behind an already open port,
/// which WLED is moved to the light's speed on if the light says so. The
/// LEDs are dark until the first [`Controller::set_lights`].
pub fn start<P: Port + 'static>(
    mut port: P,
    light: LedLight,
    timing: Timing,
) -> Result<Adalight, OpenError> {
    if light.leds.is_empty() || light.leds.len() > MAX_FRAME_LEDS {
        return Err(OpenError::NoLeds);
    }
    let mut firmware = None;
    if light.switch_wled {
        firmware = wled::switch(&mut port, light.baud, light.leds.len(), &timing)?;
        match &firmware {
            Some(version) => tracing::info!("{NAME}: WLED {version} at {} baud", light.baud),
            None => tracing::warn!(
                "{NAME}: WLED did not answer at {} baud; it may have no pin to answer with, \
                 or not take this speed",
                light.baud
            ),
        }
    }
    let shared = Arc::new(Shared {
        state: Mutex::new(State::default()),
        changed: Condvar::new(),
        opened: Instant::now(),
        firmware: firmware.map(|version| format!("WLED {version}")),
    });
    let (sender, events) = mpsc::channel();
    let (inputs_sender, inputs) = mpsc::channel();
    let thread_shared = shared.clone();
    thread::Builder::new()
        .name("adalight".into())
        .spawn(move || {
            run(
                port,
                &light,
                &thread_shared,
                &timing,
                (sender, inputs_sender),
            )
        })?;
    let controller = Arc::new(AdalightController { shared });
    Ok(Adalight {
        connection: Connection {
            controller: controller.clone(),
            events,
        },
        controller,
        inputs,
    })
}

#[derive(Default)]
struct State {
    picture: Picture,
    /// Nobody needs the connection any more.
    closing: bool,
    ended: Option<Ended>,
}

struct Shared {
    state: Mutex<State>,
    /// Told when anything in `state` changes.
    changed: Condvar,
    opened: Instant,
    firmware: Option<String>,
}

impl Shared {
    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state.lock_or_recover());
        self.changed.notify_all();
    }
}

/// An LED start light while its connection is open. Dropping it ends the
/// connection, as [`close`](Self::close) does.
pub struct AdalightController {
    shared: Arc<Shared>,
}

impl AdalightController {
    /// Lights `lamp` alone instead of the lights of the race, to see which
    /// LEDs it has; `None` goes back to them. Lights that come on in the
    /// race end it by themselves.
    pub fn show_lamp(&self, lamp: Option<Lamp>) {
        self.shared.change(|state| state.picture.lamp = lamp);
    }

    /// The lamp lit alone by [`show_lamp`](Self::show_lamp).
    pub fn shown_lamp(&self) -> Option<Lamp> {
        self.shared.state.lock_or_recover().picture.lamp
    }

    /// Turns the LEDs dark and ends the connection. Waits a moment until
    /// the port is closed, so that it can be opened again.
    pub fn close(&self) {
        self.shared.change(|state| state.closing = true);
        let until = Instant::now() + CLOSE_WAIT;
        let mut state = self.shared.state.lock_or_recover();
        while state.ended.is_none() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = self.shared.changed.wait_timeout_or_recover(state, left).0;
        }
    }

    /// Why the connection ended, once it has.
    pub fn ended(&self) -> Option<Ended> {
        self.shared.state.lock_or_recover().ended.clone()
    }
}

impl Drop for AdalightController {
    fn drop(&mut self) {
        self.shared.change(|state| state.closing = true);
    }
}

impl Controller for AdalightController {
    /// The time since the connection was opened: the device has no clock,
    /// and nothing it does is timed.
    fn now(&self) -> Timestamp {
        Timestamp::from_duration(self.shared.opened.elapsed())
    }

    fn set_lights(&self, lights: Lights) {
        self.shared.change(|state| {
            state.picture.lights = lights;
            if lights != Lights::default() {
                state.picture.lamp = None;
            }
        });
    }

    fn info(&self) -> ControllerInfo {
        ControllerInfo {
            firmware: self.shared.firmware.clone(),
            features: Features {
                start_lights: true,
                ..Features::default()
            },
            ..ControllerInfo::default()
        }
    }
}

/// Shows what is wanted until the connection ends. `events` are only held,
/// so that they end with the connection.
fn run(
    mut port: impl Port,
    light: &LedLight,
    shared: &Shared,
    timing: &Timing,
    events: (Sender<TrackEvent>, Sender<InputEvent>),
) {
    let ended = match show(&mut port, light, shared, timing) {
        Ok(()) => Ended::Closed,
        Err(e) => Ended::from(e),
    };
    ended.log(NAME);
    // Closed before anyone hears of the end, who may open it again.
    drop(port);
    shared.change(|state| state.ended = Some(ended));
    drop(events);
}

/// Sends the newest picture whenever it changes, and again every
/// [`Timing::refresh`]; a dark one at last once the connection closes.
fn show(
    port: &mut impl Port,
    light: &LedLight,
    shared: &Shared,
    timing: &Timing,
) -> io::Result<()> {
    let mut shown: Option<(Picture, Instant)> = None;
    loop {
        let (picture, closing) = {
            let mut state = shared.state.lock_or_recover();
            loop {
                let left = match shown {
                    Some((picture, at)) if picture == state.picture && !state.closing => {
                        timing.refresh.saturating_sub(at.elapsed())
                    }
                    _ => Duration::ZERO,
                };
                if left.is_zero() {
                    break (state.picture, state.closing);
                }
                state = shared.changed.wait_timeout_or_recover(state, left).0;
            }
        };
        let sent_at = Instant::now();
        let picture = if closing { Picture::default() } else { picture };
        send_all(port, &picture.frame(light), timing)?;
        if closing {
            return Ok(());
        }
        shown = Some((picture, sent_at));
    }
}

/// Whether an error on the port may pass by itself.
fn passes(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
    )
}

/// Writes `bytes` and waits until they are out, so that no picture waits
/// behind older ones in the system's buffer.
fn send_all(port: &mut impl Port, mut bytes: &[u8], timing: &Timing) -> io::Result<()> {
    let mut taken_at = Instant::now();
    while !bytes.is_empty() {
        match port.write(bytes) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => {
                bytes = &bytes[n..];
                taken_at = Instant::now();
            }
            Err(e) if passes(&e) => {
                if taken_at.elapsed() >= timing.stalled {
                    return Err(io::Error::new(
                        ErrorKind::TimedOut,
                        "the device takes no more data",
                    ));
                }
                thread::sleep(timing.poll);
            }
            Err(e) => return Err(e),
        }
    }
    port.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Board, FakePort, FakeState};
    use slotpilot_cc_wiring::LedLamps;

    const WAIT: Duration = Duration::from_secs(3);
    const DARK: [u8; 3] = [0, 0, 0];
    const RED: [u8; 3] = [255, 0, 0];
    const GREEN: [u8; 3] = [0, 255, 0];

    /// Two LEDs, the first red 1 and green, the second red 2.
    fn light() -> LedLight {
        let mut leds = vec![LedLamps::default(); 2];
        leds[0].red[0] = true;
        leds[0].green = true;
        leds[1].red[1] = true;
        LedLight {
            light_type: slotpilot_cc::LightType::F1,
            leds,
            brightness: 100,
            baud: 115_200,
            switch_wled: false,
        }
    }

    fn lights(red: u8, green: bool) -> Lights {
        Lights::f1(red, green, false)
    }

    fn started() -> (Adalight, Arc<Mutex<FakeState>>) {
        let (port, state) = FakePort::new(Board::plain(115_200));
        (start(port, light(), Timing::quick()).unwrap(), state)
    }

    fn wait_for(state: &Arc<Mutex<FakeState>>, what: impl Fn(&FakeState) -> bool) {
        let until = Instant::now() + WAIT;
        while !what(&state.lock().unwrap()) {
            assert!(Instant::now() < until, "{:?}", state.lock().unwrap());
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn shows(state: &Arc<Mutex<FakeState>>, frame: [[u8; 3]; 2]) {
        wait_for(state, |state| state.frames.last() == Some(&frame.to_vec()));
    }

    #[test]
    fn shows_the_start_lights_as_they_change() {
        let (device, state) = started();
        shows(&state, [DARK, DARK]);
        device.connection.controller.set_lights(lights(1, false));
        shows(&state, [RED, DARK]);
        device.connection.controller.set_lights(lights(2, false));
        shows(&state, [RED, RED]);
        device.connection.controller.set_lights(lights(0, true));
        shows(&state, [GREEN, DARK]);
    }

    #[test]
    fn sends_the_picture_again_though_nothing_changed() {
        let (device, state) = started();
        device.connection.controller.set_lights(lights(1, false));
        wait_for(&state, |state| {
            let red = state.frames.iter().filter(|frame| frame[0] == RED);
            red.count() >= 4
        });
        assert!(device.controller.ended().is_none());
    }

    /// A port that takes 30 ms for a frame, as a slow one does.
    struct SlowPort(FakePort);

    impl Read for SlowPort {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0.read(buffer)
        }
    }
    impl Write for SlowPort {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> {
            thread::sleep(Duration::from_millis(30));
            Ok(())
        }
    }
    impl Port for SlowPort {
        fn set_baud(&mut self, baud: u32) -> io::Result<()> {
            self.0.set_baud(baud)
        }
    }

    #[test]
    fn setting_the_lights_never_waits_and_only_the_newest_are_sent() {
        let (port, state) = FakePort::new(Board::plain(115_200));
        let device = start(SlowPort(port), light(), Timing::quick()).unwrap();
        wait_for(&state, |state| !state.frames.is_empty());
        let begun = Instant::now();
        for round in 0..1000 {
            let red = u8::from(round % 2 == 0);
            device.connection.controller.set_lights(lights(red, false));
        }
        device.connection.controller.set_lights(lights(0, true));
        assert!(begun.elapsed() < Duration::from_millis(500));
        shows(&state, [GREEN, DARK]);
        assert!(state.lock().unwrap().frames.len() < 30);
    }

    #[test]
    fn closing_turns_the_leds_dark_and_frees_the_port() {
        let (device, state) = started();
        device.connection.controller.set_lights(lights(2, false));
        shows(&state, [RED, RED]);
        device.controller.close();
        let state = state.lock().unwrap();
        assert!(state.closed);
        assert_eq!(state.frames.last(), Some(&vec![DARK, DARK]));
        assert_eq!(device.controller.ended(), Some(Ended::Closed));
        assert!(device.connection.events.recv().is_err());
        assert!(device.inputs.recv().is_err());
    }

    #[test]
    fn dropping_the_controller_closes_the_port() {
        let (device, state) = started();
        device.connection.controller.set_lights(lights(2, false));
        shows(&state, [RED, RED]);
        drop(device);
        wait_for(&state, |state| state.closed);
        assert_eq!(state.lock().unwrap().frames.last(), Some(&vec![DARK, DARK]));
    }

    #[test]
    fn unplugging_ends_the_connection_though_the_lights_stay() {
        let (device, state) = started();
        shows(&state, [DARK, DARK]);
        state.lock().unwrap().unplugged = true;
        // Found out with the next frame sent again.
        let end = device.connection.events.recv_timeout(WAIT);
        assert_eq!(end, Err(mpsc::RecvTimeoutError::Disconnected));
        assert_eq!(
            device.controller.ended(),
            Some(Ended::Failed("unplugged".into()))
        );
        assert!(state.lock().unwrap().closed);
        // Nobody minds lights for a device that is gone, nor closing it.
        device.connection.controller.set_lights(lights(1, false));
        device.controller.close();
    }

    #[test]
    fn a_device_that_takes_no_data_counts_as_gone() {
        let (device, state) = started();
        shows(&state, [DARK, DARK]);
        state.lock().unwrap().stuck = true;
        let end = device.connection.events.recv_timeout(WAIT);
        assert_eq!(end, Err(mpsc::RecvTimeoutError::Disconnected));
        assert!(matches!(device.controller.ended(), Some(Ended::Failed(_))));
    }

    #[test]
    fn a_lamp_lit_alone_gives_way_to_the_lights_of_the_race() {
        let (device, state) = started();
        device.controller.show_lamp(Some(Lamp::Red(2)));
        shows(&state, [DARK, RED]);
        // Dark lights, as in setup, leave it lit.
        device.connection.controller.set_lights(Lights::default());
        assert_eq!(device.controller.shown_lamp(), Some(Lamp::Red(2)));
        device.controller.show_lamp(None);
        shows(&state, [DARK, DARK]);
        device.controller.show_lamp(Some(Lamp::Red(2)));
        shows(&state, [DARK, RED]);
        device.connection.controller.set_lights(lights(1, false));
        shows(&state, [RED, DARK]);
        assert_eq!(device.controller.shown_lamp(), None);
    }

    #[test]
    fn it_has_start_lights_and_nothing_else() {
        let (device, _state) = started();
        let controller = device.connection.controller;
        let info = controller.info();
        assert_eq!(
            info.features,
            Features {
                start_lights: true,
                ..Features::default()
            }
        );
        assert_eq!((info.firmware, info.pins), (None, vec![]));
        assert_eq!(controller.clock_sample(), None);
        assert_eq!(controller.io(), None);
        let before = controller.now();
        assert!(controller.now() >= before);
    }

    #[test]
    fn wled_is_switched_on_connecting_and_again_on_reconnecting() {
        let fast = LedLight {
            baud: 921_600,
            switch_wled: true,
            ..light()
        };
        let (port, state) = FakePort::new(Board::wled(115_200));
        let device = start(port, fast.clone(), Timing::quick()).unwrap();
        device.connection.controller.set_lights(lights(1, false));
        shows(&state, [RED, DARK]);
        assert_eq!(
            device.controller.info().firmware.as_deref(),
            Some("WLED 0.15.0")
        );
        state.lock().unwrap().unplugged = true;
        assert!(device.connection.events.recv_timeout(WAIT).is_err());
        // The cable is back; WLED kept running at the higher speed.
        let port = FakePort::reopened(&state, wled::START_SPEED);
        assert_eq!(state.lock().unwrap().board.baud, 921_600);
        let device = start(port, fast, Timing::quick()).unwrap();
        device.connection.controller.set_lights(lights(2, false));
        shows(&state, [RED, RED]);
    }

    #[test]
    fn opening_fails_cleanly() {
        let missing = open("/dev/no-such-port", Some(light()));
        assert!(matches!(missing, Err(OpenError::Port(_))));
        assert!(matches!(
            open("/dev/no-such-port", None),
            Err(OpenError::NoLeds)
        ));
        let (port, _) = FakePort::new(Board::plain(115_200));
        let empty = LedLight {
            leds: Vec::new(),
            ..light()
        };
        assert!(matches!(
            start(port, empty, Timing::quick()),
            Err(OpenError::NoLeds)
        ));
        let (port, state) = FakePort::new(Board::wled(115_200));
        state.lock().unwrap().unplugged = true;
        let fast = LedLight {
            switch_wled: true,
            ..light()
        };
        assert!(matches!(
            start(port, fast, Timing::quick()),
            Err(OpenError::Io(_))
        ));
    }
}
