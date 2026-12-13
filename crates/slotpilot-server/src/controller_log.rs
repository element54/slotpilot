//! The controller log (`--controller-log <folder>`): everything said with
//! the track controller, the bytes both ways and what the connector made
//! of them, in a new text file per start of the service.
//!
//! One line per entry, separated by tabs: the host time in UTC with
//! milliseconds, the controller clock in milliseconds (empty for bytes and
//! notes, which have none), and the text. Bytes are `→` sent and `←`
//! received, in hex. Every clock sample the service takes from a
//! controller is a line with its device time and round trip. Every line is
//! written at once, so a crash loses nothing.

use std::fs::{self, File};
use std::io::{self, LineWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::SystemTime;

use slotpilot_cc::{ClockSample, Controller, ControllerInfo, Drive, Io, Lights, TrackEvent};
use slotpilot_cc_wiring::{InputEvent, Traffic};
use slotpilot_core::{LockExt, Timestamp};
use slotpilot_store::utc_timestamp;

use crate::bytes::spaced_hex;
use crate::devices::DeviceId;

/// The log file, shared by the threads that write to it.
#[derive(Clone)]
pub struct ControllerLog {
    inner: Arc<Inner>,
    /// The device every entry is about and starts with, as the chosen
    /// track profile names it at the time.
    device: Option<Arc<Mutex<DeviceId>>>,
}

struct Inner {
    path: PathBuf,
    file: Mutex<LineWriter<File>>,
    /// Whether a failed write was reported; it is reported once.
    failed: AtomicBool,
}

impl ControllerLog {
    /// Starts a new file in `folder`, creating the folder if needed,
    /// named after `now`.
    pub fn create(folder: &Path, now: SystemTime) -> io::Result<ControllerLog> {
        fs::create_dir_all(folder)?;
        // Two starts within a second get a number after the time.
        let name = file_name(now);
        let mut path = folder.join(&name);
        let mut number = 1;
        let file = loop {
            match File::options().create_new(true).write(true).open(&path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists && number < 100 => {
                    number += 1;
                    let stem = name.trim_end_matches(".log");
                    path = folder.join(format!("{stem}-{number}.log"));
                }
                opened => break opened?,
            }
        };
        let log = ControllerLog {
            inner: Arc::new(Inner {
                path,
                file: Mutex::new(LineWriter::new(file)),
                failed: AtomicBool::new(false),
            }),
            device: None,
        };
        log.write(&format!(
            "# SlotPilot {}, controller log; host time (UTC)\tcontroller clock (ms)\ttext",
            env!("CARGO_PKG_VERSION")
        ));
        Ok(log)
    }

    /// The same log, each entry of it marked with the device `device` of
    /// the track profile, as several devices write to it. Another track
    /// profile may give the device another id while it stays connected.
    pub fn for_device(&self, device: Arc<Mutex<DeviceId>>) -> ControllerLog {
        ControllerLog {
            inner: self.inner.clone(),
            device: Some(device),
        }
    }

    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    /// Writes a line of the service's own, e.g. which controller it opens.
    pub fn note(&self, text: &str) {
        self.entry(None, text);
    }

    /// A sink for a [`Tap`](slotpilot_cc_wiring::Tap) that writes every
    /// byte.
    pub fn sink(&self) -> impl FnMut(Traffic) + Send + 'static {
        let log = self.clone();
        move |traffic| log.entry(None, &traffic_text(&traffic))
    }

    /// Writes what the connector reports on `events` on a thread of its
    /// own, and once they end, why the connection ended as `ended` says.
    pub fn watch(
        &self,
        events: Receiver<InputEvent>,
        ended: impl Fn() -> Option<String> + Send + 'static,
    ) {
        let log = self.clone();
        let spawned = thread::Builder::new()
            .name("controller-log".into())
            .spawn(move || {
                for event in events {
                    let (clock, text) = event_text(&event);
                    log.entry(clock, &text);
                }
                let reason = ended().unwrap_or_else(|| "no reason given".to_owned());
                log.note(&format!("connection ended: {reason}"));
            });
        if let Err(error) = spawned {
            tracing::error!("cannot start writing the controller log: {error}");
        }
    }

    /// Hands on the track events of a connection and writes its passes,
    /// which only come this way; the rest is also among the events
    /// [`watch`](Self::watch) writes.
    pub fn relay(&self, events: Receiver<TrackEvent>) -> Receiver<TrackEvent> {
        let (sender, relayed) = mpsc::channel();
        let log = self.clone();
        let spawned = thread::Builder::new()
            .name("controller-log-passes".into())
            .spawn(move || {
                for event in events {
                    if let TrackEvent::Pass { lane, at } = event {
                        let (clock, text) = event_text(&InputEvent::Pass { lane, at });
                        log.entry(clock, &text);
                    }
                    if sender.send(event).is_err() {
                        break;
                    }
                }
            });
        match spawned {
            Ok(_) => relayed,
            Err(error) => {
                tracing::error!("cannot start writing the controller log: {error}");
                // Without the thread nothing is handed on: the connection
                // counts as lost and is opened again.
                relayed
            }
        }
    }

    /// `controller`, writing every clock sample the service takes from
    /// it.
    pub fn controller(&self, controller: Arc<dyn Controller>) -> Arc<dyn Controller> {
        Arc::new(LoggedController {
            inner: controller,
            log: self.clone(),
        })
    }

    fn entry(&self, clock_ms: Option<u64>, text: &str) {
        let clock = clock_ms.map(|ms| ms.to_string()).unwrap_or_default();
        let prefix = self
            .device
            .as_ref()
            .map(|device| format!("[{}] ", *device.lock_or_recover()))
            .unwrap_or_default();
        self.write(&format!(
            "{}\t{clock}\t{prefix}{text}",
            host_time(SystemTime::now())
        ));
    }

    fn write(&self, line: &str) {
        let written = {
            let mut file = self.inner.file.lock_or_recover();
            writeln!(file, "{line}")
        };
        if let Err(error) = written
            && !self.inner.failed.swap(true, Ordering::Relaxed)
        {
            tracing::error!(
                "cannot write the controller log {}: {error}",
                self.inner.path.display()
            );
        }
    }
}

/// A controller whose clock samples go to the log as they are taken.
struct LoggedController {
    inner: Arc<dyn Controller>,
    log: ControllerLog,
}

impl Controller for LoggedController {
    fn now(&self) -> Timestamp {
        self.inner.now()
    }

    fn set_power(&self, power: &[bool]) {
        self.inner.set_power(power);
    }

    fn set_drive(&self, drive: Drive) {
        self.inner.set_drive(drive);
    }

    fn set_lights(&self, lights: Lights) {
        self.inner.set_lights(lights);
    }

    fn io(&self) -> Option<Io> {
        self.inner.io()
    }

    fn info(&self) -> ControllerInfo {
        self.inner.info()
    }

    fn clock_sample(&self) -> Option<ClockSample> {
        let sample = self.inner.clock_sample()?;
        let (clock, text) = sample_text(&sample);
        self.log.entry(clock, &text);
        Some(sample)
    }
}

/// The controller clock in milliseconds of a clock sample, and its round
/// trip.
fn sample_text(sample: &ClockSample) -> (Option<u64>, String) {
    (
        Some(sample.device.as_millis()),
        format!(
            "clock sample, round trip {} µs",
            sample.round_trip().as_micros()
        ),
    )
}

/// `controller-<UTC start time>.log`, without colons, which Windows does
/// not allow in file names.
pub fn file_name(now: SystemTime) -> String {
    format!("controller-{}.log", utc_timestamp(now).replace(':', "-"))
}

/// `time` in UTC with milliseconds, e.g. `2026-12-08T19:39:54.884Z`.
pub fn host_time(time: SystemTime) -> String {
    let millis = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_millis());
    let seconds = utc_timestamp(time);
    let seconds = seconds.trim_end_matches('Z');
    format!("{seconds}.{millis:03}Z")
}

/// `sink` for the bytes of an OSRP device, with the value of every `SET`
/// the host sends left out, so that no secret (a Wi-Fi password) ends up
/// in a log. What the host sends is handed on line by line.
pub fn redact_osrp_sets(
    mut sink: impl FnMut(Traffic) + Send + 'static,
) -> impl FnMut(Traffic) + Send + 'static {
    let mut pending: Vec<u8> = Vec::new();
    move |traffic| match traffic {
        Traffic::Sent(bytes) => {
            pending.extend_from_slice(&bytes);
            while let Some(end) = pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                sink(Traffic::Sent(redact_set(&line)));
            }
        }
        received => sink(received),
    }
}

/// `line` (a host's line with its line end) with the value of a `SET
/// <key>=<value>` or the key of `KEY set` replaced, and its checksum, which
/// no longer fits, left out.
fn redact_set(line: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(line);
    // A key set is a secret too.
    if let [number, "KEY", "set", ..] = text.trim_end().split(' ').collect::<Vec<_>>()[..] {
        return format!("{number} KEY set <redacted>\n").into_bytes();
    }
    let mut words = text.trim_end().splitn(3, ' ');
    let (Some(number), Some("SET"), Some(rest)) = (words.next(), words.next(), words.next()) else {
        return line.to_vec();
    };
    let Some((key, _)) = rest.split_once('=') else {
        return line.to_vec();
    };
    format!("{number} SET {key}=<redacted>\n").into_bytes()
}

/// `sink` without bytes sent again just as they were the last time, as an
/// LED light's picture is every second.
pub fn without_repeats(
    mut sink: impl FnMut(Traffic) + Send + 'static,
) -> impl FnMut(Traffic) + Send + 'static {
    let mut last: Vec<u8> = Vec::new();
    move |traffic| match traffic {
        Traffic::Sent(bytes) if bytes == last => {}
        Traffic::Sent(bytes) => {
            last.clone_from(&bytes);
            sink(Traffic::Sent(bytes));
        }
        received => sink(received),
    }
}

/// `→` or `←` and the bytes in hex.
pub fn traffic_text(traffic: &Traffic) -> String {
    let (arrow, bytes) = match traffic {
        Traffic::Sent(bytes) => ('→', bytes),
        Traffic::Received(bytes) => ('←', bytes),
    };
    if bytes.is_empty() {
        return arrow.to_string();
    }
    format!("{arrow} {}", spaced_hex(bytes))
}

/// The controller clock in milliseconds, if the event has one, and what
/// happened; lanes and buttons count from 1.
pub fn event_text(event: &InputEvent) -> (Option<u64>, String) {
    let ms = |at: &Timestamp| Some(at.as_millis());
    match event {
        InputEvent::Pass { lane, at } => (ms(at), format!("pass, lane {}", lane + 1)),
        InputEvent::SensorFree { lane, at } => (ms(at), format!("sensor free, lane {}", lane + 1)),
        InputEvent::TimingPoint { lane, point, at } => {
            (ms(at), format!("timing point {point}, lane {}", lane + 1))
        }
        InputEvent::SpeedTrap { lane, entered, at } => {
            let took = at.since(*entered).unwrap_or_default().as_millis();
            (ms(at), format!("speed trap, lane {}, {took} ms", lane + 1))
        }
        InputEvent::RefuelEnter { lane, at } => {
            (ms(at), format!("refuel point reached, lane {}", lane + 1))
        }
        InputEvent::RefuelExit { lane, at } => {
            (ms(at), format!("refuel point left, lane {}", lane + 1))
        }
        InputEvent::ChaosPressed { button, at } => {
            (ms(at), format!("chaos button {} pressed", button + 1))
        }
        InputEvent::ChaosReleased { button, at } => {
            (ms(at), format!("chaos button {} released", button + 1))
        }
        InputEvent::InputsChanged { inputs, at } => (ms(at), format!("inputs {inputs:#x}")),
        InputEvent::EventsLost { count } => (None, format!("the controller lost {count} events")),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, UNIX_EPOCH};

    use slotpilot_cc_legacy::due::fake::{FakeBoard, IDLE};
    use slotpilot_cc_legacy::due::{Timing, start};
    use slotpilot_cc_wiring::{Input, LaneConfig, Level, Tap, WiringConfig};

    use super::*;

    const WAIT: Duration = Duration::from_secs(3);

    fn at(ms: u64) -> Timestamp {
        Timestamp::from_millis(ms)
    }

    #[test]
    fn file_names_carry_the_start_time_and_fit_every_system() {
        let time = UNIX_EPOCH + Duration::from_millis(1_796_758_794_884);
        assert_eq!(file_name(time), "controller-2026-12-08T19-39-54Z.log");
        assert_eq!(host_time(time), "2026-12-08T19:39:54.884Z");
    }

    #[test]
    fn a_second_start_within_the_same_second_gets_a_file_of_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let time = UNIX_EPOCH + Duration::from_secs(1_796_758_794);
        let first = ControllerLog::create(folder.path(), time).unwrap();
        let second = ControllerLog::create(folder.path(), time).unwrap();
        assert_ne!(first.path(), second.path());
        assert!(
            second
                .path()
                .ends_with("controller-2026-12-08T19-39-54Z-2.log")
        );
    }

    #[test]
    fn entries_of_a_device_name_it() {
        let folder = tempfile::tempdir().unwrap();
        let log = ControllerLog::create(folder.path(), UNIX_EPOCH).unwrap();
        log.note("opening");
        let device = Arc::new(Mutex::new(DeviceId::new("relays").unwrap()));
        let device_log = log.for_device(device.clone());
        device_log.note("opening");
        *device.lock().unwrap() = DeviceId::new("power").unwrap();
        device_log.note("connected");
        let text = fs::read_to_string(log.path()).unwrap();
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert!(lines[0].ends_with("\t\topening"), "{text}");
        assert!(lines[1].ends_with("\t\t[relays] opening"), "{text}");
        assert!(lines[2].ends_with("\t\t[power] connected"), "{text}");
    }

    #[test]
    fn bytes_are_written_as_hex_with_their_direction() {
        assert_eq!(traffic_text(&Traffic::Sent(vec![0x3e, 0x00])), "→ 3e 00");
        assert_eq!(traffic_text(&Traffic::Received(vec![0x3f])), "← 3f");
    }

    #[test]
    fn events_are_written_with_lanes_from_1_and_the_controller_clock() {
        let line = |event| event_text(&event);
        assert_eq!(
            line(InputEvent::Pass {
                lane: 0,
                at: at(1500)
            }),
            (Some(1500), "pass, lane 1".to_owned())
        );
        assert_eq!(
            line(InputEvent::SensorFree {
                lane: 1,
                at: at(1600)
            })
            .1,
            "sensor free, lane 2"
        );
        assert_eq!(
            line(InputEvent::TimingPoint {
                lane: 0,
                point: 2,
                at: at(1)
            })
            .1,
            "timing point 2, lane 1"
        );
        assert_eq!(
            line(InputEvent::SpeedTrap {
                lane: 1,
                entered: at(100),
                at: at(145)
            })
            .1,
            "speed trap, lane 2, 45 ms"
        );
        assert_eq!(
            line(InputEvent::RefuelEnter { lane: 0, at: at(1) }).1,
            "refuel point reached, lane 1"
        );
        assert_eq!(
            line(InputEvent::RefuelExit { lane: 0, at: at(1) }).1,
            "refuel point left, lane 1"
        );
        assert_eq!(
            line(InputEvent::ChaosPressed {
                button: 0,
                at: at(1)
            })
            .1,
            "chaos button 1 pressed"
        );
        assert_eq!(
            line(InputEvent::ChaosReleased {
                button: 2,
                at: at(1)
            })
            .1,
            "chaos button 3 released"
        );
        assert_eq!(
            line(InputEvent::InputsChanged {
                inputs: 0x3e,
                at: at(7)
            }),
            (Some(7), "inputs 0x3e".to_owned())
        );
        assert_eq!(
            line(InputEvent::EventsLost { count: 3 }),
            (None, "the controller lost 3 events".to_owned())
        );
    }

    #[test]
    fn a_connection_is_logged_from_its_bytes_to_its_end() {
        let folder = tempfile::tempdir().unwrap();
        let log = ControllerLog::create(folder.path(), SystemTime::now()).unwrap();
        assert!(log.path().starts_with(folder.path()));
        log.note("opening the fake");

        let (board, state) = FakeBoard::new();
        let lanes = vec![LaneConfig::new(
            Input {
                number: 1,
                active: Level::Low,
            },
            None,
        )];
        let timing = Timing {
            response_timeout: Duration::from_millis(30),
            startup_timeout: Duration::from_millis(300),
            idle_poll: Duration::from_millis(1),
            output_refresh: Duration::from_millis(20),
            max_missed: 3,
        };
        let legacy = start(
            Tap::new(board, log.sink()),
            WiringConfig::new(lanes),
            timing,
        )
        .unwrap();
        let controller = legacy.controller.clone();
        log.watch(legacy.inputs, move || {
            controller.ended().map(|ended| ended.to_string())
        });
        let events = log.relay(legacy.connection.events);
        state.lock().unwrap().event(IDLE & !0b1);
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
        state.lock().unwrap().unplugged = true;

        let deadline = std::time::Instant::now() + WAIT;
        let text = loop {
            let text = std::fs::read_to_string(log.path()).unwrap();
            if text.contains("connection ended") {
                break text;
            }
            assert!(std::time::Instant::now() < deadline, "{text}");
            std::thread::sleep(Duration::from_millis(5));
        };
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("# SlotPilot "), "{text}");
        assert!(lines[1].ends_with("\t\topening the fake"), "{text}");
        assert!(text.contains("\t\t→ "), "{text}");
        assert!(text.contains("\t\t← "), "{text}");
        assert!(text.contains("\tpass, lane 1\n"), "{text}");
        assert!(
            text.contains("connection ended: no answer to 3 requests in a row"),
            "{text}"
        );
    }

    #[test]
    fn values_set_on_an_osrp_device_are_not_logged() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let into = seen.clone();
        let mut sink = redact_osrp_sets(move |traffic| into.lock().unwrap().push(traffic));
        sink(Traffic::Sent(b"C7 SET wifi_password=\"top ".to_vec()));
        sink(Traffic::Sent(
            b"secret\" *1234\nC8 SET END *ABCD\n".to_vec(),
        ));
        sink(Traffic::Sent(b"C9 KEY set 00FF *1234\n".to_vec()));
        sink(Traffic::Received(b"R7 OK *0000\n".to_vec()));
        let seen = seen.lock().unwrap();
        assert_eq!(
            *seen,
            [
                Traffic::Sent(b"C7 SET wifi_password=<redacted>\n".to_vec()),
                Traffic::Sent(b"C8 SET END *ABCD\n".to_vec()),
                Traffic::Sent(b"C9 KEY set <redacted>\n".to_vec()),
                Traffic::Received(b"R7 OK *0000\n".to_vec()),
            ]
        );
    }

    #[test]
    fn bytes_sent_again_unchanged_are_left_out() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let into = log.clone();
        let mut sink = without_repeats(move |traffic| into.lock().unwrap().push(traffic));
        for bytes in [b"a", b"a", b"b", b"a"] {
            sink(Traffic::Sent(bytes.to_vec()));
        }
        sink(Traffic::Received(b"a".to_vec()));
        sink(Traffic::Received(b"a".to_vec()));
        assert_eq!(
            *log.lock().unwrap(),
            [
                Traffic::Sent(b"a".to_vec()),
                Traffic::Sent(b"b".to_vec()),
                Traffic::Sent(b"a".to_vec()),
                Traffic::Received(b"a".to_vec()),
                Traffic::Received(b"a".to_vec()),
            ]
        );
    }
}
