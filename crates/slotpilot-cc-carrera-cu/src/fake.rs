//! A fake Control Unit, for tests of this crate and of crates that use it.
//!
//! [`FakeCu`] plays the Control Unit as the published descriptions of the
//! protocol have it, where they agree, and as this connector assumes where
//! they do not (each such guess is a setting):
//!
//! - both framings: the serial port's ([`FakeCu::serial`]: `"` + frame +
//!   `$`, answers ending with `$`, `#` for a command it does not know) and
//!   Bluetooth LE's (`ble`: frames alone, answers to `?` and `0` without
//!   their letter unless [`Settings::ble_letters`], commands acknowledged
//!   by their letter alone; [`FakeRadio`] has fake Control Units nearby
//!   for the Bluetooth LE connector);
//! - the older (16 characters) or newer (18) status, any version;
//! - the passes in a queue, handed out before the status, each twice if
//!   asked ([`Settings::duplicates`]);
//! - the start lights: the start key from 0 to 1 (every car stops), from
//!   1 to the countdown 2 to 6 a step at a time ([`Settings::step`]), 7,
//!   then 0; during the countdown back to 1; a false start 8, then 9,
//!   until the key goes back to 1; ESC from 1 to 0 if
//!   [`Settings::esc_releases`]. A pass while the lights are not 0 does
//!   not count. Every change of the lights to a value other than 0 clears
//!   the mask;
//! - the mask (`:`), the timer reset (`=`: the timer to 0, the pit lane
//!   flags cleared, the tanks filled unless the lights are on);
//! - fuel by the mode bits: without a pit lane adapter every level is 0;
//!   with one a lap costs [`Settings::fuel_per_lap`] while the fuel mode is
//!   on, a car in the pit lane refuels, and an empty car's laps do not
//!   count unless [`Settings::empty_counts`];
//! - sector times: passes at sensor groups 2 and 3;
//! - data words (`J`) kept, each taking [`Settings::program_time`], a
//!   start key pressed meanwhile taking effect only after;
//! - faults: [`Fault`]s for the next answers, standby (no answers at all)
//!   and a link that is gone.

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_core::LockExt;

use crate::ble::{BleError, Central, Found, Link, NAME};

use crate::codec::{
    CARS, END, Key, Program, Request, SERIAL_START, Status, Timer, UNKNOWN, Version,
};

/// What the next answer goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// No answer.
    Silent,
    /// The answer with a wrong checksum.
    BadChecksum,
    /// `#` instead of the answer.
    Unknown,
    /// The answer only after this long.
    Late(Duration),
}

/// How the fake behaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub version: String,
    /// The newer, 18 characters long status.
    pub long_status: bool,
    /// Each pass is handed out twice.
    pub duplicates: bool,
    /// How long a step of the countdown takes.
    pub step: Duration,
    /// ESC releases the cars halted at 1 without a countdown.
    pub esc_releases: bool,
    /// The answers over Bluetooth LE keep their letter.
    pub ble_letters: bool,
    /// What a lap costs while the fuel mode is on.
    pub fuel_per_lap: u8,
    /// An empty car's laps still count.
    pub empty_counts: bool,
    /// How long a data word takes to send to the cars.
    pub program_time: Duration,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            version: "5337".into(),
            long_status: true,
            duplicates: false,
            step: Duration::from_secs(1),
            esc_releases: false,
            ble_letters: false,
            fuel_per_lap: 1,
            empty_counts: false,
            program_time: Duration::ZERO,
        }
    }
}

/// The Control Unit's state.
#[derive(Debug)]
pub struct State {
    pub settings: Settings,
    /// The timer: this many ms at `timer_since`.
    timer_base: u32,
    timer_since: Instant,
    passes: VecDeque<Timer>,
    /// The pass at the head of the queue was handed out once already.
    handed_once: bool,
    /// The start lights, 0 to 9.
    pub start: u8,
    step_since: Instant,
    /// The countdown stands at this light until this is `None`, then goes
    /// on a step later.
    pub hold_at: Option<u8>,
    pub mask: u8,
    /// The mode bits: 1 fuel on, 2 real, 4 pit lane adapter, 8 lap
    /// counter.
    pub mode: u8,
    pub fuel: [u8; CARS],
    pub pit: u8,
    /// Keys pressed by the host, in order.
    pub presses: Vec<Key>,
    /// Data words received, in order.
    pub programmed: Vec<Program>,
    /// Every frame the host sent, as received.
    pub received: Vec<Vec<u8>>,
    /// Faults for the next answers, in order.
    pub faults: VecDeque<Fault>,
    /// Asleep: it answers nothing.
    pub standby: bool,
    /// The link is gone: reading and writing fail.
    pub gone: bool,
    busy_until: Instant,
    /// Start key presses waiting for the data words to be sent.
    delayed: Vec<Instant>,
}

impl State {
    fn new(settings: Settings) -> State {
        let now = Instant::now();
        State {
            settings,
            timer_base: 0,
            timer_since: now,
            passes: VecDeque::new(),
            handed_once: false,
            start: 0,
            step_since: now,
            hold_at: None,
            mask: 0,
            mode: 0,
            fuel: [15, 15, 15, 15, 15, 15, 0, 0],
            pit: 0,
            presses: Vec::new(),
            programmed: Vec::new(),
            received: Vec::new(),
            faults: VecDeque::new(),
            standby: false,
            gone: false,
            busy_until: now,
            delayed: Vec::new(),
        }
    }

    /// The timer now.
    pub fn timer(&self) -> u32 {
        let elapsed = u32::try_from(self.timer_since.elapsed().as_millis()).unwrap_or(u32::MAX);
        self.timer_base.wrapping_add(elapsed)
    }

    /// Sets the timer to `ms` now.
    pub fn set_timer(&mut self, ms: u32) {
        self.timer_base = ms;
        self.timer_since = Instant::now();
    }

    fn set_start(&mut self, start: u8, now: Instant) {
        if start != 0 && start != self.start {
            self.mask = 0;
        }
        self.start = start;
        self.step_since = now;
    }

    /// Lets time pass: the countdown and a false start go on, presses
    /// delayed by data words take effect.
    fn tick(&mut self, now: Instant) {
        if now >= self.busy_until {
            for _ in std::mem::take(&mut self.delayed) {
                self.start_key(now);
            }
        }
        let step = self.settings.step;
        while matches!(self.start, 2..=8) && now.duration_since(self.step_since) >= step {
            if self.hold_at == Some(self.start) {
                self.step_since = now;
                break;
            }
            let next = match self.start {
                7 => 0,
                8 => 9,
                start => start + 1,
            };
            let since = self.step_since + step;
            self.set_start(next, since);
        }
    }

    /// The start key, pressed by the host or at the track.
    fn start_key(&mut self, now: Instant) {
        let next = match self.start {
            0 => 1,
            1 => 2,
            _ => 1,
        };
        self.set_start(next, now);
    }

    fn pit_lane(&self) -> bool {
        self.mode & 4 != 0
    }

    fn fuel_on(&self) -> bool {
        self.mode & 3 != 0
    }

    /// A car passes sensor group `group` now.
    fn pass(&mut self, car: u8, group: u8) {
        self.tick(Instant::now());
        if self.start != 0 {
            return;
        }
        let index = usize::from(car.saturating_sub(1)).min(CARS - 1);
        if group == 1 {
            if self.mask >> index & 1 != 0 {
                return;
            }
            if self.pit_lane() && self.fuel_on() && car <= 6 {
                if self.fuel[index] == 0 && !self.settings.empty_counts {
                    return;
                }
                self.fuel[index] = self.fuel[index].saturating_sub(self.settings.fuel_per_lap);
            }
        }
        let time = self.timer();
        self.passes.push_back(Timer { car, time, group });
    }

    fn status(&self) -> Status {
        let pit_lane = self.pit_lane();
        Status {
            fuel: if pit_lane { self.fuel } else { [0; CARS] },
            start: self.start,
            mode: self.mode,
            pit: if pit_lane { self.pit } else { 0 },
            display: 8,
            extra: self.settings.long_status.then_some(*b"00"),
        }
    }

    /// The next pass for a poll, else the status.
    fn poll(&mut self) -> Vec<u8> {
        let Some(&timer) = self.passes.front() else {
            return self.status().encode();
        };
        if self.settings.duplicates && !self.handed_once {
            self.handed_once = true;
        } else {
            self.handed_once = false;
            self.passes.pop_front();
        }
        timer.encode()
    }

    /// Takes a request frame (without framing): the answer's frame, as a
    /// serial port carries it without its `$`; `None` for none.
    fn answer(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        let now = Instant::now();
        self.tick(now);
        self.received.push(frame.to_vec());
        if self.standby {
            return None;
        }
        let Some(request) = Request::decode(frame) else {
            return Some(vec![UNKNOWN]);
        };
        let answer = match request {
            Request::Version => Version(self.settings.version.clone()).encode(),
            Request::Poll => self.poll(),
            Request::Program(program) => {
                self.programmed.push(program);
                self.busy_until = self.busy_until.max(now) + self.settings.program_time;
                vec![b'J']
            }
            Request::Mask(mask) => {
                self.mask = mask;
                vec![b':']
            }
            Request::ResetTimer => {
                self.set_timer(0);
                self.pit = 0;
                if self.start == 0 {
                    for fuel in &mut self.fuel[..6] {
                        *fuel = 15;
                    }
                }
                vec![b'=']
            }
            Request::Press(key) => {
                self.presses.push(key);
                match key {
                    Key::Start if now < self.busy_until => self.delayed.push(now),
                    Key::Start => self.start_key(now),
                    Key::PaceCar if self.start == 1 && self.settings.esc_releases => {
                        self.set_start(0, now)
                    }
                    _ => {}
                }
                vec![b'T']
            }
        };
        Some(answer)
    }
}

/// An answer on its way, with when it arrives.
type Outgoing = VecDeque<(Instant, Vec<u8>)>;

/// A fake Control Unit; clones share it.
#[derive(Clone)]
pub struct FakeCu {
    state: Arc<Mutex<State>>,
}

impl Default for FakeCu {
    fn default() -> FakeCu {
        FakeCu::new(Settings::default())
    }
}

impl FakeCu {
    pub fn new(settings: Settings) -> FakeCu {
        FakeCu {
            state: Arc::new(Mutex::new(State::new(settings))),
        }
    }

    /// Its state, to look at or change; time is let pass first.
    pub fn state(&self) -> MutexGuard<'_, State> {
        let mut state = self.state.lock_or_recover();
        state.tick(Instant::now());
        state
    }

    /// Car `car` (1 to 8) crosses the finish line now.
    pub fn pass(&self, car: u8) {
        self.state.lock_or_recover().pass(car, 1);
    }

    /// Car `car` passes a check lane's timing point now: sensor group 2
    /// for the first, 3 for the second.
    pub fn sector(&self, car: u8, group: u8) {
        self.state.lock_or_recover().pass(car, group);
    }

    /// Someone presses the start key at the track.
    pub fn press_start_key(&self) {
        self.state.lock_or_recover().start_key(Instant::now());
    }

    /// A car moves during the countdown.
    pub fn false_start(&self) {
        let mut state = self.state();
        if matches!(state.start, 2..=7) {
            state.set_start(8, Instant::now());
        }
    }

    /// The start lights now.
    pub fn start(&self) -> u8 {
        self.state().start
    }

    /// The countdown stands at `light` (2 to 7) each time it gets there,
    /// or with `None` goes on.
    pub fn hold_at(&self, light: Option<u8>) {
        self.state().hold_at = light;
    }

    /// Sets the mode bits (fuel switch, pit lane adapter).
    pub fn set_mode(&self, mode: u8) {
        self.state().mode = mode;
    }

    /// Car `car` (1 to 6) drives over the fuel sensor of the pit lane.
    pub fn enter_pit(&self, car: u8) {
        let mut state = self.state();
        if state.pit_lane() {
            state.pit |= 1 << (car - 1);
        }
    }

    /// Car `car` in the pit lane takes `amount` of fuel.
    pub fn refuel(&self, car: u8, amount: u8) {
        let mut state = self.state();
        let index = usize::from(car - 1);
        if state.pit >> index & 1 != 0 {
            state.fuel[index] = (state.fuel[index] + amount).min(15);
        }
    }

    /// Car `car` drives off with more than half throttle.
    pub fn leave_pit(&self, car: u8) {
        self.state().pit &= !(1 << (car - 1));
    }

    /// The next answers go through `faults`, in order.
    pub fn fault(&self, faults: impl IntoIterator<Item = Fault>) {
        self.state().faults.extend(faults);
    }

    /// The fake's end of a serial cable.
    pub fn serial(&self) -> FakeSerial {
        FakeSerial {
            cu: self.clone(),
            incoming: Vec::new(),
            outgoing: VecDeque::new(),
        }
    }

    /// Takes a request as it came, over Bluetooth LE if `ble`: the bytes of the
    /// answer, when they arrive, if one comes.
    fn respond(&self, frame: &[u8], ble: bool) -> Option<(Instant, Vec<u8>)> {
        let mut state = self.state.lock_or_recover();
        let mut answer = state.answer(frame)?;
        let mut at = Instant::now();
        match state.faults.pop_front() {
            None => {}
            Some(Fault::Silent) => return None,
            Some(Fault::Unknown) => answer = vec![UNKNOWN],
            Some(Fault::BadChecksum) => {
                if answer.len() > 1
                    && let Some(last) = answer.last_mut()
                {
                    *last = if *last == b'0' { b'1' } else { b'0' };
                }
            }
            Some(Fault::Late(by)) => at += by,
        }
        if answer == [UNKNOWN] {
            return Some((at, answer));
        }
        let reads = matches!(answer[0], b'0' | b'?') && answer.len() > 1;
        if ble {
            if reads {
                if !state.settings.ble_letters {
                    answer.remove(0);
                }
                answer.push(END);
            }
        } else {
            answer.push(END);
        }
        Some((at, answer))
    }

    fn gone(&self) -> bool {
        self.state.lock_or_recover().gone
    }
}

/// How long a read of the fake port waits when nothing came.
const READ_WAIT: Duration = Duration::from_millis(1);

/// The fake's end of a serial cable: what the host writes is read as `"`
/// + frame + `$`, the answers come back as bytes.
pub struct FakeSerial {
    cu: FakeCu,
    incoming: Vec<u8>,
    outgoing: Outgoing,
}

fn gone() -> io::Error {
    io::Error::new(ErrorKind::BrokenPipe, "the Control Unit is gone")
}

impl Write for FakeSerial {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.cu.gone() {
            return Err(gone());
        }
        self.incoming.extend_from_slice(bytes);
        while let Some(end) = self.incoming.iter().position(|&b| b == END) {
            let raw: Vec<u8> = self.incoming.drain(..=end).collect();
            let frame = match raw.iter().position(|&b| b == SERIAL_START) {
                Some(start) => &raw[start + 1..raw.len() - 1],
                None => continue,
            };
            if let Some(answer) = self.cu.respond(frame, false) {
                self.outgoing.push_back(answer);
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for FakeSerial {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.cu.gone() {
            return Err(gone());
        }
        let ready = self
            .outgoing
            .front()
            .is_some_and(|(at, _)| *at <= Instant::now());
        if !ready {
            thread::sleep(READ_WAIT);
            return Err(ErrorKind::TimedOut.into());
        }
        let (_, bytes) = self.outgoing.front_mut().expect("checked above");
        let n = bytes.len().min(buffer.len());
        buffer[..n].copy_from_slice(&bytes[..n]);
        bytes.drain(..n);
        if bytes.is_empty() {
            self.outgoing.pop_front();
        }
        Ok(n)
    }
}

/// The fake's side of a Bluetooth LE link: each write a frame, each
/// answer a notification.
pub struct FakeAir {
    cu: FakeCu,
    notifications: Outgoing,
}

impl FakeCu {
    /// The fake's side of a Bluetooth LE link.
    pub fn air(&self) -> FakeAir {
        FakeAir {
            cu: self.clone(),
            notifications: VecDeque::new(),
        }
    }
}

impl FakeAir {
    /// The host writes `frame`.
    pub fn write(&mut self, frame: &[u8]) -> io::Result<()> {
        if self.cu.gone() {
            return Err(gone());
        }
        if let Some(answer) = self.cu.respond(frame, true) {
            self.notifications.push_back(answer);
        }
        Ok(())
    }

    /// The next notification, waiting up to `wait`.
    pub fn notification(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        let until = Instant::now() + wait;
        loop {
            if self.cu.gone() {
                return Err(gone());
            }
            if let Some((at, _)) = self.notifications.front()
                && *at <= Instant::now()
            {
                return Ok(self.notifications.pop_front().map(|(_, bytes)| bytes));
            }
            if Instant::now() >= until {
                return Ok(None);
            }
            thread::sleep(READ_WAIT);
        }
    }
}

/// A Control Unit nearby, as [`FakeRadio`] has it.
pub struct FakePeripheral {
    pub found: Found,
    pub cu: FakeCu,
    /// The system knows it without a scan.
    pub known: bool,
    pub in_range: bool,
    /// Counts the breaks of its links; a link of an older count is gone.
    breaks: Arc<AtomicU32>,
    connects: usize,
}

/// A radio with fake Control Units nearby.
#[derive(Default)]
pub struct FakeRadio {
    peripherals: Mutex<Vec<FakePeripheral>>,
    /// How many scans ran.
    pub scans: AtomicUsize,
}

impl FakeRadio {
    /// Puts `cu` nearby as peripheral `id` at `address`, advertising as
    /// AppConnect does.
    pub fn add(&self, id: &str, address: Option<&str>, cu: FakeCu) {
        self.peripherals.lock_or_recover().push(FakePeripheral {
            found: Found {
                id: id.into(),
                address: address.map(str::to_owned),
                name: Some(NAME.into()),
            },
            cu,
            known: true,
            in_range: true,
            breaks: Arc::default(),
            connects: 0,
        });
    }

    /// Changes peripheral `id`.
    pub fn peripheral(&self, id: &str, change: impl FnOnce(&mut FakePeripheral)) {
        let mut peripherals = self.peripherals.lock_or_recover();
        if let Some(peripheral) = peripherals.iter_mut().find(|p| p.found.id == id) {
            change(peripheral);
        }
    }

    /// Breaks the links to peripheral `id`.
    pub fn cut(&self, id: &str) {
        self.peripheral(id, |p| {
            p.breaks.fetch_add(1, Ordering::SeqCst);
        });
    }

    /// How often peripheral `id` was connected to.
    pub fn connects(&self, id: &str) -> usize {
        let peripherals = self.peripherals.lock_or_recover();
        peripherals
            .iter()
            .find(|p| p.found.id == id)
            .map_or(0, |p| p.connects)
    }
}

impl Central for FakeRadio {
    fn peripherals(&self, scan: Option<Duration>) -> Result<Vec<Found>, BleError> {
        if scan.is_some() {
            self.scans.fetch_add(1, Ordering::SeqCst);
        }
        let peripherals = self.peripherals.lock_or_recover();
        Ok(peripherals
            .iter()
            .filter(|p| p.in_range && (scan.is_some() || p.known))
            .map(|p| p.found.clone())
            .collect())
    }

    fn connect(&self, id: &str, _until: Option<Instant>) -> Result<Box<dyn Link>, BleError> {
        let mut peripherals = self.peripherals.lock_or_recover();
        let peripheral = peripherals
            .iter_mut()
            .find(|p| p.found.id == id)
            .ok_or_else(|| BleError::Connect(format!("peripheral {id} is not known")))?;
        if !peripheral.in_range {
            return Err(BleError::Connect("out of range".into()));
        }
        peripheral.connects += 1;
        Ok(Box::new(FakeLink {
            air: peripheral.cu.air(),
            count: peripheral.breaks.load(Ordering::SeqCst),
            breaks: peripheral.breaks.clone(),
        }))
    }
}

/// A link to a fake Control Unit, gone once its peripheral broke links.
struct FakeLink {
    air: FakeAir,
    count: u32,
    breaks: Arc<AtomicU32>,
}

impl FakeLink {
    fn check(&self) -> io::Result<()> {
        if self.breaks.load(Ordering::SeqCst) == self.count {
            Ok(())
        } else {
            Err(io::Error::new(
                ErrorKind::NotConnected,
                "the Bluetooth link is gone",
            ))
        }
    }
}

impl Link for FakeLink {
    fn write(&mut self, frame: &[u8]) -> io::Result<()> {
        self.check()?;
        self.air.write(frame)
    }

    fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        self.check()?;
        self.air.notification(wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{Reply, ble_frame, parse};

    fn ask(serial: &mut FakeSerial, frame: &[u8]) -> Vec<u8> {
        serial.write_all(&[b"\"", frame, b"$"].concat()).unwrap();
        let mut answer = Vec::new();
        let until = Instant::now() + Duration::from_secs(1);
        while Instant::now() < until {
            let mut byte = [0];
            match serial.read(&mut byte) {
                Ok(1) => {
                    answer.push(byte[0]);
                    if byte[0] == END || byte[0] == UNKNOWN {
                        return answer;
                    }
                }
                _ => continue,
            }
        }
        answer
    }

    #[test]
    fn it_answers_over_the_serial_port() {
        let cu = FakeCu::default();
        let mut serial = cu.serial();
        assert_eq!(ask(&mut serial, b"0"), b"053372$");
        let status = ask(&mut serial, b"?");
        assert_eq!(status.len(), 19);
        assert!(matches!(
            parse(&status[..18]),
            Ok(Reply::Status(status)) if status.fuel == [0; CARS] && status.start == 0
        ));
        assert_eq!(ask(&mut serial, b"H"), b"#");
        assert_eq!(ask(&mut serial, b"=101"), b"=$");
        assert_eq!(ask(&mut serial, b"T22"), b"T$");
        assert_eq!(cu.start(), 1);
        assert_eq!(cu.state().presses, [Key::Start]);
    }

    #[test]
    fn it_answers_over_the_air_without_letters() {
        let cu = FakeCu::default();
        let mut air = cu.air();
        air.write(b"0").unwrap();
        let wait = Duration::from_millis(10);
        assert_eq!(air.notification(wait).unwrap().unwrap(), b"53372$");
        air.write(b"J60910").unwrap();
        assert_eq!(air.notification(wait).unwrap().unwrap(), b"J");
        cu.pass(3);
        air.write(b"?").unwrap();
        let pass = air.notification(wait).unwrap().unwrap();
        assert!(matches!(
            parse(&ble_frame(&pass)),
            Ok(Reply::Timer(Timer { car: 3, .. }))
        ));
        cu.state().settings.ble_letters = true;
        air.write(b"0").unwrap();
        assert_eq!(air.notification(wait).unwrap().unwrap(), b"053372$");
    }

    #[test]
    fn the_older_firmware_has_the_shorter_status() {
        let cu = FakeCu::new(Settings {
            long_status: false,
            version: "5321".into(),
            ..Settings::default()
        });
        let mut serial = cu.serial();
        assert_eq!(ask(&mut serial, b"0"), b"05321;$");
        let status = ask(&mut serial, b"?");
        assert_eq!(status.len(), 17);
        assert!(matches!(parse(&status[..16]), Ok(Reply::Status(_))));
    }

    #[test]
    fn passes_come_before_the_status_and_twice_if_asked() {
        let cu = FakeCu::new(Settings {
            duplicates: true,
            ..Settings::default()
        });
        let mut serial = cu.serial();
        cu.pass(1);
        cu.sector(2, 2);
        let answers: Vec<_> = (0..5).map(|_| ask(&mut serial, b"?")).collect();
        assert_eq!(answers[0], answers[1]);
        assert_eq!(answers[2], answers[3]);
        assert!(matches!(
            parse(&answers[2][..12]),
            Ok(Reply::Timer(Timer {
                car: 2,
                group: 2,
                ..
            }))
        ));
        assert!(answers[4].starts_with(b"?:"));
    }

    #[test]
    fn the_start_lights_count_down_on_their_own() {
        let cu = FakeCu::new(Settings {
            step: Duration::from_millis(10),
            ..Settings::default()
        });
        cu.state().mask = 0b1;
        cu.press_start_key();
        assert_eq!(cu.start(), 1);
        assert_eq!(cu.state().mask, 0, "the lights clear the mask");
        cu.press_start_key();
        assert_eq!(cu.start(), 2);
        thread::sleep(Duration::from_millis(35));
        assert!(matches!(cu.start(), 5..=6));
        thread::sleep(Duration::from_millis(40));
        assert_eq!(cu.start(), 0);
    }

    #[test]
    fn a_false_start_shows_8_then_9_until_the_key() {
        let cu = FakeCu::new(Settings {
            step: Duration::from_millis(10),
            ..Settings::default()
        });
        cu.press_start_key();
        cu.press_start_key();
        cu.false_start();
        assert_eq!(cu.start(), 8);
        thread::sleep(Duration::from_millis(30));
        assert_eq!(cu.start(), 9);
        cu.press_start_key();
        assert_eq!(cu.start(), 1);
    }

    #[test]
    fn passes_do_not_count_while_the_lights_are_on_or_masked() {
        let cu = FakeCu::default();
        cu.press_start_key();
        cu.pass(1);
        assert!(cu.state().passes.is_empty());
        cu.state().start = 0;
        cu.state().mask = 0b10;
        cu.pass(2);
        cu.sector(2, 2);
        assert_eq!(cu.state().passes.len(), 1);
    }

    #[test]
    fn fuel_follows_the_mode_bits() {
        let cu = FakeCu::default();
        let mut serial = cu.serial();
        let status = |serial: &mut FakeSerial| match parse(&ask(serial, b"?")[..18]) {
            Ok(Reply::Status(status)) => status,
            other => panic!("{other:?}"),
        };
        cu.set_mode(1);
        cu.pass(1);
        ask(&mut serial, b"?");
        assert_eq!(status(&mut serial).fuel, [0; CARS], "no pit lane adapter");
        cu.set_mode(5);
        cu.pass(1);
        ask(&mut serial, b"?");
        assert_eq!(status(&mut serial).fuel[0], 14);
        cu.enter_pit(1);
        cu.refuel(1, 1);
        let refuelling = status(&mut serial);
        assert!(refuelling.in_pit(1));
        assert_eq!(refuelling.fuel[0], 15);
        cu.leave_pit(1);
        assert!(!status(&mut serial).in_pit(1));
        // An empty car's laps do not count.
        cu.state().fuel[0] = 0;
        cu.pass(1);
        assert!(cu.state().passes.is_empty());
        // The reset fills the tanks and clears the pit lane.
        cu.enter_pit(2);
        ask(&mut serial, b"=101");
        let reset = status(&mut serial);
        assert_eq!(reset.fuel[0], 15);
        assert_eq!(reset.pit, 0);
    }

    #[test]
    fn data_words_hold_back_the_start_key() {
        let cu = FakeCu::new(Settings {
            program_time: Duration::from_millis(40),
            ..Settings::default()
        });
        let mut serial = cu.serial();
        ask(&mut serial, b"J60910");
        ask(&mut serial, b"T22");
        assert_eq!(cu.start(), 0);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(cu.start(), 1);
        assert_eq!(cu.state().programmed, [Program::new(6, 0, 9, 1).unwrap()]);
    }

    #[test]
    fn faults_spoil_the_next_answers() {
        let cu = FakeCu::default();
        let mut serial = cu.serial();
        cu.fault([Fault::BadChecksum, Fault::Unknown]);
        let spoiled = ask(&mut serial, b"0");
        assert!(parse(&spoiled[..6]).is_err());
        assert_eq!(ask(&mut serial, b"0"), b"#");
        assert_eq!(ask(&mut serial, b"0"), b"053372$");
        cu.state().standby = true;
        serial.write_all(b"\"0$").unwrap();
        thread::sleep(Duration::from_millis(5));
        assert!(serial.read(&mut [0; 8]).is_err());
        cu.state().gone = true;
        assert_eq!(
            serial.write_all(b"\"0$").unwrap_err().kind(),
            ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn a_late_answer_comes_after_its_time() {
        let cu = FakeCu::default();
        let mut air = cu.air();
        cu.fault([Fault::Late(Duration::from_millis(30))]);
        air.write(b"0").unwrap();
        assert_eq!(air.notification(Duration::from_millis(5)).unwrap(), None);
        assert!(
            air.notification(Duration::from_millis(60))
                .unwrap()
                .is_some()
        );
    }
}
