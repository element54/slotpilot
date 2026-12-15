//! A fake OSRP device for tests: answers commands as a device does, over an
//! in-memory byte stream, and sends events and ticks. Outside this crate it
//! needs the `fake` feature.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc_wiring::Level;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::auth::{Action, Key};
use crate::line::{Kind, Line, strip_checksum};
use crate::message::{field, level_text, parse_level};

mod config;
#[cfg(test)]
mod vectors;

use config::Config;

/// How far the fake clock moves on each read without news, in µs.
const IDLE_STEP_US: u64 = 1_000;
/// How long an event stays unacknowledged before it is sent again, in µs.
const RESEND_AFTER_US: u64 = 1_000_000;
/// Idle reads between two ticks.
const TICK_EVERY: u32 = 5;

/// What the fake device is and does; tests change it at will.
pub struct FakeState {
    pub proto: String,
    pub firmware: String,
    pub board: String,
    pub uid: String,
    pub boot: String,
    pub caps: Vec<String>,
    /// Pin id, label and capabilities as sent in `PINS`.
    pub pins: Vec<(u8, String, String)>,
    /// `INFO`s and `HELLO`s ignored before answering, like a device
    /// starting up.
    pub ignore_hellos: usize,
    /// Another host has a session: `INFO` says `held=1`, a `HELLO` that
    /// begins a session is answered `ERR held`.
    pub held_elsewhere: bool,
    /// How long after the host's last line that counts the session ends
    /// (section 4.1; 60 s).
    pub expire_after: Duration,
    /// The session id kept after a resume (section 4.1).
    kept_session: Option<String>,
    /// The last valid `HELLO` (connection and text) and its answer, to
    /// answer it again when it is sent again.
    last_hello: Option<(u32, String, Vec<String>)>,
    /// The active connection: a valid `HELLO` made it so, and no `BYE`,
    /// break, expiry or later resume elsewhere ended it (section 3).
    active: Option<u32>,
    /// When the host's last line that counts came (section 2), for the
    /// session's expiry.
    last_line: Option<std::time::Instant>,
    /// The same on the device clock, in µs, for the watchdog and the
    /// expiry as [`FakeState::advance_to`] works them out.
    last_line_at: u64,
    /// Commands (by their first word) taken but never answered.
    pub mute: Vec<String>,
    /// Each `SET <key>=<value>` is refused with this code.
    pub refuse_sets: Option<String>,
    /// The name `NAME` gave it, stored.
    pub device_name: String,
    /// Valid `HELLO`s so far.
    pub conn: u32,
    /// The session now, if any.
    pub session: Option<String>,
    /// Sessions begun so far, for their ids.
    pub sessions: u64,
    /// Whether the device is in the safe state.
    pub safe: bool,
    /// Its settings: the words of each `SETTING` line as `SETTINGS` sends
    /// them (add `settings` to `caps` too).
    pub settings: Vec<Vec<String>>,
    /// The last command of the active connection, kept to answer it again
    /// when sent again (section 2): its connection, number, words and the
    /// lines of its answer.
    last_command: Option<(u32, u32, Vec<String>, Vec<u8>)>,
    /// Changes collected between `SET BEGIN` and `SET END`, and the code
    /// of the first line refused meanwhile.
    collecting_set: Option<Vec<(String, String)>>,
    spoiled_set: Option<String>,
    /// `RESTART` was answered: the device restarts once that is sent.
    restarting: bool,
    /// Its key, if set (section 7.2).
    pub key: Option<Key>,
    /// Whether the connections are serial links, where `KEY` is taken.
    pub serial: bool,
    /// The nonce given last and when, in real time and on the device clock.
    nonce: Option<(Vec<u8>, Instant, u64)>,
    /// The nonce the command being handled took because it carries a
    /// proof, whatever command it is (section 7.1).
    proof_nonce: Option<(Vec<u8>, Instant, u64)>,
    /// The nonce the next `AUTH hmac` gives instead of a random one.
    pub next_nonce: Option<Vec<u8>>,
    /// `AUTH` is busy until then, after a wrong proof.
    busy_until: Option<(Instant, u64)>,
    /// Images up to this size are taken (`CAP update max=`; add `update` to
    /// `caps` too) in blocks of `update_chunk`.
    pub update_max: usize,
    pub update_chunk: usize,
    /// The update under way.
    update: Option<FakeUpdate>,
    /// The most `CFG LINK`s one configuration takes (section 4.3: at least
    /// 64); one more is `ERR too_long`.
    pub max_links: usize,
    /// How long `UPDATE END` and `APPLY` take, as hashing on a device does;
    /// the same command again meanwhile is dropped.
    pub update_work: Duration,
    /// An answer worked on: the command's number, when it is due, and its
    /// fields after `OK`, or `None` for `ERR update_failed`.
    working: Option<(u32, Instant, Option<Vec<String>>)>,
    /// The firmware after `UPDATE APPLY`, once it restarts.
    applied: Option<String>,
    /// Restarts into the bootloader so far.
    pub bootloaders: usize,
    /// `UPDATE END` finds the image broken.
    pub fail_end: bool,
    /// `UPDATE APPLY` finds the image broken.
    pub fail_apply: bool,
    /// `UPDATE APPLY` is carried out but its answer lost.
    pub lose_apply_answer: bool,
    /// The next `KEY set` is carried out but its answer lost, and the
    /// device falls silent, as when a cable is pulled.
    pub lose_key_answer: bool,
    /// Blocks are answered one per read, so several wait at once.
    pub delay_data: bool,
    /// So many updates are cut at their second block, as when a cable is
    /// pulled in the middle; counted down.
    pub cut_updates: u32,
    data_answers: VecDeque<u32>,
    /// The most blocks that waited for their answer at once.
    pub most_data_waiting: usize,
    /// Images the fake took after APPLY, to restart with (a firmware that
    /// fails to start rolls back: `applied` is not taken).
    pub roll_back: bool,
    /// The firmware an image applied reports, whatever `UPDATE BEGIN`
    /// said its version is.
    pub image_firmware: Option<String>,
    /// The firmware before an image the device runs on trial.
    on_trial_from: Option<String>,
    /// The fake's rule to keep a firmware on trial: once a session went
    /// on this long without a break (`None`: it never keeps one, as a
    /// device breaking the rule of section 8).
    pub keep_after: Option<Duration>,
    /// Since when a session holds the firmware on trial.
    trial_held_since: Option<Instant>,
    /// No answers, ticks or events at all, like an unplugged device.
    pub silent: bool,
    /// Device clock in µs.
    pub now: u64,
    /// The configuration in force: its lines and id.
    pub cfg: Option<(Vec<String>, String)>,
    /// Whether the last configuration was saved.
    pub saved: bool,
    /// Configured inputs and their levels now.
    pub inputs: BTreeMap<u8, Level>,
    /// The level every pin reads now, configured or not; `H` if not set.
    levels: BTreeMap<u8, Level>,
    /// The debounce time of each configured input, in µs.
    debounce: BTreeMap<u8, u64>,
    /// Changes of inputs under way, not reported yet: the time of their
    /// first and their last edge (section 4.4).
    settling: BTreeMap<u8, (u64, u64)>,
    /// Configured outputs and their levels now.
    pub outputs: BTreeMap<u8, Level>,
    /// Every `OUT` received, in order.
    pub outs: Vec<Vec<(u8, Level)>>,
    /// Links: input, output, when, set, latch.
    pub links: Vec<(u8, u8, Level, Level, bool)>,
    /// Whether each link of `links` holds its output.
    holding: Vec<bool>,
    /// The wanted level of each configured output (section 4.5).
    wanted: BTreeMap<u8, Level>,
    /// Outputs held by a link, with their wanted level.
    pub held: BTreeMap<u8, Level>,
    /// Every line the host sent, as text without checksum.
    pub received: Vec<String>,
    /// Every `PING` and `TIME` answered: when, and the time answered.
    pub clock_answers: Vec<(Instant, u64)>,
    /// Every event: its number and words.
    pub events: Vec<(u32, Vec<String>)>,
    /// The highest event acknowledged.
    pub acked: u32,
    /// How many events the buffer holds (section 4.4).
    pub buffer: usize,
    /// Events dropped for a full buffer and not yet reported by `LOST`.
    dropped: u32,
    /// The highest event sent so far.
    highest_sent: u32,
    /// When the second before sending events again began (section 4.4).
    resend_since: u64,
    /// Event lines not to send (counted down), to make a gap.
    pub skip_events: usize,
    /// Event lines to send with a wrong checksum (counted down).
    pub corrupt_events: usize,
    /// Event lines to send without a checksum (counted down).
    pub unsigned_events: usize,
    /// Events up to this number are gone from the buffer, as after it
    /// overflowed: `START` from one of them answers `lost=`.
    pub forgotten: u32,
    /// Connections to refuse (counted down), like a device not reachable
    /// yet after a break.
    pub refuse_connections: usize,
    /// Numbers the connections.
    next_connection: u32,
    /// The connections open, oldest first: at least two at once, as TCP
    /// takes them (section 3); a stream of one not open any more is broken.
    open: Vec<u32>,
    /// Connections that have sent a line with a checksum: lines without one
    /// are dropped there, but for `INFO` and `HELLO` (section 2).
    signing: Vec<u32>,
    /// Connections that are serial links: the device never closes them, it
    /// only makes them not active (section 3).
    serial_links: Vec<u32>,
    /// Connections over TCP, where secrets are refused (section 7.3).
    pub(crate) tcp_links: Vec<u32>,
    /// The connection whose line is being handled, or which is read.
    current: u32,
    /// Per open connection: bytes received not yet a whole line, and bytes
    /// to send.
    buffers: BTreeMap<u32, (Vec<u8>, VecDeque<u8>)>,
    /// Whether events are sent (after `START`).
    started: bool,
    /// The next event to send.
    cursor: u32,
    /// The configuration collected since `CFG BEGIN`, and the code of the
    /// first line refused meanwhile.
    collecting: Option<Config>,
    spoiled: Option<&'static str>,
    idle_reads: u32,
}

impl FakeState {
    /// Breaks the connection, as a pulled cable or lost network does: the
    /// stream fails, the device ends the session and keeps its events.
    pub fn cut(&mut self) {
        self.open.clear();
        self.buffers.clear();
        self.active = None;
        self.started = false;
        self.begin_afresh();
        // A break begins the time to keep a firmware on trial again.
        self.trial_held_since = None;
    }

    /// Whether the firmware running is on trial (section 8).
    pub fn on_trial(&self) -> bool {
        self.on_trial_from.is_some()
    }

    /// The device keeps the firmware on trial now, as its rule would.
    pub fn keep(&mut self) {
        self.on_trial_from = None;
        self.trial_held_since = None;
    }

    /// `trial` as `HELLO` and `INFO` report it, for a device that can be
    /// updated.
    fn trial_field(&self) -> Option<String> {
        self.caps
            .iter()
            .any(|cap| cap.starts_with("update"))
            .then(|| format!("trial={}", u8::from(self.on_trial())))
    }

    /// Ends one connection, as the device does when a resume on another
    /// one is accepted.
    fn close(&mut self, connection: u32) {
        self.open.retain(|&open| open != connection);
        self.buffers.remove(&connection);
        if self.active == Some(connection) {
            self.active = None;
            self.started = false;
            self.begin_afresh();
        }
    }

    /// Drops what the active connection collected and the nonce, as a
    /// valid `HELLO`, the end of the connection and the end of the
    /// session do (sections 4.1, 4.3, 4.8, 7.1).
    fn begin_afresh(&mut self) {
        self.collecting = None;
        self.spoiled = None;
        self.collecting_set = None;
        self.spoiled_set = None;
        self.nonce = None;
        self.last_command = None;
    }

    /// The bytes to send on the connection being handled.
    fn sending(&mut self) -> &mut VecDeque<u8> {
        &mut self.buffers.entry(self.current).or_default().1
    }

    /// The watchdog strikes now: every output goes to its safe level, and
    /// the event `SAFE` is queued.
    pub fn go_safe(&mut self) {
        self.now += 100;
        self.enter_safe("watchdog", true);
    }

    /// Enters the safe state; reports it if it was not in it, or always
    /// with `report_anyway`. Every output's wanted level becomes its safe
    /// level (section 4.6).
    fn enter_safe(&mut self, reason: &str, report_anyway: bool) {
        let was = self.safe;
        self.safe = true;
        if (!was || report_anyway) && !self.outputs.is_empty() {
            let at = self.now;
            self.push_event(vec!["SAFE".into(), at.to_string(), reason.into()]);
        }
        for output in self.config().outputs {
            self.wanted.insert(output.pin, output.safe);
        }
        self.drive();
    }

    /// The configuration in force.
    fn config(&self) -> Config {
        self.cfg
            .as_ref()
            .map(|(lines, _)| Config::from_lines(lines))
            .unwrap_or_default()
    }

    /// Whether a link holds the output.
    fn is_held(&self, output: u8) -> bool {
        self.links
            .iter()
            .zip(&self.holding)
            .any(|(link, holding)| link.1 == output && *holding)
    }

    /// Puts every configured output at its level: its safe level while a
    /// link holds it, else its wanted level (section 4.5).
    fn drive(&mut self) {
        self.held.clear();
        self.outputs.clear();
        for output in self.config().outputs {
            let wanted = self.wanted.get(&output.pin).copied().unwrap_or(output.init);
            if self.is_held(output.pin) {
                self.held.insert(output.pin, wanted);
                self.outputs.insert(output.pin, output.safe);
            } else {
                self.outputs.insert(output.pin, wanted);
            }
        }
    }

    /// The input `pin` changes to `level` now; queued as an event.
    pub fn set_input(&mut self, pin: u8, level: Level) {
        self.now += 100;
        self.input_changed(pin, level);
    }

    /// The pin reads `level` from now on, as an edge at the clock's time;
    /// a configured input reports the change once it is debounced (section
    /// 4.4), unlike [`FakeState::set_input`].
    pub fn edge(&mut self, pin: u8, level: Level) {
        if self.levels.get(&pin).copied().unwrap_or(Level::High) == level {
            return;
        }
        self.levels.insert(pin, level);
        if !self.inputs.contains_key(&pin) {
            return;
        }
        let debounce = self.debounce.get(&pin).copied().unwrap_or(0);
        let now = self.now;
        // An edge within the debounce time of the one before belongs to
        // the same change.
        match self.settling.get_mut(&pin) {
            Some((_, last)) if now - *last < debounce => *last = now,
            _ => {
                self.settling.insert(pin, (now, now));
            }
        }
        self.advance_to(now);
    }

    /// The device clock moves on to `at` (never back), and changes of
    /// inputs settled by then are reported, each at the time it settled.
    pub fn advance_to(&mut self, at: u64) {
        let at = at.max(self.now);
        loop {
            let due = self
                .settling
                .iter()
                .map(|(&pin, &(first, last))| {
                    (
                        last + self.debounce.get(&pin).copied().unwrap_or(0),
                        pin,
                        first,
                    )
                })
                .filter(|&(due, ..)| due <= at)
                .min();
            if let Some(strike) = self.watchdog_due()
                && strike <= at
                && due.is_none_or(|(due, ..)| strike <= due)
            {
                self.now = strike;
                self.enter_safe("watchdog", false);
                continue;
            }
            let Some((due, pin, first)) = due else { break };
            self.settling.remove(&pin);
            let level = self.levels.get(&pin).copied().unwrap_or(Level::High);
            // Back at the level reported: no change.
            if self.inputs.get(&pin) != Some(&level) {
                self.now = due;
                self.input_changed_at(pin, level, first);
            }
        }
        // The session expires after its last line that counts, after the
        // watchdog has struck.
        let expiry = self.last_line_at + self.expire_after.as_micros() as u64;
        if self.session.is_some() && !self.held_elsewhere && expiry <= at {
            self.now = expiry;
            self.end_session();
        }
        self.now = at;
    }

    /// When the watchdog strikes, if it runs: after the configuration's
    /// `WATCHDOG` time (2 s by default) without a line that counts, while
    /// outputs are configured and not safe (section 4.6).
    fn watchdog_due(&self) -> Option<u64> {
        if self.safe || self.outputs.is_empty() {
            return None;
        }
        let ms = self
            .cfg
            .as_ref()
            .and_then(|(lines, _)| {
                lines
                    .iter()
                    .find_map(|line| line.strip_prefix("WATCHDOG "))
                    .and_then(|ms| ms.parse::<u64>().ok())
            })
            .unwrap_or(2_000);
        Some(self.last_line_at + ms * 1_000)
    }

    fn input_changed(&mut self, pin: u8, level: Level) {
        self.input_changed_at(pin, level, self.now);
    }

    /// The input reports `level`, which it changed to at `at`; its links
    /// act now, in their order.
    fn input_changed_at(&mut self, pin: u8, level: Level, at: u64) {
        self.levels.insert(pin, level);
        self.inputs.insert(pin, level);
        self.push_event(vec![
            "IN".into(),
            pin.to_string(),
            level_text(level).into(),
            at.to_string(),
        ]);
        for index in 0..self.links.len() {
            let (input, output, when, _, latch) = self.links[index];
            if input != pin {
                continue;
            }
            let was = self.is_held(output);
            if level == when {
                self.holding[index] = true;
            } else if !latch {
                self.holding[index] = false;
            }
            let is = self.is_held(output);
            if was != is {
                self.drive();
                self.link_event(output, is);
            }
        }
    }

    fn link_event(&mut self, output: u8, held: bool) {
        let at = self.now;
        self.push_event(vec![
            "LINK".into(),
            output.to_string(),
            if held { "held" } else { "released" }.into(),
            at.to_string(),
        ]);
    }

    /// Buffers any event, or drops and counts it when the buffer is full:
    /// its last place is kept for `SAFE`, and `LOST` for those dropped
    /// comes first once there is room (section 4.4).
    pub fn push_event(&mut self, words: Vec<String>) {
        if words.first().is_some_and(|word| word == "SAFE") {
            if self.buffered() < self.buffer {
                self.number_event(words);
            } else {
                self.dropped += 1;
            }
            return;
        }
        self.buffer_lost();
        if self.dropped == 0 && self.buffered() + 1 < self.buffer {
            self.number_event(words);
        } else {
            self.dropped += 1;
        }
    }

    /// The last event number given.
    pub fn last(&self) -> u32 {
        self.events.len() as u32
    }

    /// Lines received whose words start with `prefix`.
    pub fn received_starting(&self, prefix: &str) -> Vec<String> {
        self.received
            .iter()
            .filter(|line| words_of(line).starts_with(prefix))
            .cloned()
            .collect()
    }

    fn send(&mut self, line: Line) {
        let text = line.encode();
        let sending = self.sending();
        sending.extend(text.as_bytes());
        sending.push_back(b'\n');
    }

    fn reply(&mut self, id: u32, words: Vec<String>) {
        self.send(Line::new(Kind::Response, Some(id), words));
    }

    fn ok(&mut self, id: u32, fields: &[String]) {
        let mut words = vec!["OK".to_owned()];
        words.extend_from_slice(fields);
        self.reply(id, words);
    }

    fn err(&mut self, id: u32, code: &str) {
        self.reply(id, vec!["ERR".into(), code.into()]);
    }

    fn handle(&mut self, text: &str) {
        let Ok((line, signed)) = Line::parse_signed(text) else {
            return;
        };
        // From the host only C, A and N lines are valid (section 2); a line
        // of the device's kinds (e.g. echoed) is dropped and counts for
        // nothing.
        if !matches!(line.kind, Kind::Command | Kind::Ack | Kind::Nack) {
            return;
        }
        let first = line.fields.first().map(String::as_str);
        let greeting = line.kind == Kind::Command && matches!(first, Some("INFO" | "HELLO"));
        if !signed && !greeting && self.signing.contains(&self.current) {
            return;
        }
        // Kept without its checksum; `Line::parse` checked it.
        let content = strip_checksum(text).map_or(text, |(content, _)| content);
        self.received.push(content.to_owned());
        if self.silent {
            return;
        }
        self.expire();
        let id = line.number.unwrap_or(0);
        let words = line.fields;
        let on_active = self.active == Some(self.current);
        let word = words.first().map(String::as_str).unwrap_or("");
        // A HELLO sent again: answered again, changing nothing (section 4.1).
        if line.kind == Kind::Command
            && word == "HELLO"
            && on_active
            && let Some((connection, before, answer)) = self.last_hello.clone()
            && connection == self.current
            && before == words.join(" ")
        {
            self.ok(id, &answer);
            return;
        }
        let sessions_before = self.sessions;
        let anywhere = line.kind == Kind::Command
            && matches!(words.first().map(String::as_str), Some("HELLO" | "INFO"));
        // A connection not active gets only HELLO and INFO answered.
        if !on_active && !anywhere {
            return;
        }
        match line.kind {
            Kind::Ack => self.acknowledge(id),
            Kind::Nack => self.nack(id),
            Kind::Command => self.command_or_repeat(id, &words),
            _ => {}
        }
        // Lines that count (section 2): valid lines on the active
        // connection but INFO and a HELLO not answered OK; they keep the
        // session alive, and any but a resume forgets the kept id.
        let hello_ok = word == "HELLO" && self.sessions != sessions_before;
        // A valid HELLO without a checksum takes lines without one again.
        if signed && !self.signing.contains(&self.current) {
            self.signing.push(self.current);
        } else if !signed && hello_ok {
            let current = self.current;
            self.signing.retain(|&connection| connection != current);
        }
        let counts = self.active == Some(self.current)
            && !(line.kind == Kind::Command && word == "INFO")
            && (word != "HELLO" || hello_ok || line.kind != Kind::Command);
        if counts && self.on_trial() && self.session.is_some() {
            let since = *self.trial_held_since.get_or_insert_with(Instant::now);
            if self
                .keep_after
                .is_some_and(|after| since.elapsed() >= after)
            {
                self.keep();
            }
        }
        if counts {
            self.last_line = Some(std::time::Instant::now());
            self.last_line_at = self.now;
            if !hello_ok {
                self.kept_session = None;
                self.last_hello = None;
            }
        }
    }

    /// Whether it offers proofs: with a protected setting or an action
    /// that needs one.
    fn offers_auth(&self) -> bool {
        self.settings
            .iter()
            .any(|setting| setting.iter().any(|w| w == "auth=1"))
            || self
                .caps
                .iter()
                .any(|cap| cap.starts_with("update") || cap == "bootloader")
    }

    /// `AUTH hmac`: a nonce for one proof.
    fn auth(&mut self, id: u32) {
        if self.key.is_none() {
            return self.err(id, "auth_required");
        }
        // Over once a second has passed, in real time or on the device
        // clock, whichever comes first.
        let busy = self
            .busy_until
            .is_some_and(|(until, at)| Instant::now() < until && self.now < at);
        if busy {
            return self.err(id, "busy");
        }
        let nonce = self.next_nonce.take().unwrap_or_else(|| {
            let mut nonce = vec![0u8; crate::auth::NONCE_LEN];
            getrandom::fill(&mut nonce).expect("random");
            nonce
        });
        let text = crate::auth::hex(&nonce);
        self.nonce = Some((nonce, Instant::now(), self.now));
        self.ok(id, &[format!("nonce={text}")]);
    }

    /// Checks the `proof=` of a protected action; uses up the nonce.
    fn check_proof(&mut self, words: &[String], action: &Action) -> Result<(), &'static str> {
        let Some(key) = self.key.clone() else {
            return Err("auth_required");
        };
        let Some(proof) = field(words, "proof") else {
            return Err("auth_required");
        };
        let fresh = self.proof_nonce.take().filter(|(_, at, given)| {
            at.elapsed() < Duration::from_secs(60) && self.now < given + 60_000_000
        });
        let right = fresh.is_some_and(|(nonce, ..)| {
            crate::auth::proof(&key, &nonce, &self.uid, action).eq_ignore_ascii_case(proof)
        });
        if right {
            Ok(())
        } else {
            self.busy_until = Some((
                Instant::now() + Duration::from_secs(1),
                self.now + 1_000_000,
            ));
            Err("auth_failed")
        }
    }

    fn key_command(&mut self, id: u32, words: &[String]) {
        if !self.serial {
            return self.err(id, "insecure_link");
        }
        match words.get(1).map(String::as_str) {
            Some("set") => {
                let Some(new) = words.get(2).and_then(|hex| Key::from_hex(hex)) else {
                    return self.err(id, "bad_args");
                };
                if self.key.is_some()
                    && let Err(code) = self.check_proof(words, &Action::KeySet(new.clone()))
                {
                    return self.err(id, code);
                }
                self.key = Some(new);
                if self.lose_key_answer {
                    // Taken, but the answer is lost.
                    self.lose_key_answer = false;
                    self.silent = true;
                    return;
                }
                self.ok(id, &[]);
            }
            Some("clear") => {
                if let Err(code) = self.check_proof(words, &Action::KeyClear) {
                    return self.err(id, code);
                }
                self.key = None;
                self.ok(id, &[]);
            }
            _ => self.err(id, "bad_args"),
        }
    }

    fn update_command(&mut self, id: u32, words: &[String]) {
        if !self.caps.iter().any(|cap| cap.starts_with("update")) {
            return self.err(id, "unsupported");
        }
        // While END or APPLY checks the image, another UPDATE is busy;
        // other commands are answered as usual (section 8).
        self.finish_work();
        if self.working.is_some() {
            return self.err(id, "busy");
        }
        match words.get(1).map(String::as_str) {
            // Its other slot still holds the firmware before (section 8).
            Some("BEGIN") if self.on_trial() => self.err(id, "busy"),
            Some("BEGIN") => {
                let size = field(words, "size").and_then(|size| size.parse().ok());
                let sha256 = field(words, "sha256").map(str::to_ascii_uppercase);
                let (Some(size), Some(sha256)) = (size, sha256) else {
                    return self.err(id, "bad_args");
                };
                let action = Action::Update {
                    sha256: sha256.clone(),
                };
                if let Err(code) = self.check_proof(words, &action) {
                    return self.err(id, code);
                }
                if size > self.update_max {
                    return self.err(id, "too_long");
                }
                self.update = Some(FakeUpdate {
                    size,
                    sha256,
                    version: field(words, "version").map(str::to_owned),
                    blocks: BTreeMap::new(),
                    sealed: false,
                });
                let chunk = self.update_chunk.to_string();
                self.ok(id, &[format!("chunk={chunk}")]);
            }
            Some("DATA") => {
                let chunk = self.update_chunk;
                let Some(update) = self.update.as_mut().filter(|update| !update.sealed) else {
                    return self.err(id, "not_configured");
                };
                let offset: Option<usize> = words.get(2).and_then(|offset| offset.parse().ok());
                let bytes = words.get(3).and_then(|data| BASE64.decode(data).ok());
                let (Some(offset), Some(bytes)) = (offset, bytes) else {
                    return self.err(id, "bad_args");
                };
                let length = chunk.min(update.size.saturating_sub(offset));
                if !offset.is_multiple_of(chunk) || offset >= update.size || bytes.len() != length {
                    return self.err(id, "bad_args");
                }
                update.blocks.insert(offset, bytes);
                if self.cut_updates > 0 && update.blocks.len() == 2 {
                    self.cut_updates -= 1;
                    self.update = None;
                    self.data_answers.clear();
                    return self.cut();
                }
                if self.delay_data {
                    // Answered later, one at a time, as a slow link would.
                    self.data_answers.push_back(id);
                    self.most_data_waiting = self.most_data_waiting.max(self.data_answers.len());
                } else {
                    self.ok(id, &[]);
                }
            }
            Some("END") => {
                let Some(update) = self.update.as_mut() else {
                    return self.err(id, "not_configured");
                };
                let image: Vec<u8> = update.blocks.values().flatten().copied().collect();
                let whole = image.len() == update.size
                    && crate::auth::sha256_hex(&image) == update.sha256
                    && !self.fail_end;
                if whole {
                    update.sealed = true;
                } else {
                    self.update = None;
                }
                self.work(id, whole.then(Vec::new));
            }
            Some("APPLY") => {
                let Some(update) = self.update.as_ref().filter(|update| update.sealed) else {
                    return self.err(id, "not_configured");
                };
                let image: Vec<u8> = update.blocks.values().flatten().copied().collect();
                if self.fail_apply || crate::auth::sha256_hex(&image) != update.sha256 {
                    self.update = None;
                    return self.err(id, "update_failed");
                }
                self.applied = Some(
                    self.image_firmware
                        .clone()
                        .or_else(|| update.version.clone())
                        .unwrap_or_else(|| "new".into()),
                );
                if self.lose_apply_answer {
                    // It restarts with the image; the answer is lost.
                    self.restarting = true;
                    return;
                }
                self.work(id, Some(Vec::new()));
            }
            _ => self.err(id, "bad_args"),
        }
    }

    /// Answers `id` once the work time has passed: `OK` with `fields`, or
    /// `ERR update_failed` for `None`.
    fn work(&mut self, id: u32, fields: Option<Vec<String>>) {
        self.working = Some((id, Instant::now() + self.update_work, fields));
        self.finish_work();
    }

    /// Sends the answer worked on once it is due.
    fn finish_work(&mut self) {
        let due = self
            .working
            .as_ref()
            .is_some_and(|(_, at, _)| Instant::now() >= *at);
        if !due {
            return;
        }
        let Some((id, _, fields)) = self.working.take() else {
            return;
        };
        match fields {
            Some(fields) => {
                self.ok(id, &fields);
                // After APPLY answered, the device restarts.
                if self.applied.is_some() {
                    self.restarting = true;
                }
            }
            None => self.err(id, "update_failed"),
        }
    }

    /// Whether a session exists (section 4.1): another host's, or one
    /// begun here that has not ended or expired.
    fn held(&self) -> bool {
        self.held_elsewhere || self.session.is_some()
    }

    /// Ends the session if the host's last line that counts is
    /// `expire_after` ago: the device makes itself safe as on `BYE`, and
    /// the session cannot be resumed (section 4.1).
    fn expire(&mut self) {
        let due = self
            .last_line
            .is_some_and(|at| at.elapsed() >= self.expire_after);
        if self.session.is_some() && due {
            self.end_session();
            if !self.safe {
                self.enter_safe("watchdog", false);
            }
        }
    }

    /// The session expires now, as 60 s after the host's last line that
    /// counts (section 4.1), e.g. after a cable was pulled for long.
    pub fn expire_now(&mut self) {
        if self.session.is_some() {
            self.end_session();
            if !self.safe {
                self.enter_safe("watchdog", false);
            }
        }
    }

    /// The session is over: nobody holds the device.
    fn end_session(&mut self) {
        self.trial_held_since = None;
        self.session = None;
        self.kept_session = None;
        self.last_hello = None;
        self.active = None;
        self.started = false;
        self.begin_afresh();
    }

    /// Carries out a command, or answers one sent again with the number
    /// of the last as before: with the same lines, or made afresh for a
    /// command that changes nothing (section 2). `HELLO` is never kept.
    fn command_or_repeat(&mut self, id: u32, words: &[String]) {
        let current = self.current;
        let word = words.first().map(String::as_str).unwrap_or("");
        if word != "HELLO"
            && let Some((connection, number, last, lines)) = self.last_command.clone()
            && connection == current
            && number == id
        {
            if matches!(
                last.first().map(String::as_str),
                Some("INFO" | "CAPS" | "PINS" | "IO" | "SETTINGS" | "PING" | "TIME")
            ) {
                self.command(id, &last);
            } else {
                self.sending().extend(lines);
            }
            return;
        }
        let before = self.sending().len();
        self.command(id, words);
        if word == "HELLO" || self.current != current {
            return;
        }
        let Some((_, sending)) = self.buffers.get(&current) else {
            return;
        };
        if sending.len() > before {
            let lines = sending.range(before..).copied().collect();
            self.last_command = Some((current, id, words.to_vec(), lines));
        }
    }

    fn command(&mut self, id: u32, words: &[String]) {
        let word = |n: usize| words.get(n).map(String::as_str).unwrap_or("");
        if self.mute.iter().any(|muted| muted == word(0)) {
            return;
        }
        // While it works on a command, the same command again is dropped.
        if self
            .working
            .as_ref()
            .is_some_and(|(working, ..)| *working == id)
        {
            return;
        }
        // A proof uses up the nonce, whatever the command (section 7.1).
        self.proof_nonce = None;
        if words.iter().skip(1).any(|word| word.starts_with("proof=")) {
            self.proof_nonce = self.nonce.take();
        }
        match word(0) {
            "AUTH" => self.auth(id),
            "KEY" => self.key_command(id, words),
            "BOOTLOADER" => {
                if !self.caps.iter().any(|cap| cap == "bootloader") {
                    return self.err(id, "unsupported");
                }
                if let Err(code) = self.check_proof(words, &Action::Bootloader) {
                    return self.err(id, code);
                }
                self.ok(id, &[]);
                self.bootloaders += 1;
                self.restarting = true;
            }
            "UPDATE" => self.update_command(id, words),
            "INFO" | "HELLO" if self.ignore_hellos > 0 => self.ignore_hellos -= 1,
            "INFO" => {
                let fields = vec![
                    format!("proto={}", self.proto),
                    format!("fw={}", self.firmware),
                    format!("board={}", self.board),
                    format!("uid={}", self.uid),
                    format!("name={}", self.device_name),
                    format!("boot={}", self.boot),
                    format!("conn={}", self.conn),
                    format!("safe={}", u8::from(self.safe)),
                    format!("held={}", u8::from(self.held())),
                ];
                let mut fields = fields;
                fields.extend(self.trial_field());
                self.ok(id, &fields);
            }
            "HELLO" => {
                // The major version the host speaks (section 4.1).
                match words
                    .get(1)
                    .and_then(|major| crate::message::number::<u16>(major))
                {
                    None => return self.err(id, "bad_args"),
                    Some(major) if u32::from(major) != crate::message::MAJOR => {
                        let proto = format!("proto={}", self.proto);
                        return self.reply(id, vec!["ERR".into(), "unsupported".into(), proto]);
                    }
                    Some(_) => {}
                }
                // `resume=` once, as 16 hex digits in either case.
                let resumes: Vec<&str> = words[2..]
                    .iter()
                    .filter_map(|word| word.strip_prefix("resume="))
                    .collect();
                let well_formed =
                    |id: &&str| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit());
                let malformed = words[2..].iter().any(|word| !word.contains('='));
                if resumes.len() > 1 || !resumes.iter().all(well_formed) || malformed {
                    return self.err(id, "bad_args");
                }
                let resume = resumes.first().map(|id| id.to_ascii_uppercase());
                match &resume {
                    // Its own session, or the one it kept after a resume.
                    Some(resume)
                        if self.session.as_deref() == Some(resume.as_str())
                            && !self.held_elsewhere =>
                    {
                        self.kept_session = Some(resume.clone());
                    }
                    Some(resume)
                        if self.kept_session.as_deref() == Some(resume.as_str())
                            && !self.held_elsewhere => {}
                    Some(_) => return self.err(id, "no_session"),
                    // One session at a time (section 4.1).
                    None if self.held() => return self.err(id, "held"),
                    None => {}
                }
                self.conn += 1;
                self.sessions += 1;
                // Of two resumes the last accepted holds the session.
                if let Some(before) = self.active
                    && before != self.current
                {
                    if self.serial_links.contains(&before) {
                        self.started = false;
                    } else {
                        self.close(before);
                    }
                }
                self.active = Some(self.current);
                self.session = Some(format!("{:016X}", 0x5E55_0000_0000_0000 + self.sessions));
                if resume.is_none() {
                    self.kept_session = None;
                }
                self.started = false;
                let cfg = self
                    .cfg
                    .as_ref()
                    .map_or("none".to_owned(), |(_, id)| id.clone());
                let fields = vec![
                    format!("proto={}", self.proto),
                    format!("fw={}", self.firmware),
                    format!("board={}", self.board),
                    format!("uid={}", self.uid),
                    format!("name={}", self.device_name),
                    format!("boot={}", self.boot),
                    format!("cfg={cfg}"),
                    format!("last={}", self.last()),
                    format!("conn={}", self.conn),
                    format!("session={}", self.session.clone().unwrap_or_default()),
                    format!("safe={}", u8::from(self.safe)),
                ];
                let mut fields = fields;
                fields.extend(self.trial_field());
                if self.offers_auth() {
                    fields.push("auth=hmac".into());
                }
                // A valid HELLO drops the nonce, what was collected and an
                // update under way.
                self.begin_afresh();
                self.update = None;
                self.last_hello = Some((self.current, words.join(" "), fields.clone()));
                self.ok(id, &fields);
            }
            "CAPS" => {
                for cap in self.caps.clone() {
                    let mut words = vec!["CAP".to_owned()];
                    words.extend(cap.split(' ').map(str::to_owned));
                    self.reply(id, words);
                }
                self.ok(id, &[]);
            }
            "PINS" => {
                for (pin, label, caps) in self.pins.clone() {
                    self.reply(id, vec!["PIN".into(), pin.to_string(), label, caps]);
                }
                self.ok(id, &[]);
            }
            "CFG" => self.configure(id, &words[1..]),
            "START" => self.start(id, words),
            "OUT" => self.out(id, words),
            "IO" => {
                // Every configured pin by ascending number (section 4.5).
                let mut levels: Vec<(u8, Level)> = self
                    .inputs
                    .iter()
                    .chain(&self.outputs)
                    .map(|(&pin, &level)| (pin, level))
                    .collect();
                levels.sort_by_key(|&(pin, _)| pin);
                for (pin, level) in levels {
                    let words = vec!["LEVEL".into(), pin.to_string(), level_text(level).into()];
                    self.reply(id, words);
                }
                self.ok(id, &[]);
            }
            "PING" | "TIME" => {
                self.clock_answers.push((Instant::now(), self.now));
                let now = self.now.to_string();
                self.ok(id, &[now]);
            }
            "RELEASE" => self.release_outputs(id, words),
            "SETTINGS" => {
                let wanted = words.get(1);
                if let Some(key) = wanted
                    && !self.settings.iter().any(|s| s.get(1) == Some(key))
                {
                    return self.err(id, "no_such_setting");
                }
                for setting in self.settings.clone() {
                    if wanted.is_none_or(|key| setting.get(1) == Some(key)) {
                        self.reply(id, setting);
                    }
                }
                self.ok(id, &[]);
            }
            "SET" => self.set(id, &words[1..]),
            "RESTART" => {
                self.ok(id, &[]);
                self.restarting = true;
            }
            "NAME" => match words.get(1) {
                // Names are stored, so they need the capability persist.
                _ if !self.caps.iter().any(|cap| cap == "persist") => self.err(id, "unsupported"),
                None => self.err(id, "bad_args"),
                Some(name) if name.len() > 32 => self.err(id, "too_long"),
                Some(name) => {
                    self.device_name = name.clone();
                    self.ok(id, &[]);
                }
            },
            "BYE" => {
                self.enter_safe("bye", false);
                self.end_session();
                self.ok(id, &[]);
            }
            _ => self.err(id, "unknown_command"),
        }
    }

    fn set(&mut self, id: u32, words: &[String]) {
        match words.first().map(String::as_str) {
            Some("BEGIN") => {
                self.collecting_set = Some(Vec::new());
                self.spoiled_set = None;
                self.ok(id, &[]);
            }
            Some("END") => {
                let spoiled = self.spoiled_set.take();
                let Some(changes) = self.collecting_set.take() else {
                    return self.err(id, "not_configured");
                };
                // A refused line's code comes first (section 4.8).
                if let Some(code) = spoiled {
                    return self.err(id, &code);
                }
                let protected = changes.iter().any(|(key, _)| {
                    self.settings
                        .iter()
                        .any(|s| s[1] == *key && s.iter().any(|w| w == "auth=1"))
                });
                if protected
                    && let Err(code) = self.check_proof(words, &Action::Set(changes.clone()))
                {
                    return self.err(id, code);
                }
                self.apply_settings(&changes);
                // While any setting waits for a restart (section 4.8).
                let pending = self
                    .settings
                    .iter()
                    .any(|setting| setting.iter().any(|w| w == "pending=1"));
                let fields = if pending {
                    vec!["restart=1".to_owned()]
                } else {
                    Vec::new()
                };
                self.ok(id, &fields);
            }
            Some(change) => {
                if self.collecting_set.is_none() {
                    return self.err(id, "not_configured");
                }
                match self.take_change(change) {
                    Ok(change) => {
                        let changes = self.collecting_set.as_mut().expect("collecting");
                        // A later change of the same key replaces an earlier one.
                        changes.retain(|(key, _)| *key != change.0);
                        changes.push(change);
                        self.ok(id, &[]);
                    }
                    Err(code) => {
                        self.spoiled_set.get_or_insert_with(|| code.clone());
                        self.err(id, &code);
                    }
                }
            }
            None => self.err(id, "bad_args"),
        }
    }

    /// Checks `SET <key>=<value>` alone (section 4.8): the change with its
    /// value as the setting keeps it, or the first code that applies.
    fn take_change(&self, change: &str) -> Result<(String, String), String> {
        if let Some(code) = &self.refuse_sets {
            return Err(code.clone());
        }
        let (key, value) = match change.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (change, None),
        };
        let Some(setting) = self.settings.iter().find(|s| s[1] == key) else {
            return Err("no_such_setting".into());
        };
        if setting[2] == "secret" && self.tcp_links.contains(&self.current) {
            return Err("insecure_link".into());
        }
        // Protected settings need a key to prove with.
        if setting.iter().any(|w| w == "auth=1") && self.key.is_none() {
            return Err("auth_required".into());
        }
        let value = setting_value(setting, value.ok_or("bad_args")?)?;
        Ok((key.to_owned(), value))
    }

    /// Sets settings to the values given, as `SET` takes them; says which
    /// keys changed, in the order `SETTINGS` lists them.
    fn apply_settings(&mut self, changes: &[(String, String)]) -> Vec<String> {
        let mut changed = Vec::new();
        for setting in &mut self.settings {
            // A later change of the same key replaces an earlier one.
            let Some((_, value)) = changes.iter().rfind(|(key, _)| setting[1] == *key) else {
                continue;
            };
            let Ok(value) = setting_value(setting, value) else {
                continue;
            };
            let value = &value;
            let before = setting.clone();
            let secret = setting[2] == "secret";
            let wants_restart = setting.iter().any(|w| w == "restart=1");
            for word in setting.iter_mut() {
                if secret && word.starts_with("empty=") {
                    *word = format!("empty={}", u8::from(value.is_empty()));
                } else if !secret && word.starts_with("value=") {
                    *word = format!("value={value}");
                }
            }
            // A secret always changes; any other only to another value.
            let change = secret || *setting != before;
            if wants_restart && !setting.iter().any(|w| w == "pending=1") {
                let at = setting
                    .iter()
                    .position(|w| w.starts_with("group=") || w.starts_with("label="))
                    .unwrap_or(setting.len());
                setting.insert(at, "pending=1".into());
            }
            if change {
                changed.push(setting[1].clone());
            }
        }
        changed
    }

    /// Settings change at the device itself, e.g. by a button: each one
    /// changed is reported by the event `SETTING`.
    pub fn change_settings(&mut self, changes: &[(String, String)]) {
        let changed = self.apply_settings(changes);
        for key in changed {
            let at = self.now;
            self.push_event(vec!["SETTING".into(), key, at.to_string()]);
        }
    }

    /// The firmware crashes: the device restarts, and with an image on
    /// trial goes back to the firmware before it.
    pub fn crash(&mut self) {
        if let Some(firmware) = self.on_trial_from.take() {
            self.firmware = firmware;
        }
        self.restart();
    }

    /// The device restarts as after power-up: a new boot, an empty buffer,
    /// no session; settings waiting for it take effect.
    fn restart(&mut self) {
        self.restarting = false;
        if let Some(firmware) = self.applied.take()
            && !self.roll_back
        {
            self.on_trial_from = Some(std::mem::replace(&mut self.firmware, firmware));
        }
        self.nonce = None;
        self.busy_until = None;
        self.update = None;
        self.working = None;
        self.trial_held_since = None;
        self.boot = format!("{}1", self.boot);
        self.events.clear();
        self.acked = 0;
        self.dropped = 0;
        self.highest_sent = 0;
        self.cursor = 1;
        self.forgotten = 0;
        self.session = None;
        self.conn = 0;
        self.kept_session = None;
        self.last_hello = None;
        self.safe = true;
        for setting in &mut self.settings {
            setting.retain(|w| w != "pending=1");
        }
        self.cut();
        self.settling.clear();
        self.inputs.clear();
        // Only a configuration saved survives; it comes into force at
        // power-up, in the safe state (sections 4.3 and 4.6), after the
        // event that says so.
        let saved = self.saved.then(|| self.config());
        self.cfg = None;
        self.links.clear();
        self.holding.clear();
        self.wanted.clear();
        self.held.clear();
        self.outputs.clear();
        if let Some(config) = saved {
            if !config.outputs.is_empty() {
                let at = self.now;
                self.push_event(vec!["SAFE".into(), at.to_string(), "power".into()]);
            }
            self.apply_configuration(&config);
        }
    }

    /// Puts `config` in force (sections 4.3 and 4.5): an input whose line
    /// stays the same keeps its reported level and a change under way,
    /// any other reads the pin; an output kept with the same safe level
    /// keeps its wanted level, any other starts at `init`, or at its safe
    /// level in the safe state; an unchanged link keeps its state, any
    /// other holds if its input reads `when`. Outputs no longer held are
    /// released by ascending output, then outputs held now are held in
    /// the order of the links.
    fn apply_configuration(&mut self, config: &Config) {
        let old = self.config();
        let same_input =
            |pin: u8| config.input(pin).is_some() && config.input(pin) == old.input(pin);
        let kept_output = |pin: u8| {
            config
                .output(pin)
                .zip(old.output(pin))
                .is_some_and(|(new, before)| new.safe == before.safe)
        };
        let held_before: Vec<u8> = self.held.keys().copied().collect();
        let before = std::mem::take(&mut self.inputs);
        self.settling.retain(|pin, _| same_input(*pin));
        self.debounce.clear();
        for input in &config.inputs {
            self.debounce.insert(input.pin, input.debounce);
            let level = before
                .get(&input.pin)
                .filter(|_| same_input(input.pin))
                .or(self.levels.get(&input.pin))
                .copied()
                .unwrap_or(Level::High);
            self.inputs.insert(input.pin, level);
        }
        let mut wanted = BTreeMap::new();
        for output in &config.outputs {
            let level = match self.wanted.get(&output.pin) {
                Some(&level) if kept_output(output.pin) => level,
                _ if self.safe => output.safe,
                _ => output.init,
            };
            wanted.insert(output.pin, level);
        }
        let mut holding = Vec::new();
        for link in &config.links {
            let unchanged = self
                .links
                .iter()
                .zip(&self.holding)
                .find(|((i, o, w, s, l), _)| {
                    (*i, *o, *w, *s, *l)
                        == (link.input, link.output, link.when, link.set, link.latch)
                });
            let keeps = unchanged.is_some() && same_input(link.input) && kept_output(link.output);
            holding.push(match unchanged {
                Some((_, &held)) if keeps => held,
                _ => self.inputs.get(&link.input) == Some(&link.when),
            });
        }
        self.wanted = wanted;
        self.links = config
            .links
            .iter()
            .map(|link| (link.input, link.output, link.when, link.set, link.latch))
            .collect();
        self.holding = holding;
        self.cfg = Some((config.canonical(), config.id()));
        self.drive();
        for &output in &held_before {
            if !self.held.contains_key(&output) {
                self.link_event(output, false);
            }
        }
        let mut held = Vec::new();
        for (_, output, ..) in self.links.clone() {
            if self.held.contains_key(&output)
                && !held_before.contains(&output)
                && !held.contains(&output)
            {
                held.push(output);
                self.link_event(output, true);
            }
        }
    }

    fn configure(&mut self, id: u32, words: &[String]) {
        match words.first().map(String::as_str) {
            Some("BEGIN") => {
                self.collecting = Some(Config::default());
                self.spoiled = None;
                self.ok(id, &[]);
            }
            Some("END") => {
                let mut malformed = false;
                let mut save = false;
                for word in &words[1..] {
                    match word.split_once('=') {
                        None => malformed = true,
                        Some(("save", value)) => {
                            malformed |= value != "0" && value != "1";
                            save = value == "1";
                        }
                        Some(_) => {}
                    }
                }
                let collected = self.collecting.take();
                let spoiled = self.spoiled.take();
                if save && !self.caps.iter().any(|cap| cap == "persist") {
                    return self.err(id, "unsupported");
                }
                let Some(config) = collected else {
                    return self.err(id, "not_configured");
                };
                if let Some(code) = spoiled {
                    return self.err(id, code);
                }
                if malformed {
                    return self.err(id, "bad_args");
                }
                if let Err(code) = config.check() {
                    return self.err(id, code);
                }
                self.apply_configuration(&config);
                self.saved = save;
                self.ok(id, &[format!("cfg={}", config.id())]);
            }
            Some("CLEAR") => {
                self.collecting = None;
                self.spoiled = None;
                self.apply_configuration(&Config::default());
                self.cfg = None;
                self.saved = false;
                self.ok(id, &[]);
            }
            Some("IN" | "OUT" | "LINK" | "WATCHDOG") => {
                let pins = self.pins.clone();
                let Some(collecting) = self.collecting.as_mut() else {
                    return self.err(id, "not_configured");
                };
                let max_links = self.max_links;
                let added = collecting.add(words, Some(&pins)).and_then(|()| {
                    if collecting.links.len() > max_links {
                        collecting.links.pop();
                        return Err("too_long");
                    }
                    Ok(())
                });
                match added {
                    Ok(()) => self.ok(id, &[]),
                    Err(code) => {
                        self.spoiled.get_or_insert(code);
                        self.err(id, code);
                    }
                }
            }
            Some("SENSOR") => self.err(id, "unsupported"),
            _ => self.err(id, "unknown_command"),
        }
    }

    /// `OUT <pin>=H|L …` (section 4.5): changes nothing unless every pin
    /// is fine; ends the safe state.
    fn out(&mut self, id: u32, words: &[String]) {
        let mut set: Vec<(u8, Level)> = Vec::new();
        for assignment in &words[1..] {
            let parsed = assignment
                .split_once('=')
                .and_then(|(pin, level)| Some((config::parse_pin(pin)?, parse_level(level)?)));
            match parsed {
                Some((pin, level)) if !set.iter().any(|(p, _)| *p == pin) => set.push((pin, level)),
                _ => return self.err(id, "bad_args"),
            }
        }
        if set.is_empty() {
            return self.err(id, "bad_args");
        }
        if let Some(code) = self.check_outputs(set.iter().map(|(pin, _)| *pin)) {
            return self.err(id, code);
        }
        // The first OUT ends the safe state; outputs it does not name
        // stay at their safe level.
        self.safe = false;
        for (pin, level) in &set {
            self.wanted.insert(*pin, *level);
        }
        self.drive();
        self.outs.push(set);
        self.ok(id, &[]);
    }

    /// `no_such_pin` or `not_configured` for the first pin that is not an
    /// output of the configuration in force.
    fn check_outputs(&self, pins: impl Iterator<Item = u8> + Clone) -> Option<&'static str> {
        if pins
            .clone()
            .any(|pin| !self.pins.iter().any(|(id, ..)| *id == pin))
        {
            return Some("no_such_pin");
        }
        if pins.into_iter().any(|pin| !self.outputs.contains_key(&pin)) {
            return Some("not_configured");
        }
        None
    }

    /// `RELEASE <output> …` (section 4.5): ends the latches of each
    /// output; one no link holds any more takes its wanted level.
    fn release_outputs(&mut self, id: u32, words: &[String]) {
        let mut outputs: Vec<u8> = Vec::new();
        for word in &words[1..] {
            match config::parse_pin(word) {
                Some(pin) if !outputs.contains(&pin) => outputs.push(pin),
                _ => return self.err(id, "bad_args"),
            }
        }
        if outputs.is_empty() {
            return self.err(id, "bad_args");
        }
        if let Some(code) = self.check_outputs(outputs.iter().copied()) {
            return self.err(id, code);
        }
        self.ok(id, &[]);
        for output in outputs {
            if !self.is_held(output) {
                continue;
            }
            for index in 0..self.links.len() {
                let (_, out, _, _, latch) = self.links[index];
                if out == output && latch {
                    self.holding[index] = false;
                }
            }
            if !self.is_held(output) {
                self.drive();
                self.link_event(output, false);
            }
        }
    }

    /// `START from=<s>` (section 4.4).
    fn start(&mut self, id: u32, words: &[String]) {
        let given: Vec<&str> = words[1..]
            .iter()
            .filter_map(|word| word.strip_prefix("from="))
            .collect();
        let from = match given.as_slice() {
            [from] => crate::message::number::<u32>(from).filter(|from| *from >= 1),
            _ => None,
        };
        let Some(mut from) = from else {
            return self.err(id, "bad_args");
        };
        // From beyond the last counts as the next event, from one
        // acknowledged as the first not acknowledged.
        from = from.min(self.last() + 1).max(self.acked + 1);
        let oldest = self.forgotten + 1;
        let mut lost = oldest.saturating_sub(from);
        from = from.max(oldest);
        // It acknowledges every event before it.
        self.acknowledge(from - 1);
        // The events dropped and not yet reported, and those the LOST
        // events from `from` on report.
        lost += self.dropped;
        for (seq, words) in &self.events {
            if *seq >= from && words.first().is_some_and(|word| word == "LOST") {
                lost += words
                    .get(1)
                    .and_then(|n| n.parse::<u32>().ok())
                    .unwrap_or(0);
            }
        }
        for (pin, level) in self.inputs.clone() {
            self.reply(
                id,
                vec!["LEVEL".into(), pin.to_string(), level_text(level).into()],
            );
        }
        let fields = if lost > 0 {
            vec![format!("lost={lost}")]
        } else {
            Vec::new()
        };
        self.ok(id, &fields);
        self.started = true;
        self.cursor = from;
        self.resend_since = self.now;
    }

    /// `A<s>`: every event up to `s`, or the last given, is acknowledged
    /// and leaves the buffer; with room again, `LOST` is buffered.
    fn acknowledge(&mut self, seq: u32) {
        let seq = seq.min(self.last());
        if seq <= self.acked {
            return;
        }
        self.acked = seq;
        self.resend_since = self.now;
        self.cursor = self.cursor.max(seq + 1);
        self.buffer_lost();
    }

    /// `N<s>`: sends again from `s` at once, unless `s` was acknowledged,
    /// is beyond the last event or comes before `START`.
    fn nack(&mut self, seq: u32) {
        if self.started && seq > self.acked && seq <= self.last() {
            self.cursor = self.cursor.min(seq);
            self.resend_since = self.now;
        }
    }

    /// Events in the buffer: given and not acknowledged.
    fn buffered(&self) -> usize {
        (self.last() - self.acked) as usize
    }

    /// Buffers `LOST` for the events dropped, if there is room besides the
    /// place kept for `SAFE` (section 4.4).
    fn buffer_lost(&mut self) {
        if self.dropped == 0 || self.buffered() + 1 >= self.buffer {
            return;
        }
        let at = self.now;
        let count = std::mem::take(&mut self.dropped);
        self.number_event(vec!["LOST".into(), count.to_string(), at.to_string()]);
    }

    fn number_event(&mut self, words: Vec<String>) {
        let seq = self.last() + 1;
        self.events.push((seq, words));
    }

    /// Sends the next event due, else now and then a tick.
    fn produce(&mut self) {
        if self.silent {
            return;
        }
        self.finish_work();
        if let Some(id) = self.data_answers.pop_front() {
            self.ok(id, &[]);
        }
        if !self.sending().is_empty() {
            return;
        }
        // Events unacknowledged for a whole second go again from the first
        // unacknowledged one.
        if self.started
            && self.acked + 1 < self.cursor
            && self.now.saturating_sub(self.resend_since) >= RESEND_AFTER_US
        {
            self.cursor = self.acked + 1;
            self.resend_since = self.now;
        }
        if self.started && self.cursor as usize <= self.events.len() {
            let (seq, words) = self.events[self.cursor as usize - 1].clone();
            self.cursor += 1;
            if seq > self.highest_sent {
                // Sent first while all before it were acknowledged: the
                // second before sending again begins now.
                if self.acked + 1 == seq {
                    self.resend_since = self.now;
                }
                self.highest_sent = seq;
            }
            if self.skip_events > 0 {
                self.skip_events -= 1;
                return;
            }
            let mut text = Line::new(Kind::Event, Some(seq), words).encode();
            if self.unsigned_events > 0 {
                self.unsigned_events -= 1;
                text.truncate(text.len() - 6);
            } else if self.corrupt_events > 0 {
                self.corrupt_events -= 1;
                // Flip the last digit of the checksum.
                let last = text.pop().unwrap();
                text.push(if last == '0' { '1' } else { '0' });
            }
            let sending = self.sending();
            sending.extend(text.as_bytes());
            sending.push_back(b'\n');
            return;
        }
        self.idle_reads += 1;
        self.now += IDLE_STEP_US;
        if self.idle_reads.is_multiple_of(TICK_EVERY) {
            let now = self.now.to_string();
            self.send(Line::new(Kind::Tick, None, vec![now]));
        }
    }
}

/// The value a setting (the words of its `SETTING` line) keeps for
/// `value` as `SET` gives it, or why it takes none (section 4.8): `set`
/// choices in the order of `values`, numbers without leading zeros.
fn setting_value(setting: &[String], value: &str) -> Result<String, &'static str> {
    let fields = setting.get(3..).unwrap_or_default();
    let get = |key: &str| field(fields, key);
    let choices = |text: &str| -> Vec<String> {
        if text.is_empty() {
            Vec::new()
        } else {
            text.split(',').map(str::to_owned).collect()
        }
    };
    let int = |text: &str| -> Option<i64> {
        match text.strip_prefix('-') {
            Some("0") => None,
            Some(rest) => crate::message::number::<i64>(rest).map(|n| -n),
            None => crate::message::number::<i64>(text),
        }
    };
    match setting.get(2).map(String::as_str) {
        Some("bool") if value == "0" || value == "1" => Ok(value.to_owned()),
        Some("int") => {
            let n = int(value).ok_or("bad_args")?;
            let min = get("min").and_then(int).ok_or("bad_args")?;
            let max = get("max").and_then(int).ok_or("bad_args")?;
            let step = get("step").map_or(Some(1), int).ok_or("bad_args")?;
            let fits = (min..=max).contains(&n) && (n - min) % step.max(1) == 0;
            fits.then(|| n.to_string()).ok_or("bad_args")
        }
        Some("enum") => {
            let values = choices(get("values").unwrap_or(""));
            values
                .contains(&value.to_owned())
                .then(|| value.to_owned())
                .ok_or("bad_args")
        }
        Some("set") => {
            let values = choices(get("values").unwrap_or(""));
            let chosen = choices(value);
            let known = chosen.iter().all(|choice| values.contains(choice));
            let once = chosen
                .iter()
                .enumerate()
                .all(|(at, choice)| !chosen[..at].contains(choice));
            if !known || !once {
                return Err("bad_args");
            }
            Ok(values
                .iter()
                .filter(|choice| chosen.contains(choice))
                .cloned()
                .collect::<Vec<_>>()
                .join(","))
        }
        Some("text" | "secret") => {
            let max: usize = get("max")
                .and_then(crate::message::number)
                .ok_or("bad_args")?;
            if value.chars().any(char::is_control) {
                Err("bad_args")
            } else if value.len() > max {
                Err("too_long")
            } else {
                Ok(value.to_owned())
            }
        }
        _ => Err("bad_args"),
    }
}

/// The words of a received line after its kind and number.
fn words_of(line: &str) -> &str {
    line.split_once(' ').map_or("", |(_, rest)| rest)
}

/// A firmware update under way at the fake device.
struct FakeUpdate {
    size: usize,
    sha256: String,
    version: Option<String>,
    blocks: BTreeMap<usize, Vec<u8>>,
    /// `UPDATE END` found the image whole.
    sealed: bool,
}

/// The byte stream end of a [`FakeState`], for one connection.
pub struct FakeDevice(pub Arc<Mutex<FakeState>>, u32);

impl FakeDevice {
    /// A device with the capability `io` and pins 1–8, each an input or
    /// output with pull-up and pull-down.
    pub fn new() -> (FakeDevice, Arc<Mutex<FakeState>>) {
        let state = Arc::new(Mutex::new(FakeState {
            proto: "1.0".into(),
            firmware: "0.1.0".into(),
            board: "fake".into(),
            uid: "F00D".into(),
            boot: "B007".into(),
            caps: vec!["io".into()],
            pins: (1..=8)
                .map(|pin| (pin, format!("P{pin}"), "in,out,pullup,pulldown".into()))
                .collect(),
            ignore_hellos: 0,
            held_elsewhere: false,
            expire_after: Duration::from_secs(60),
            kept_session: None,
            last_hello: None,
            active: None,
            last_line: None,
            last_line_at: 0,
            mute: Vec::new(),
            refuse_sets: None,
            device_name: String::new(),
            conn: 0,
            session: None,
            sessions: 0,
            // Every device is safe from power-up (section 4.6).
            safe: true,
            settings: Vec::new(),
            last_command: None,
            collecting_set: None,
            spoiled_set: None,
            restarting: false,
            key: None,
            serial: true,
            nonce: None,
            proof_nonce: None,
            next_nonce: None,
            busy_until: None,
            update_max: 4096,
            update_chunk: 128,
            update: None,
            max_links: 64,
            update_work: Duration::ZERO,
            working: None,
            applied: None,
            bootloaders: 0,
            fail_end: false,
            fail_apply: false,
            lose_apply_answer: false,
            lose_key_answer: false,
            delay_data: false,
            cut_updates: 0,
            data_answers: VecDeque::new(),
            most_data_waiting: 0,
            roll_back: false,
            image_firmware: None,
            on_trial_from: None,
            keep_after: Some(Duration::from_millis(300)),
            trial_held_since: None,
            silent: false,
            now: 1_000_000,
            cfg: None,
            saved: false,
            inputs: BTreeMap::new(),
            levels: BTreeMap::new(),
            debounce: BTreeMap::new(),
            settling: BTreeMap::new(),
            outputs: BTreeMap::new(),
            outs: Vec::new(),
            links: Vec::new(),
            holding: Vec::new(),
            wanted: BTreeMap::new(),
            held: BTreeMap::new(),
            received: Vec::new(),
            clock_answers: Vec::new(),
            events: Vec::new(),
            acked: 0,
            buffer: 256,
            dropped: 0,
            highest_sent: 0,
            resend_since: 0,
            skip_events: 0,
            corrupt_events: 0,
            unsigned_events: 0,
            forgotten: 0,
            refuse_connections: 0,
            next_connection: 1,
            open: vec![0],
            serial_links: Vec::new(),
            tcp_links: Vec::new(),
            signing: Vec::new(),
            current: 0,
            buffers: BTreeMap::new(),
            started: false,
            cursor: 1,
            collecting: None,
            spoiled: None,
            idle_reads: 0,
        }));
        (FakeDevice(state.clone(), 0), state)
    }

    /// A new connection to the device `state`, beside those open; with
    /// two open already, the oldest one not active is closed (section 3).
    /// Refused while `refuse_connections` says so.
    pub fn connect(state: &Arc<Mutex<FakeState>>) -> io::Result<FakeDevice> {
        let mut fake = state.lock().unwrap();
        if fake.refuse_connections > 0 {
            fake.refuse_connections -= 1;
            return Err(ErrorKind::ConnectionRefused.into());
        }
        let others = fake
            .open
            .iter()
            .filter(|open| !fake.serial_links.contains(open))
            .count();
        if others >= 2 {
            let active = fake.active;
            if let Some(&oldest) = fake
                .open
                .iter()
                .find(|&&open| Some(open) != active && !fake.serial_links.contains(&open))
            {
                fake.close(oldest);
            }
        }
        let connection = fake.next_connection;
        fake.next_connection += 1;
        fake.open.push(connection);
        Ok(FakeDevice(state.clone(), connection))
    }
}

/// The error of a stream whose connection is gone.
pub(crate) fn broken() -> io::Error {
    io::Error::new(ErrorKind::ConnectionReset, "connection cut")
}

impl Write for FakeDevice {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut state = self.0.lock().unwrap();
        if !state.open.contains(&self.1) {
            return Err(broken());
        }
        let connection = self.1;
        let received = &mut state.buffers.entry(connection).or_default().0;
        received.extend_from_slice(bytes);
        while let Some(end) = state
            .buffers
            .get(&connection)
            .and_then(|(received, _)| received.iter().position(|&b| b == b'\n'))
        {
            let received = &mut state.buffers.get_mut(&connection).expect("open").0;
            let line: Vec<u8> = received.drain(..=end).collect();
            let text = String::from_utf8_lossy(&line[..line.len() - 1]).into_owned();
            state.current = connection;
            state.handle(text.trim_end_matches('\r'));
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for FakeDevice {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut state = self.0.lock().unwrap();
        if !state.open.contains(&self.1) {
            return Err(broken());
        }
        state.current = self.1;
        if state.sending().is_empty() && state.restarting {
            state.restart();
            return Err(broken());
        }
        // Events and ticks only on the active connection (section 3).
        if state.sending().is_empty() && state.active == Some(self.1) {
            state.produce();
        }
        let sending = state.sending();
        if sending.is_empty() {
            drop(state);
            thread::sleep(Duration::from_millis(1));
            return Err(ErrorKind::TimedOut.into());
        }
        let n = buffer.len().min(sending.len());
        for (slot, byte) in buffer.iter_mut().zip(sending.drain(..n)) {
            *slot = byte;
        }
        Ok(n)
    }
}

/// A fake device behind a TCP port on this machine. Each connection
/// replaces the one before, as on a real device; [`FakeState::cut`]
/// breaks the one open.
pub fn listening() -> (SocketAddr, Arc<Mutex<FakeState>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (_, state) = FakeDevice::new();
    let device = state.clone();
    thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { return };
            // A refused connection is closed at once.
            if let Ok(fake) = FakeDevice::connect(&device) {
                device.lock().unwrap().tcp_links.push(fake.1);
                thread::spawn(move || pump(socket, fake));
            }
        }
    });
    (address, state)
}

/// Carries bytes between `socket` and `fake` until either ends.
fn pump(mut socket: TcpStream, mut fake: FakeDevice) {
    socket
        .set_read_timeout(Some(Duration::from_millis(2)))
        .unwrap();
    let mut buffer = [0u8; 512];
    loop {
        match socket.read(&mut buffer) {
            Ok(0) => return,
            Ok(n) => {
                if fake.write_all(&buffer[..n]).is_err() {
                    return;
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
        match fake.read(&mut buffer) {
            Ok(n) => {
                if socket.write_all(&buffer[..n]).is_err() {
                    return;
                }
            }
            Err(e) if e.kind() == ErrorKind::TimedOut => {}
            Err(_) => return,
        }
    }
}

/// A fake OSRP device on Bluetooth LE: a [`FakeState`] behind the OSRP
/// service, with what the radio adds. Tests change it at will.
pub struct FakeBle {
    pub device: Arc<Mutex<FakeState>>,
    /// The advertised name.
    pub name: Option<String>,
    /// The ATT_MTU of every link.
    pub mtu: usize,
    /// Paired with this host; without, subscribing fails.
    pub bonded: bool,
    /// Advertising and reachable; out of range, links break.
    pub in_range: bool,
    /// Known to the system without a scan, as a paired device is.
    pub known: bool,
    /// Writes dropped because they came before the subscription.
    pub dropped: usize,
    /// The length of every write taken.
    pub written: Vec<usize>,
    /// The length of every notification sent.
    pub notified: Vec<usize>,
    /// Whether a notification held the end of one line and more.
    pub lines_shared_a_piece: bool,
    /// Subscriptions so far.
    pub subscriptions: usize,
    /// Its scan response carries its uid (section 3.2).
    pub advertises_uid: bool,
}

/// Fake Bluetooth LE air with fake devices, standing in for the radio.
#[derive(Default)]
pub struct FakeAir {
    devices: Mutex<BTreeMap<String, Arc<Mutex<FakeBle>>>>,
    /// Scans so far.
    pub scans: std::sync::atomic::AtomicUsize,
}

impl FakeAir {
    /// Adds a paired device in range with the uid `F00D`, as
    /// [`FakeDevice::new`] makes it, under the peripheral id `id`.
    pub fn add(&self, id: &str, name: Option<&str>, mtu: usize) -> Arc<Mutex<FakeBle>> {
        let (_, device) = FakeDevice::new();
        let ble = Arc::new(Mutex::new(FakeBle {
            device,
            name: name.map(str::to_owned),
            mtu,
            bonded: true,
            in_range: true,
            known: true,
            dropped: 0,
            written: Vec::new(),
            notified: Vec::new(),
            lines_shared_a_piece: false,
            subscriptions: 0,
            advertises_uid: false,
        }));
        self.devices
            .lock()
            .unwrap()
            .insert(id.to_owned(), ble.clone());
        ble
    }
}

impl crate::ble::Central for FakeAir {
    fn peripherals(
        &self,
        scan: Option<Duration>,
    ) -> Result<Vec<crate::ble::Advertised>, crate::ble::BleError> {
        if let Some(scan) = scan {
            self.scans.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            thread::sleep(scan);
        }
        Ok(self
            .devices
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, ble)| {
                let ble = ble.lock().unwrap();
                if scan.is_some() {
                    ble.in_range
                } else {
                    ble.known
                }
            })
            .map(|(id, ble)| {
                let ble = ble.lock().unwrap();
                crate::ble::Advertised {
                    id: id.clone(),
                    name: ble.name.clone(),
                    uid: ble
                        .advertises_uid
                        .then(|| ble.device.lock().unwrap().uid.clone()),
                }
            })
            .collect())
    }

    fn connect(&self, id: &str) -> Result<Box<dyn crate::ble::Link>, crate::ble::BleError> {
        let ble = self
            .devices
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| crate::ble::BleError::Connect("no such peripheral".into()))?;
        if !ble.lock().unwrap().in_range {
            return Err(crate::ble::BleError::Connect("out of range".into()));
        }
        Ok(Box::new(FakeBleLink {
            ble,
            stream: None,
            pieces: 0,
        }))
    }
}

/// A link to a [`FakeBle`]: pieces no longer than its MTU allows, cut at
/// changing places.
struct FakeBleLink {
    ble: Arc<Mutex<FakeBle>>,
    /// The device's stream once subscribed.
    stream: Option<FakeDevice>,
    /// Notifications sent, to vary where the next one is cut.
    pieces: usize,
}

impl FakeBleLink {
    fn gone(&self) -> bool {
        !self.ble.lock().unwrap().in_range
    }
}

impl crate::ble::Link for FakeBleLink {
    fn mtu(&self) -> usize {
        self.ble.lock().unwrap().mtu
    }

    fn subscribe(&mut self) -> Result<(), crate::ble::BleError> {
        let mut ble = self.ble.lock().unwrap();
        if !ble.in_range {
            return Err(crate::ble::BleError::Connect("out of range".into()));
        }
        if !ble.bonded {
            return Err(crate::ble::BleError::Subscribe(
                "insufficient encryption".into(),
            ));
        }
        ble.subscriptions += 1;
        // From now on this link is a connection of the device's; it becomes
        // the active one with a valid HELLO.
        let stream = FakeDevice::connect(&ble.device)
            .map_err(|e| crate::ble::BleError::Connect(e.to_string()))?;
        self.stream = Some(stream);
        Ok(())
    }

    fn write(&mut self, piece: &[u8]) -> io::Result<()> {
        if self.gone() {
            return Err(broken());
        }
        let mut ble = self.ble.lock().unwrap();
        if piece.is_empty() || piece.len() > ble.mtu - 3 {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!("a write of {} bytes", piece.len()),
            ));
        }
        let Some(stream) = self.stream.as_mut() else {
            ble.dropped += 1;
            return Ok(());
        };
        ble.written.push(piece.len());
        drop(ble);
        stream.write_all(piece)
    }

    fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        if self.gone() {
            return Err(broken());
        }
        let Some(stream) = self.stream.as_mut() else {
            thread::sleep(wait);
            return Ok(None);
        };
        let most = self.ble.lock().unwrap().mtu - 3;
        // Cut at changing places: 1, 7, the most, 3, 13, …
        let sizes = [1, 7, most, 3, 13, most, 2, 40];
        let size = sizes[self.pieces % sizes.len()].min(most);
        let mut piece = vec![0u8; size];
        let mut filled = 0;
        while filled < size {
            match stream.read(&mut piece[filled..]) {
                Ok(n) => filled += n,
                Err(e) if e.kind() == ErrorKind::TimedOut => break,
                Err(e) => return Err(e),
            }
        }
        if filled == 0 {
            return Ok(None);
        }
        piece.truncate(filled);
        self.pieces += 1;
        let mut ble = self.ble.lock().unwrap();
        ble.notified.push(filled);
        if piece[..filled - 1].contains(&b'\n') {
            ble.lines_shared_a_piece = true;
        }
        Ok(Some(piece))
    }
}
