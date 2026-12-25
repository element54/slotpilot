//! The controller log (`--controller-log <folder>`): everything said with
//! the track controller, the bytes both ways and what the connector made
//! of them, in a new text file per start of the service. A program that
//! starts the service, such as the tray, also switches it on and off while
//! devices are connected (see `control.rs`): the connections always go
//! through here, whether something is written or not.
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
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, SystemTime};

use slotpilot_cc::{
    ClockSample, Controller, ControllerInfo, Drive, Interruption, Io, Lights, TrackEvent,
};
use slotpilot_cc_bepfe::Notice;
use slotpilot_cc_wiring::{InputEvent, Traffic};
use slotpilot_core::{LockExt, Timestamp};
use slotpilot_store::utc_timestamp;

use crate::bytes::spaced_hex;
use crate::devices::DeviceId;

/// The controller log, shared by the threads that write to it. It is
/// switched on and off while they run; off, an entry costs no more than
/// looking whether it is on.
#[derive(Clone, Default)]
pub struct ControllerLog {
    inner: Arc<Inner>,
    /// The device every entry is about and starts with.
    device: Option<Arc<LoggedDevice>>,
}

#[derive(Default)]
struct Inner {
    /// Whether `file` is open, to look at without waiting for a write.
    on: AtomicBool,
    file: Mutex<Option<OpenFile>>,
    /// Why writing to `file` failed, until [`ControllerLog::take_failure`].
    failure: Mutex<Option<String>>,
    /// The devices with a log of their own.
    devices: Mutex<Vec<Weak<LoggedDevice>>>,
}

struct OpenFile {
    path: PathBuf,
    writer: LineWriter<File>,
    /// Whether a failed write was reported; it is reported once.
    failed: bool,
}

struct LoggedDevice {
    /// Its id as the chosen track profile names it at the time.
    name: Arc<Mutex<DeviceId>>,
    /// What was found on connecting, while it is connected, with a number
    /// for the connection.
    connected: Mutex<(u64, Option<String>)>,
}

impl ControllerLog {
    /// Switches the log on: starts a new file in `folder`, named after
    /// `now`, creating the folder if needed. Does nothing if it is on.
    pub fn switch_on(&self, folder: &Path, now: SystemTime) -> io::Result<()> {
        let mut open = self.inner.file.lock_or_recover();
        if open.is_some() {
            return Ok(());
        }
        let (path, file) = new_file(folder, now)?;
        let mut writer = LineWriter::new(file);
        let begun = writeln!(
            writer,
            "# SlotPilot {}, controller log; host time (UTC)\tcontroller clock (ms)\ttext",
            env!("CARGO_PKG_VERSION")
        )
        .and_then(|()| {
            // Devices connected before would else not be in it.
            for device in self.inner.devices.lock_or_recover().iter() {
                let Some(device) = device.upgrade() else {
                    continue;
                };
                if let Some(found) = &device.connected.lock_or_recover().1 {
                    let name = *device.name.lock_or_recover();
                    writeln!(
                        writer,
                        "{}\t\t[{name}] connected already: {found}",
                        host_time(now)
                    )?;
                }
            }
            Ok(())
        });
        if let Err(error) = begun {
            // No more than a beginning, e.g. as the disk is full.
            drop(writer);
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        *self.inner.failure.lock_or_recover() = None;
        *open = Some(OpenFile {
            path,
            writer,
            failed: false,
        });
        self.inner.on.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Switches the log off and closes its file.
    pub fn switch_off(&self) {
        let mut open = self.inner.file.lock_or_recover();
        self.inner.on.store(false, Ordering::Relaxed);
        *open = None;
        *self.inner.failure.lock_or_recover() = None;
    }

    pub fn is_on(&self) -> bool {
        self.inner.on.load(Ordering::Relaxed)
    }

    /// Why the log cannot be written any more, once after it failed.
    pub fn take_failure(&self) -> Option<String> {
        self.inner.failure.lock_or_recover().take()
    }

    /// The same log, each entry of it marked with the device `name` of
    /// the track profile, as several devices write to it. Another track
    /// profile may give the device another id while it stays connected.
    pub fn for_device(&self, name: Arc<Mutex<DeviceId>>) -> ControllerLog {
        let device = Arc::new(LoggedDevice {
            name,
            connected: Mutex::default(),
        });
        let mut devices = self.inner.devices.lock_or_recover();
        devices.retain(|device| device.strong_count() > 0);
        devices.push(Arc::downgrade(&device));
        drop(devices);
        ControllerLog {
            inner: self.inner.clone(),
            device: Some(device),
        }
    }

    /// The file written to, while the log is on.
    pub fn path(&self) -> Option<PathBuf> {
        let open = self.inner.file.lock_or_recover();
        open.as_ref().map(|open| open.path.clone())
    }

    /// Writes a line of the service's own, e.g. which controller it opens.
    pub fn note(&self, text: &str) {
        self.entry(None, text);
    }

    /// Writes that the device is connected and what was `found`; kept for
    /// a file begun later, until the events given to
    /// [`watch`](Self::watch) end.
    pub fn connected(&self, found: &str) {
        if let Some(device) = &self.device {
            let mut connected = device.connected.lock_or_recover();
            *connected = (connected.0 + 1, Some(found.to_owned()));
        }
        self.note(&format!("connected: {found}"));
    }

    /// The number of the connection, see [`LoggedDevice::connected`].
    fn connection(&self) -> Option<u64> {
        let device = self.device.as_ref()?;
        Some(device.connected.lock_or_recover().0)
    }

    /// Forgets what was found on the connection `number`, unless the
    /// device is connected anew.
    fn disconnected(&self, number: Option<u64>) {
        if let Some(device) = &self.device {
            let mut connected = device.connected.lock_or_recover();
            if Some(connected.0) == number {
                connected.1 = None;
            }
        }
    }

    /// A sink for a [`Tap`](slotpilot_cc_wiring::Tap) that writes every
    /// byte.
    pub fn sink(&self) -> impl FnMut(Traffic) + Send + 'static + use<> {
        let log = self.clone();
        move |traffic| {
            if log.is_on() {
                log.entry(None, &traffic_text(&traffic));
            }
        }
    }

    /// As [`sink`](Self::sink), [`without_repeats`]; each time the log is
    /// switched on it begins with what is sent then.
    pub fn sink_without_repeats(&self) -> impl FnMut(Traffic) + Send + 'static {
        let log = self.clone();
        let fresh = move || without_repeats(log.sink());
        let log = self.clone();
        let mut sink = fresh();
        let mut used = false;
        move |traffic| {
            if log.is_on() {
                used = true;
                sink(traffic);
            } else if std::mem::take(&mut used) {
                sink = fresh();
            }
        }
    }

    /// Writes what the connector reports on `events` on a thread of its
    /// own, and once they end, why the connection ended as `ended` says.
    pub fn watch(
        &self,
        events: Receiver<InputEvent>,
        ended: impl Fn() -> Option<String> + Send + 'static,
    ) {
        let log = self.clone();
        let connection = self.connection();
        let spawned = thread::Builder::new()
            .name("controller-log".into())
            .spawn(move || {
                for event in events {
                    if log.is_on() {
                        let (clock, text) = event_text(&event);
                        log.entry(clock, &text);
                    }
                }
                log.disconnected(connection);
                let reason = ended().unwrap_or_else(|| "no reason given".to_owned());
                log.note(&format!("connection ended: {reason}"));
            });
        if let Err(error) = spawned {
            tracing::error!("cannot start writing the controller log: {error}");
        }
    }

    /// Writes what a Bepfe-Impulselektronik says besides on `notices`, on a
    /// thread of its own until they end.
    pub fn watch_notices(&self, notices: Receiver<Notice>) {
        let log = self.clone();
        let spawned = thread::Builder::new()
            .name("controller-log-notices".into())
            .spawn(move || {
                for notice in notices {
                    if log.is_on() {
                        log.note(&notice_text(&notice));
                    }
                }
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
                    if let TrackEvent::Pass { lane, at } = event
                        && log.is_on()
                    {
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
        if !self.is_on() {
            return;
        }
        let clock = clock_ms.map(|ms| ms.to_string()).unwrap_or_default();
        let prefix = self
            .device
            .as_ref()
            .map(|device| format!("[{}] ", *device.name.lock_or_recover()))
            .unwrap_or_default();
        self.write(&format!(
            "{}\t{clock}\t{prefix}{text}",
            host_time(SystemTime::now())
        ));
    }

    fn write(&self, line: &str) {
        let mut file = self.inner.file.lock_or_recover();
        // Switched off meanwhile.
        let Some(open) = file.as_mut() else { return };
        if let Err(error) = writeln!(open.writer, "{line}")
            && !std::mem::replace(&mut open.failed, true)
        {
            let message = format!(
                "cannot write the controller log {}: {error}",
                open.path.display()
            );
            *self.inner.failure.lock_or_recover() = Some(message.clone());
            drop(file);
            tracing::error!("{message}");
        }
    }
}

/// A new file in `folder`, created if needed, named after `now`.
fn new_file(folder: &Path, now: SystemTime) -> io::Result<(PathBuf, File)> {
    fs::create_dir_all(folder)?;
    // Two within a second get a number after the time.
    let name = file_name(now);
    let mut path = folder.join(&name);
    let mut number = 1;
    loop {
        match File::options().create_new(true).write(true).open(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && number < 100 => {
                number += 1;
                let stem = name.trim_end_matches(".log");
                path = folder.join(format!("{stem}-{number}.log"));
            }
            opened => return Ok((path, opened?)),
        }
    }
}

/// How long the controller logs of the tray are kept.
pub const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// Deletes the controller logs in `folder` that are older than [`KEEP`]:
/// files named as [`file_name`] does that were begun and last written
/// before. Anything else stays, as do the file `in_use` and files that
/// cannot be deleted.
pub fn delete_old(folder: &Path, now: SystemTime, in_use: Option<&Path>) {
    let Some(before) = now.checked_sub(KEEP) else {
        return;
    };
    let oldest = file_name(before);
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        // Nothing was logged yet.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => {
            tracing::warn!("cannot look for old logs in {}: {error}", folder.display());
            return;
        }
    };
    for entry in entries.flatten() {
        let (name, path) = (entry.file_name(), entry.path());
        // The names sort by time.
        let begun_before = name
            .to_str()
            .and_then(begun)
            .is_some_and(|begun| begun < &oldest[..begun.len()]);
        if !begun_before || in_use == Some(path.as_path()) {
            continue;
        }
        // Not that of a link's target, nor what the folder says, which is
        // behind on Windows.
        let old = fs::symlink_metadata(&path).is_ok_and(|data| {
            data.is_file() && data.modified().is_ok_and(|written| written < before)
        });
        if !old {
            continue;
        }
        match fs::remove_file(&path) {
            Ok(()) => tracing::info!("deleted the old controller log {}", path.display()),
            Err(error) => tracing::warn!("cannot delete {}: {error}", path.display()),
        }
    }
}

/// The newest controller log in `folders`, by the times in their names.
pub fn newest(folders: &[PathBuf]) -> Option<PathBuf> {
    let files = folders
        .iter()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let begun = begun(&name)?.to_owned();
            // Of those begun in the same second, the one with the highest
            // number is the newest.
            let number = name[begun.len()..].trim_matches(|c: char| !c.is_ascii_digit());
            let number: u32 = number.parse().unwrap_or(0);
            Some((begun, number, entry.path()))
        });
    files
        .max_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)))
        .map(|(_, _, path)| path)
}

/// The part of a controller log's file name with the time it was begun,
/// `controller-<time>Z`; `None` for any other name.
fn begun(name: &str) -> Option<&str> {
    const SHAPE: &[u8] = b"controller-0000-00-00T00-00-00Z";
    let (begun, rest) = name.split_at_checked(SHAPE.len())?;
    let fits = begun.bytes().zip(SHAPE).all(|(byte, shape)| match shape {
        b'0' => byte.is_ascii_digit(),
        shape => byte == *shape,
    });
    let number = rest.strip_suffix(".log")?;
    let numbered = number
        .strip_prefix('-')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|byte| byte.is_ascii_digit()));
    (fits && (number.is_empty() || numbered)).then_some(begun)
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
        if self.log.is_on() {
            let (clock, text) = sample_text(&sample);
            self.log.entry(clock, &text);
        }
        Some(sample)
    }

    fn interruption(&self) -> Option<Interruption> {
        self.inner.interruption()
    }

    fn power_bypassed(&self) -> bool {
        self.inner.power_bypassed()
    }
}

/// What a Bepfe-Impulselektronik said besides, its bytes escaped.
fn notice_text(notice: &Notice) -> String {
    match notice {
        Notice::Unknown(text) => format!("unknown message \"{}\"", text.escape_ascii()),
        Notice::Refused(sent) => {
            format!("command refused, sent last \"{}\"", sent.escape_ascii())
        }
        Notice::Chaos { from, to } => format!("chaos button: from {from} to {to}, not evaluated"),
        Notice::Bridged(true) => "its bridge is on: the track power cannot be switched off".into(),
        Notice::Bridged(false) => "its bridge is off".into(),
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
/// <key>=<value>` replaced, and its checksum, which no longer fits, left
/// out.
fn redact_set(line: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(line);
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
        InputEvent::StartPressed { button, at } => {
            (ms(at), format!("start button {} held", button + 1))
        }
        InputEvent::ReadyPressed { button, at } => {
            (ms(at), format!("ready button {} pressed", button + 1))
        }
        InputEvent::InputsChanged { inputs, at } => (ms(at), format!("inputs {inputs:#x}")),
        InputEvent::EventsLost { count } => (None, format!("the controller lost {count} events")),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, UNIX_EPOCH};

    use slotpilot_cc_cockpitxp::due::fake::{FakeBoard, IDLE};
    use slotpilot_cc_cockpitxp::due::{Timing, start};
    use slotpilot_cc_wiring::{Input, LaneConfig, Level, Tap, WiringConfig};

    use super::*;

    const WAIT: Duration = Duration::from_secs(3);

    fn at(ms: u64) -> Timestamp {
        Timestamp::from_millis(ms)
    }

    /// A log that is on, in a new file in `folder`.
    fn log_in(folder: &Path, now: SystemTime) -> ControllerLog {
        let log = ControllerLog::default();
        log.switch_on(folder, now).unwrap();
        log
    }

    fn text_of(log: &ControllerLog) -> String {
        fs::read_to_string(log.path().expect("the log is on")).unwrap()
    }

    fn relays() -> Arc<Mutex<DeviceId>> {
        Arc::new(Mutex::new(DeviceId::new("relays").unwrap()))
    }

    #[test]
    fn the_newest_log_is_found_by_its_name() {
        let [a, b] = [(); 2].map(|()| tempfile::tempdir().unwrap());
        let folders = [
            a.path().to_owned(),
            b.path().to_owned(),
            a.path().join("gone"),
        ];
        assert_eq!(newest(&folders), None);
        for (folder, name) in [
            (&a, "controller-2026-12-22T10-00-00Z.log"),
            (&b, "controller-2026-12-23T10-00-00Z.log"),
            (&b, "controller-2026-12-23T10-00-00Z-2.log"),
            (&b, "controller-2026-12-23T10-00-00Z-10.log"),
            (&a, "controller-of-anna.log"),
        ] {
            fs::write(folder.path().join(name), "").unwrap();
        }
        assert_eq!(
            newest(&folders),
            Some(b.path().join("controller-2026-12-23T10-00-00Z-10.log"))
        );
    }

    #[test]
    fn it_is_switched_while_a_device_is_connected() {
        let folder = tempfile::tempdir().unwrap();
        let log = ControllerLog::default();
        let device = log.for_device(relays());
        let mut sink = device.sink();
        device.connected("a box");
        sink(Traffic::Sent(vec![1]));
        assert!(!log.is_on());
        assert_eq!(log.path(), None);

        log.switch_on(folder.path(), UNIX_EPOCH).unwrap();
        sink(Traffic::Sent(vec![2]));
        let first = log.path().unwrap();
        // On already: the same file goes on.
        log.switch_on(folder.path(), UNIX_EPOCH).unwrap();
        assert_eq!(log.path().as_ref(), Some(&first));
        log.switch_off();
        sink(Traffic::Sent(vec![3]));
        log.switch_on(folder.path(), UNIX_EPOCH).unwrap();
        sink(Traffic::Sent(vec![4]));
        assert_ne!(log.path().as_ref(), Some(&first));

        let text = fs::read_to_string(first).unwrap();
        assert!(text.contains("\t[relays] connected already: a box\n"));
        assert!(text.contains("→ 02"), "{text}");
        assert!(!text.contains("→ 01") && !text.contains("→ 03"), "{text}");
        assert!(text_of(&log).contains("→ 04"));
    }

    #[test]
    fn a_device_that_is_gone_is_not_named_as_connected() {
        let folder = tempfile::tempdir().unwrap();
        let log = ControllerLog::default();
        let device = log.for_device(relays());
        let (events, inputs) = mpsc::channel();
        device.connected("a box");
        device.watch(inputs, || None);
        drop(events);
        let until = std::time::Instant::now() + WAIT;
        while device
            .device
            .as_ref()
            .unwrap()
            .connected
            .lock()
            .unwrap()
            .1
            .is_some()
        {
            assert!(std::time::Instant::now() < until);
            thread::sleep(Duration::from_millis(5));
        }
        log.switch_on(folder.path(), UNIX_EPOCH).unwrap();
        assert!(!text_of(&log).contains("a box"));
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_an_error_and_it_stays_off() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("file");
        fs::write(&file, "").unwrap();
        let log = ControllerLog::default();
        assert!(log.switch_on(&file, UNIX_EPOCH).is_err());
        assert!(!log.is_on());
    }

    /// A disk that is full, where the system has one to try.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_failed_write_is_told_once() {
        let log = ControllerLog::default();
        let full = || OpenFile {
            path: "/dev/full".into(),
            writer: LineWriter::new(File::options().write(true).open("/dev/full").unwrap()),
            failed: false,
        };
        *log.inner.file.lock().unwrap() = Some(full());
        log.inner.on.store(true, Ordering::Relaxed);
        assert_eq!(log.take_failure(), None);
        log.note("one");
        log.note("two");
        assert!(log.take_failure().unwrap().contains("/dev/full"));
        assert_eq!(log.take_failure(), None);
    }

    #[test]
    fn a_secret_stays_out_when_switched_on_in_the_middle_of_it() {
        let folder = tempfile::tempdir().unwrap();
        let log = ControllerLog::default();
        let mut sink = redact_osrp_sets(log.sink());
        sink(Traffic::Sent(b"C9 SET wifi_password=\"F".to_vec()));
        log.switch_on(folder.path(), UNIX_EPOCH).unwrap();
        sink(Traffic::Sent(b"FF\" *1234\n".to_vec()));
        let text = text_of(&log);
        let redacted = traffic_text(&Traffic::Sent(
            b"C9 SET wifi_password=<redacted>\n".to_vec(),
        ));
        assert!(text.contains(&redacted), "{text}");
        assert!(!text.contains("46 46"), "{text}");
    }

    #[test]
    fn repeats_are_left_out_anew_each_time_it_is_on() {
        let folder = tempfile::tempdir().unwrap();
        let log = log_in(folder.path(), UNIX_EPOCH);
        let mut sink = log.sink_without_repeats();
        let mut send = || sink(Traffic::Sent(vec![7]));
        send();
        send();
        assert_eq!(text_of(&log).matches("→ 07").count(), 1);
        log.switch_off();
        send();
        log.switch_on(folder.path(), UNIX_EPOCH).unwrap();
        send();
        assert_eq!(text_of(&log).matches("→ 07").count(), 1);
    }

    #[test]
    fn only_old_controller_logs_are_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let now = UNIX_EPOCH + Duration::from_secs(1_796_758_794);
        let days = |days: u64| now - Duration::from_secs(days * 24 * 60 * 60);
        let file = |name: &str, written: SystemTime| {
            let file = File::create(folder.path().join(name)).unwrap();
            file.set_modified(written).unwrap();
        };
        let old = file_name(days(31));
        file(&old, days(31));
        file(&old.replace(".log", "-2.log"), days(31));
        let in_use = file_name(days(45));
        let kept = [
            in_use.clone(),
            file_name(days(29)),
            // Begun long ago, but still written to lately.
            file_name(days(40)),
            "controller-notes.log".to_owned(),
            old.replace(".log", "-copy.log"),
            old.replace(".log", ".txt"),
            format!("my-{old}"),
            "slotpilot.2020-01-01.log".to_owned(),
        ];
        for (index, name) in kept.iter().enumerate() {
            file(name, days(if index == 2 { 2 } else { 31 }));
        }
        fs::create_dir(folder.path().join(file_name(days(50)))).unwrap();
        delete_old(folder.path(), now, Some(&folder.path().join(in_use)));
        let mut left: Vec<String> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let mut wanted = kept.to_vec();
        wanted.push(file_name(days(50)));
        wanted.sort();
        assert_eq!(left, wanted);
        delete_old(&folder.path().join("missing"), now, None);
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
        let first = log_in(folder.path(), time);
        let second = log_in(folder.path(), time);
        assert_ne!(first.path(), second.path());
        assert!(
            second
                .path()
                .unwrap()
                .ends_with("controller-2026-12-08T19-39-54Z-2.log")
        );
    }

    #[test]
    fn entries_of_a_device_name_it() {
        let folder = tempfile::tempdir().unwrap();
        let log = log_in(folder.path(), UNIX_EPOCH);
        log.note("opening");
        let device = Arc::new(Mutex::new(DeviceId::new("relays").unwrap()));
        let device_log = log.for_device(device.clone());
        device_log.note("opening");
        *device.lock().unwrap() = DeviceId::new("power").unwrap();
        device_log.note("connected");
        let text = text_of(&log);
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
        let log = log_in(folder.path(), SystemTime::now());
        assert!(log.path().unwrap().starts_with(folder.path()));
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
        let cockpitxp = start(
            Tap::new(board, log.sink()),
            WiringConfig::new(lanes),
            timing,
        )
        .unwrap();
        let controller = cockpitxp.controller.clone();
        log.watch(cockpitxp.inputs, move || {
            controller.ended().map(|ended| ended.to_string())
        });
        let events = log.relay(cockpitxp.connection.events);
        state.lock().unwrap().event(IDLE & !0b1);
        assert!(matches!(
            events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
        state.lock().unwrap().unplugged = true;

        let deadline = std::time::Instant::now() + WAIT;
        let text = loop {
            let text = text_of(&log);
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
        sink(Traffic::Sent(b"secret\" *1234\nC8 PING *ABCD\n".to_vec()));
        sink(Traffic::Received(b"R7 OK *0000\n".to_vec()));
        let seen = seen.lock().unwrap();
        assert_eq!(
            *seen,
            [
                Traffic::Sent(b"C7 SET wifi_password=<redacted>\n".to_vec()),
                Traffic::Sent(b"C8 PING *ABCD\n".to_vec()),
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
