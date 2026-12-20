//! The host's side of the OSRP session vectors: every conversation in the
//! specification's `test-vectors/sessions` that is meant for hosts is
//! played to the host's state machine ([`Host`]), with the test playing
//! the device, on a simulated clock, as the README there says.
//!
//! `OSRP_TRACE=1` prints the wire.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use slotpilot_cc_wiring::Level;

use crate::cfg::Setup;
use crate::host::{Host, HostTiming, Mode, Note};
use crate::line::{Kind, Line, crc16};
use crate::message::{InputSetup, OutputSetup, Pull, field, level_text, parse_level};

/// The step of the simulated clock.
const STEP: Duration = Duration::from_millis(10);
/// How often the test ticks while a connection is active.
const TICK_EVERY: Duration = Duration::from_millis(250);

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../osrp/test-vectors/sessions")
}

fn trace() -> bool {
    std::env::var_os("OSRP_TRACE").is_some()
}

/// A line of the file as written, with its checksum added.
fn signed(text: &str) -> Line {
    let crc = crc16(text.as_bytes());
    Line::parse(&format!("{text} *{crc:04X}")).unwrap_or_else(|e| panic!("{text:?}: {e}"))
}

#[derive(Debug, Clone)]
enum Entry {
    /// `>`: the host sends it.
    Host(Line),
    /// `<`: the device sends it.
    Device(Line),
    /// `<!`: bytes on the way to the host, as they are.
    Raw(String),
    /// `@…`: a directive and its words.
    Directive(String, Vec<String>),
}

fn parse(text: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix(">! ") {
            let _ = rest;
        } else if let Some(rest) = line.strip_prefix("<! ") {
            entries.push(Entry::Raw(rest.to_owned()));
        } else if line.starts_with("<- ") {
        } else if let Some(rest) = line.strip_prefix("> ") {
            entries.push(Entry::Host(signed(rest)));
        } else if let Some(rest) = line.strip_prefix("< ") {
            entries.push(Entry::Device(signed(rest)));
        } else if let Some(rest) = line.strip_prefix('@') {
            let mut words = rest.split(' ').map(str::to_owned);
            let name = words.next().unwrap();
            entries.push(Entry::Directive(name, words.collect()));
        } else {
            panic!("a line the README does not know: {line:?}");
        }
    }
    entries
}

/// A configuration line as it means: defaults given, fields in any order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CfgLine {
    In(InputSetup),
    Out(OutputSetup),
}

fn cfg_line(fields: &[String]) -> Option<CfgLine> {
    let [cfg, kind, pin, rest @ ..] = fields else {
        return None;
    };
    if cfg != "CFG" {
        return None;
    }
    let pin: u8 = pin.parse().ok()?;
    match kind.as_str() {
        "IN" => Some(CfgLine::In(InputSetup {
            pin,
            pull: match field(rest, "pull").unwrap_or("none") {
                "up" => Pull::Up,
                "down" => Pull::Down,
                _ => Pull::None,
            },
            debounce_us: field(rest, "debounce").map_or(0, |d| d.parse().unwrap()),
            chaos: field(rest, "chaos").and_then(parse_level),
        })),
        "OUT" => Some(CfgLine::Out(OutputSetup {
            pin,
            off: field(rest, "off").and_then(parse_level)?,
            chaos: field(rest, "chaos") != Some("0"),
        })),
        _ => None,
    }
}

/// The configuration the file sends first, as the host is set up for it.
fn file_setup(entries: &[Entry]) -> Setup {
    let mut setup = Setup::default();
    for entry in entries {
        if let Entry::Host(line) = entry {
            match cfg_line(&line.fields) {
                Some(CfgLine::In(input)) => {
                    setup.inputs.insert(input.pin, input);
                }
                Some(CfgLine::Out(output)) => {
                    setup.outputs.insert(output.pin, output);
                }
                None if line.fields.starts_with(&["CFG".into(), "END".into()]) => break,
                None => {}
            }
        }
    }
    setup
}

/// How the test's end of the connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    /// No connection; the host gets through once `reachable`.
    Down,
    Up,
    /// Carries no bytes, without either end noticing (`@vanish`).
    Vanished,
    /// The device sends nothing but `<!` lines (`@silence`).
    Silent,
}

struct Player {
    name: String,
    host: Host,
    start: Instant,
    /// The simulated time since the file began.
    elapsed: Duration,
    /// The device clock is `elapsed` plus this, in µs.
    offset: i128,
    /// The device clock stands still (waiting after `@connect`).
    frozen: bool,
    connected_ever: bool,
    link: Link,
    reachable: bool,
    /// Numbers the host's connections.
    connection: u32,
    /// The device's identity and what it offers.
    caps: Vec<String>,
    pins: Vec<String>,

    // This connection.
    /// The last command number the host used on it.
    last_number: Option<u32>,
    /// A `HELLO` was answered on it: the test ticks.
    active: bool,
    last_tick: Duration,
    /// File command numbers to the host's.
    numbers: HashMap<u32, u32>,
    /// The file's command by number, to know what a response is to.
    file_commands: HashMap<u32, Line>,
    /// Host commands not taken yet: line, device time, connection.
    queued: Vec<(Line, i128, u32)>,
    start_answered: bool,
    gap_pending: bool,
    /// The next event the host can take in, as far as the test knows.
    expect_next: u32,

    // The device.
    shown: u32,
    sent_events: u32,
    hello_last: u32,
    own: BTreeMap<u8, Level>,
    outs: BTreeMap<u8, Level>,
    ins: BTreeMap<u8, Level>,
    collecting: Option<Setup>,
    config: Option<Setup>,
    cfg_ids: HashMap<String, String>,
    io_since_event: bool,
    last_io: Vec<(u8, Level)>,
    file_io: Vec<(u8, Level)>,
    wanted: BTreeMap<u8, Level>,

    // What the host did.
    acked: u32,
    taken: Vec<u32>,
    failed: bool,
    /// The device time of the latest `@at` or `@edge`.
    not_before: i128,
    /// The word of the file's next `>` command.
    next_word: Option<String>,
}

impl Player {
    fn now(&self) -> Instant {
        self.start + self.elapsed
    }

    fn device_us(&self) -> i128 {
        self.elapsed.as_micros() as i128 + self.offset
    }

    fn device_clock(&self) -> u64 {
        u64::try_from(self.device_us()).expect("a device clock below 0")
    }

    /// Moves the clock on by `step` and lets the host do what is due.
    fn step(&mut self, step: Duration) {
        self.elapsed += step;
        if self.frozen {
            self.offset -= step.as_micros() as i128;
        }
        if self.link == Link::Down && self.reachable && !self.failed {
            self.connection += 1;
            self.link = Link::Up;
            self.last_number = None;
            self.active = false;
            self.numbers.clear();
            self.start_answered = false;
            self.gap_pending = false;
            let now = self.now();
            self.host.connected(now);
        }
        let now = self.now();
        self.host.poll(now);
        self.pump();
        if self.active && self.link == Link::Up && self.elapsed - self.last_tick >= TICK_EVERY {
            self.last_tick = self.elapsed;
            if self.start_answered && self.shown >= self.expect_next {
                self.gap_pending = true;
            }
            let tick = Line::new(
                Kind::Tick,
                None,
                vec![self.device_clock().to_string(), self.shown.to_string()],
            );
            self.send_to_host(&tick);
        }
    }

    /// Hands what the host did to the test, until it does nothing more.
    fn pump(&mut self) {
        loop {
            let notes = self.host.take_notes();
            if notes.is_empty() {
                return;
            }
            for note in notes {
                match note {
                    Note::Send(line) => self.take_from_host(line),
                    Note::Event { seq, .. } => self.taken.push(seq),
                    Note::Broken => {
                        if trace() {
                            println!("[{}] host: connection broken", self.name);
                        }
                        self.link = Link::Down;
                        self.active = false;
                    }
                    Note::Failed(failure) => {
                        if trace() {
                            println!("[{}] host failed: {failure}", self.name);
                        }
                        self.failed = true;
                        self.link = Link::Down;
                        self.active = false;
                    }
                    _ => {}
                }
            }
        }
    }

    fn send_to_host(&mut self, line: &Line) {
        if trace() {
            println!("[{}] < {}", self.name, line.encode());
        }
        let now = self.now();
        self.host.receive(now, line.encode().as_bytes());
        self.pump();
    }

    fn fail(&self, why: impl std::fmt::Display) -> ! {
        panic!("{}: {why}", self.name);
    }

    /// The next `>` line of the file from `index` on, if any.
    fn next_host_line(entries: &[Entry], index: usize) -> Option<&Line> {
        entries[index..].iter().find_map(|entry| match entry {
            Entry::Host(line) => Some(line),
            _ => None,
        })
    }

    fn take_from_host(&mut self, line: Line) {
        if trace() {
            println!("[{}] > {}", self.name, line.encode());
        }
        match self.link {
            Link::Up => {}
            Link::Silent | Link::Vanished | Link::Down => return,
        }
        match line.kind {
            Kind::Ack => {
                let s = line.number.unwrap();
                if s > self.sent_events {
                    self.fail(format!("A{s} for an event not sent"));
                }
                self.acked = self.acked.max(s);
            }
            Kind::Command => {
                let number = line.number.unwrap();
                if let Some(last) = self.last_number
                    && number != last + 1
                {
                    self.fail(format!("command number {number} after {last}"));
                }
                self.last_number = Some(number);
                let word = line.word().to_owned();
                if self.gap_pending && word != "START" && word != "HELLO" {
                    self.fail(format!("{word} after a gap instead of START"));
                }
                if word == "START" {
                    self.gap_pending = false;
                    self.start_answered = false;
                }
                self.track_config(&line);
                match word.as_str() {
                    "PING" => {
                        let time = self.device_clock().to_string();
                        self.answer(number, vec!["OK".into(), time]);
                    }
                    "IO" => self.answer_io(number),
                    "OUT" => self.answer_out(number, &line),
                    // The host's to send where the file has none next.
                    "CAPS" | "PINS" if self.next_word.as_deref() != Some(word.as_str()) => {
                        self.answer_caps_pins(number, &word);
                    }
                    _ => {
                        let at = self.device_us();
                        let connection = self.connection;
                        self.queued.push((line, at, connection));
                    }
                }
            }
            _ => self.fail(format!("the host sent {line:?}")),
        }
    }

    fn track_config(&mut self, line: &Line) {
        let fields = &line.fields;
        if fields.starts_with(&["CFG".into(), "BEGIN".into()]) {
            self.collecting = Some(Setup::default());
        } else if fields.starts_with(&["CFG".into(), "END".into()]) {
            self.config = self.collecting.take();
        } else if let (Some(collecting), Some(cfg)) = (&mut self.collecting, cfg_line(fields)) {
            match cfg {
                CfgLine::In(input) => {
                    collecting.outputs.remove(&input.pin);
                    collecting.inputs.insert(input.pin, input);
                }
                CfgLine::Out(output) => {
                    collecting.inputs.remove(&output.pin);
                    collecting.outputs.insert(output.pin, output);
                }
            }
        }
    }

    fn answer(&mut self, number: u32, fields: Vec<String>) {
        let line = Line::new(Kind::Response, Some(number), fields);
        self.send_to_host(&line);
    }

    fn answer_io(&mut self, number: u32) {
        let mut levels: Vec<(u8, Level)> = Vec::new();
        if let Some(config) = &self.config {
            for &pin in config.inputs.keys() {
                levels.push((pin, self.ins.get(&pin).copied().unwrap_or(Level::High)));
            }
            for (&pin, output) in &config.outputs {
                let level = self
                    .outs
                    .get(&pin)
                    .or(self.own.get(&pin))
                    .copied()
                    .unwrap_or(output.off);
                levels.push((pin, level));
            }
        }
        levels.sort_by_key(|(pin, _)| *pin);
        self.io_since_event = true;
        self.last_io = levels.clone();
        for (pin, level) in levels {
            let words = vec!["LEVEL".into(), pin.to_string(), level_text(level).into()];
            self.answer(number, words);
        }
        self.answer(number, vec!["OK".into()]);
    }

    fn answer_out(&mut self, number: u32, line: &Line) {
        let Some(config) = self.config.clone() else {
            self.fail("OUT without a configuration");
        };
        for field in &line.fields[1..] {
            let (pin, level) = field.split_once('=').unwrap();
            let pin: u8 = pin.parse().unwrap();
            let level = parse_level(level).unwrap();
            let Some(output) = config.outputs.get(&pin) else {
                self.fail(format!(
                    "OUT {pin}, which is no output of the configuration"
                ));
            };
            let caught_up = self
                .host
                .taken()
                .is_some_and(|taken| taken >= self.hello_last);
            if level != output.off && !caught_up {
                self.fail(format!(
                    "output {pin} driven away from off before the events up to {} were taken in",
                    self.hello_last
                ));
            }
            self.outs.insert(pin, level);
        }
        self.answer(number, vec!["OK".into()]);
    }

    /// Runs the clock until the device clock reads `at`.
    fn run_to(&mut self, at: i128) {
        while self.device_us() < at {
            let left = at - self.device_us();
            let step = STEP.min(Duration::from_micros(left as u64));
            self.step(step);
        }
    }

    /// Runs the clock until `met`, at most `limit`.
    fn run_until(&mut self, what: &str, limit: Duration, mut met: impl FnMut(&mut Player) -> bool) {
        let until = self.elapsed + limit;
        loop {
            if met(self) {
                return;
            }
            if self.elapsed >= until {
                self.fail(format!("waited in vain for {what}"));
            }
            self.step(STEP);
        }
    }

    /// Takes the host's command for the file's `>` line `expected`.
    fn take_command(&mut self, expected: &Line, limit: Duration) -> Line {
        let what = expected.fields.join(" ");
        self.run_until(&what, limit, |player| !player.queued.is_empty());
        let (line, at, connection) = self.queued.remove(0);
        if at < self.not_before {
            self.fail(format!("{what} came before its time"));
        }
        let _ = connection;
        line
    }

    fn device_line(&mut self, line: &Line) {
        let mut line = line.clone();
        match line.kind {
            Kind::Response => {
                let file_number = line.number.unwrap();
                let command = self.file_commands.get(&file_number).cloned();
                let word = command.as_ref().map(|c| c.word().to_owned());
                match word.as_deref() {
                    // The test answers these itself.
                    Some("PING" | "OUT") => return,
                    Some("IO") => {
                        if let Some(level) = crate::message::level_line(&line.fields) {
                            self.file_io.push(level);
                        } else if line.word() == "OK" {
                            let file_io = std::mem::take(&mut self.file_io);
                            if file_io != self.last_io {
                                self.fail(format!(
                                    "IO answered {:?}, the file says {file_io:?}",
                                    self.last_io
                                ));
                            }
                        }
                        return;
                    }
                    _ => {}
                }
                let Some(&number) = self.numbers.get(&file_number) else {
                    self.fail(format!("R{file_number} to a command the host did not send"));
                };
                line.number = Some(number);
                for field in &mut line.fields {
                    if let Some(id) = field.strip_prefix("cfg=")
                        && let Some(ours) = self.cfg_ids.get(id)
                    {
                        *field = format!("cfg={ours}");
                    }
                }
                match word.as_deref() {
                    Some("HELLO") if line.word() == "OK" => {
                        self.active = true;
                        self.last_tick = self.elapsed;
                        self.hello_last = field(&line.fields, "last").unwrap().parse().unwrap();
                        self.shown = self.shown.max(self.hello_last);
                    }
                    Some("START") if line.word() == "OK" => {
                        self.start_answered = true;
                        self.expect_next = field(&line.fields, "first").unwrap().parse().unwrap();
                    }
                    _ => {}
                }
            }
            Kind::Event => {
                let seq = line.number.unwrap();
                self.shown = self.shown.max(seq);
                self.sent_events = self.sent_events.max(seq);
                self.io_since_event = false;
                // An `IN` the host cannot read sets no level.
                if line.word() == "IN"
                    && let Some(pin) = line.fields.get(1).and_then(|pin| pin.parse::<u8>().ok())
                    && let Some(level) = line.fields.get(2).and_then(|level| parse_level(level))
                {
                    self.ins.insert(pin, level);
                }
                if seq == self.expect_next {
                    self.expect_next += 1;
                } else if seq > self.expect_next && self.start_answered {
                    self.gap_pending = true;
                }
            }
            Kind::Tick => {
                let last: u32 = line.fields[1].parse().unwrap();
                self.shown = self.shown.max(last);
                if self.start_answered && last >= self.expect_next {
                    self.gap_pending = true;
                }
            }
            _ => unreachable!(),
        }
        self.send_to_host(&line);
    }

    fn host_line(&mut self, entries: &[Entry], index: usize, expected: &Line) -> usize {
        let after_connect = self.frozen;
        let limit = if after_connect {
            Duration::from_secs(10)
        } else {
            Duration::from_secs(1)
        };
        if expected.kind == Kind::Ack {
            let s = expected.number.unwrap();
            self.run_until(&format!("A{s}"), limit, |player| player.acked >= s);
            return index + 1;
        }
        let file_number = expected.number.unwrap();
        self.file_commands.insert(file_number, expected.clone());
        match expected.word() {
            "PING" => return index + 1,
            "IO" => {
                self.run_until("IO", limit, |player| player.io_since_event);
                return index + 1;
            }
            "OUT" => {
                let config = self.config.clone().expect("OUT after CFG END");
                let mut levels = BTreeMap::new();
                for field in &expected.fields[1..] {
                    let (pin, level) = field.split_once('=').unwrap();
                    let pin: u8 = pin.parse().unwrap();
                    let level = parse_level(level).unwrap();
                    levels.insert(pin, level);
                    if config.outputs.get(&pin).is_some_and(|o| o.off != level) {
                        self.wanted.insert(pin, level);
                    } else {
                        self.wanted.remove(&pin);
                    }
                }
                self.host.want(self.wanted.clone());
                self.run_until(&expected.fields.join(" "), limit, |player| {
                    levels
                        .iter()
                        .all(|(pin, level)| player.outs.get(pin) == Some(level))
                });
                return index + 1;
            }
            "SET" => {
                let (key, value) = expected.fields[1].split_once('=').unwrap();
                let command = crate::message::Command::Set {
                    key: key.into(),
                    value: value.into(),
                };
                self.host.request(command, None);
                let now = self.now();
                self.host.poll(now);
                self.pump();
            }
            _ => {}
        }
        if expected.fields.starts_with(&["CFG".into(), "BEGIN".into()]) {
            return self.config_group(entries, index, limit);
        }
        let line = self.take_command(expected, limit);
        if line.fields != expected.fields {
            self.fail(format!(
                "the host sent {:?}, the file {:?}",
                line.fields, expected.fields
            ));
        }
        if after_connect {
            if expected.word() != "HELLO" {
                self.fail("no HELLO first after @connect");
            }
            self.frozen = false;
        }
        self.numbers.insert(file_number, line.number.unwrap());
        index + 1
    }

    /// From `CFG BEGIN` to `CFG END`: the lines between in any order.
    fn config_group(&mut self, entries: &[Entry], index: usize, limit: Duration) -> usize {
        // Each `>` line of the group with the `<` lines right after it.
        let mut parts: Vec<(Line, Vec<Line>)> = Vec::new();
        let mut end = index;
        for entry in &entries[index..] {
            match entry {
                Entry::Host(line) => {
                    if parts
                        .last()
                        .is_some_and(|(last, _)| last.fields.get(1).is_some_and(|w| w == "END"))
                    {
                        break;
                    }
                    parts.push((line.clone(), Vec::new()));
                }
                Entry::Device(line) => parts.last_mut().unwrap().1.push(line.clone()),
                _ => break,
            }
            end += 1;
        }
        let mut open: Vec<usize> = (0..parts.len()).collect();
        while !open.is_empty() {
            let line = self.take_command(&parts[open[0]].0, limit);
            let found = open.iter().position(|&i| {
                let expected = &parts[i].0;
                match (cfg_line(&expected.fields), cfg_line(&line.fields)) {
                    (Some(a), Some(b)) => a == b,
                    (None, None) => {
                        expected.fields.get(1) == line.fields.get(1)
                            && (expected.fields.get(1).is_some_and(|w| w == "BEGIN")
                                || i == parts.len() - 1)
                    }
                    _ => false,
                }
            });
            let Some(found) = found else {
                self.fail(format!(
                    "the host sent {:?} in the configuration",
                    line.fields
                ));
            };
            let part = open.remove(found);
            let (expected, answers) = parts[part].clone();
            let file_number = expected.number.unwrap();
            self.file_commands.insert(file_number, expected.clone());
            self.numbers.insert(file_number, line.number.unwrap());
            if let (Some(file_id), Some(id)) =
                (field(&expected.fields, "id"), field(&line.fields, "id"))
            {
                self.cfg_ids.insert(file_id.to_owned(), id.to_owned());
            }
            for answer in &answers {
                self.device_line(answer);
            }
        }
        end
    }

    fn directive(&mut self, name: &str, words: &[String]) -> bool {
        let at = |text: &str| -> i128 { text.parse().unwrap() };
        match name {
            "at" | "edge" => {
                let time = at(words.last().unwrap());
                if self.connected_ever {
                    self.run_to(time);
                } else {
                    self.offset = time - self.elapsed.as_micros() as i128;
                }
                self.not_before = time;
            }
            "restart" => {
                self.host_gone(Link::Down);
                self.offset = -(self.elapsed.as_micros() as i128);
                self.shown = 0;
                self.sent_events = 0;
                self.config = None;
                self.collecting = None;
                self.outs.clear();
                self.ins.clear();
                self.own.clear();
                self.not_before = 0;
            }
            "connect" => {
                self.connected_ever = true;
                self.reachable = true;
                self.frozen = true;
                self.queued.clear();
            }
            "disconnect" => self.host_gone(Link::Down),
            "vanish" => self.host_gone(Link::Vanished),
            "silence" => self.host_gone(Link::Silent),
            "own" => {
                let pin: u8 = words[0].parse().unwrap();
                self.own.insert(pin, parse_level(&words[1]).unwrap());
            }
            "taken" => {
                let expected: Vec<u32> = words.iter().map(|w| w.parse().unwrap()).collect();
                if self.taken != expected {
                    self.fail(format!("took in {:?}, not {expected:?}", self.taken));
                }
            }
            "end" => {
                for _ in 0..20 {
                    self.step(STEP);
                }
                if !self.failed {
                    self.fail("the host did not leave the device");
                }
            }
            _ => {}
        }
        name != "end"
    }

    fn host_gone(&mut self, link: Link) {
        self.reachable = false;
        self.active = false;
        if link == Link::Down {
            if self.link != Link::Down {
                let now = self.now();
                self.host.disconnected(now);
                self.pump();
            }
            self.link = Link::Down;
        } else if self.link == Link::Up {
            self.link = link;
        }
    }
}

fn play(path: &Path) -> Option<()> {
    let text = fs::read_to_string(path).unwrap();
    let entries = parse(&text);
    let Some(Entry::Directive(name, words)) = entries.first() else {
        panic!("{path:?} does not begin with @for");
    };
    assert_eq!(name, "for");
    if !words.iter().any(|w| w == "host") {
        return None;
    }
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let mut uid = None;
    let mut caps = vec!["io".to_owned()];
    let mut pins = Vec::new();
    let mut settings = false;
    for entry in &entries {
        if let Entry::Directive(directive, words) = entry {
            match directive.as_str() {
                "device" => {
                    for word in words {
                        if let Some(value) = word.strip_prefix("uid=") {
                            uid = Some(value.to_owned());
                        }
                        if let Some(value) = word.strip_prefix("update=") {
                            let (max, _) = value.split_once('/').unwrap();
                            caps.push(format!("update max={max}"));
                        }
                    }
                }
                "pin" => pins.push(format!("PIN {}", words.join(" "))),
                "setting" => settings = true,
                _ => {}
            }
        }
    }
    if settings {
        caps.insert(1, "settings".into());
    }
    let configures = entries.iter().any(
        |entry| matches!(entry, Entry::Host(line) if line.fields.first().is_some_and(|w| w == "CFG")),
    );
    let manage = !configures
        && entries
            .iter()
            .any(|entry| matches!(entry, Entry::Host(line) if line.word() == "SETTINGS"));
    let start = Instant::now();
    let mode = if manage {
        Mode::Manage
    } else {
        let setup = file_setup(&entries);
        Mode::Race(Box::new(move |_| Ok(setup.clone())))
    };
    let host = Host::new(mode, uid.as_deref(), HostTiming::default(), start);
    let mut player = Player {
        name,
        host,
        start,
        elapsed: Duration::ZERO,
        offset: 0,
        frozen: false,
        connected_ever: false,
        link: Link::Down,
        reachable: false,
        connection: 0,
        caps,
        pins,
        last_number: None,
        active: false,
        last_tick: Duration::ZERO,
        numbers: HashMap::new(),
        file_commands: HashMap::new(),
        queued: Vec::new(),
        start_answered: false,
        gap_pending: false,
        expect_next: 1,
        shown: 0,
        sent_events: 0,
        hello_last: 0,
        own: BTreeMap::new(),
        outs: BTreeMap::new(),
        ins: BTreeMap::new(),
        collecting: None,
        config: None,
        cfg_ids: HashMap::new(),
        io_since_event: false,
        last_io: Vec::new(),
        file_io: Vec::new(),
        wanted: BTreeMap::new(),
        acked: 0,
        taken: Vec::new(),
        failed: false,
        not_before: 0,
        next_word: None,
    };
    let mut index = 0;
    while index < entries.len() {
        player.next_word =
            Player::next_host_line(&entries, index).map(|line| line.word().to_owned());
        match &entries[index] {
            Entry::Host(line) => {
                index = player.host_line(&entries, index, line);
                continue;
            }
            Entry::Device(line) => player.device_line(line),
            Entry::Raw(text) if matches!(player.link, Link::Up | Link::Silent) => {
                if trace() {
                    println!("[{}] <! {text}", player.name);
                }
                let now = player.now();
                player.host.receive(now, text.as_bytes());
                player.pump();
            }
            Entry::Raw(_) => {}
            Entry::Directive(name, words) => {
                if !player.directive(name, words) {
                    break;
                }
            }
        }
        index += 1;
    }
    if !player.queued.is_empty() {
        let lines: Vec<String> = player.queued.iter().map(|(l, ..)| l.encode()).collect();
        player.fail(format!(
            "the host sent what the file does not have: {lines:?}"
        ));
    }
    Some(())
}

impl Player {
    /// Answers `CAPS` or `PINS` as `@device` and `@pin` say.
    fn answer_caps_pins(&mut self, number: u32, word: &str) {
        let lines: Vec<String> = if word == "CAPS" {
            self.caps.iter().map(|cap| format!("CAP {cap}")).collect()
        } else {
            self.pins.clone()
        };
        for text in lines {
            let words = text.split(' ').map(str::to_owned).collect();
            self.answer(number, words);
        }
        self.answer(number, vec!["OK".into()]);
    }
}

#[test]
fn every_host_vector_plays() {
    let mut played = HashSet::new();
    let mut files: Vec<PathBuf> = fs::read_dir(folder())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "txt"))
        .collect();
    files.sort();
    for path in files {
        if play(&path).is_some() {
            played.insert(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    for name in [
        "afresh.txt",
        "break.txt",
        "buffer.txt",
        "crossing.txt",
        "echo.txt",
        "example.txt",
        "gap.txt",
        "lost-response.txt",
        "settings-host.txt",
        "setup.txt",
        "silence.txt",
        "stateless.txt",
        "unknown.txt",
        "wrong-device.txt",
    ] {
        assert!(played.contains(name), "{name} was not played");
    }
}
