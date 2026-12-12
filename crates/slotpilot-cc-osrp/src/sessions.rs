//! The host's side of the OSRP session vectors: every conversation in the
//! specification's `test-vectors/sessions` that is meant for hosts is
//! played to the connector, which plays the device, as the README there
//! says (as of the specification's commit `c01d1ec`).

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc_wiring::{Input, LaneConfig, Level, Output, WiringConfig};

use crate::cfg::cfg_id;
use crate::device::{Osrp, Reopen, Timing, begin};
use crate::line::{Kind, Line};

/// How long to wait for the host to do what a file says.
const WAIT: Duration = Duration::from_secs(3);
/// How often the device ticks, in real time.
const TICK_EVERY: Duration = Duration::from_millis(100);
/// Commands the host sends when it wants to.
const LEFT_TO_HOST: [&str; 4] = ["PING", "TIME", "OUT", "RELEASE"];

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../osrp/test-vectors/sessions")
}

/// The byte stream between the connector and the played device.
#[derive(Default)]
struct Pipe {
    /// Which connection is open; streams of an older one are broken.
    connection: u32,
    open: bool,
    to_host: VecDeque<u8>,
    from_host: Vec<u8>,
}

struct End(Arc<Mutex<Pipe>>, u32);

fn broken() -> io::Error {
    io::Error::new(ErrorKind::ConnectionReset, "connection cut")
}

impl Read for End {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut pipe = self.0.lock().unwrap();
        if !pipe.open || pipe.connection != self.1 {
            return Err(broken());
        }
        if pipe.to_host.is_empty() {
            drop(pipe);
            thread::sleep(Duration::from_millis(1));
            return Err(ErrorKind::TimedOut.into());
        }
        let n = buffer.len().min(pipe.to_host.len());
        for (slot, byte) in buffer.iter_mut().zip(pipe.to_host.drain(..n)) {
            *slot = byte;
        }
        Ok(n)
    }
}

impl Write for End {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut pipe = self.0.lock().unwrap();
        if !pipe.open || pipe.connection != self.1 {
            return Err(broken());
        }
        pipe.from_host.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A line of a file, after its marker.
#[derive(Debug, Clone)]
enum Step {
    Host(Line),
    Device(Line),
    DeviceRaw(String),
    Directive(Vec<String>),
}

fn read_file(path: &Path) -> (Vec<String>, Vec<(usize, Step)>) {
    let text = fs::read_to_string(path).unwrap();
    let mut ends = Vec::new();
    let mut steps = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let parse = |rest: &str| {
            Line::parse(rest).unwrap_or_else(|e| panic!("{}:{number}: {e:?}", path.display()))
        };
        if line.is_empty() || line.starts_with('#') {
            continue;
        } else if let Some(rest) = line.strip_prefix("@for ") {
            ends = rest.split(' ').map(str::to_owned).collect();
        } else if let Some(rest) = line.strip_prefix("> ") {
            steps.push((number, Step::Host(parse(rest))));
        } else if let Some(rest) = line.strip_prefix("< ") {
            steps.push((number, Step::Device(parse(rest))));
        } else if let Some(rest) = line.strip_prefix("<! ") {
            steps.push((number, Step::DeviceRaw(rest.to_owned())));
        } else if line.starts_with("<- ") || line.starts_with(">! ") {
            // Lost on the way to the host, or not sent by a host.
        } else if let Some(rest) = line.strip_prefix('@') {
            steps.push((
                number,
                Step::Directive(rest.split(' ').map(str::to_owned).collect()),
            ));
        } else {
            panic!("{}:{number}: unknown line", path.display());
        }
    }
    (ends, steps)
}

fn word(line: &Line) -> &str {
    line.fields.first().map_or("", String::as_str)
}

fn is_cfg(line: &Line, what: &str) -> bool {
    word(line) == "CFG" && line.fields.get(1).is_some_and(|w| w == what)
}

/// The host's wiring for the file's configuration: each `IN` a lane's
/// sensor (active low), each `OUT` the relay of the lane in the same place
/// (high = power on), and the watchdog time.
fn host_setup(steps: &[(usize, Step)]) -> (WiringConfig, Timing) {
    let mut sensors = Vec::new();
    let mut relays = Vec::new();
    let mut watchdog = Duration::from_secs(2);
    for (_, step) in steps {
        let Step::Host(line) = step else { continue };
        if word(line) != "CFG" {
            continue;
        }
        let number = || line.fields[2].parse::<u8>().unwrap();
        match line.fields[1].as_str() {
            "IN" => sensors.push(number()),
            "OUT" => relays.push(number()),
            "WATCHDOG" => watchdog = Duration::from_millis(line.fields[2].parse().unwrap()),
            "END" => break,
            _ => {}
        }
    }
    let lanes = sensors
        .iter()
        .enumerate()
        .map(|(index, &sensor)| {
            LaneConfig::new(
                Input {
                    number: sensor,
                    active: Level::Low,
                },
                relays.get(index).map(|&number| Output {
                    number,
                    on: Level::High,
                }),
            )
        })
        .collect();
    let timing = Timing {
        response_timeout: Duration::from_millis(200),
        silence: Duration::from_millis(1_500),
        resume_within: Duration::from_secs(3),
        watchdog,
        ..Timing::default()
    };
    (WiringConfig::new(lanes), timing)
}

/// With `OSRP_TRACE` set, every line on the wire is printed.
fn trace(direction: &str, text: &str) {
    if std::env::var_os("OSRP_TRACE").is_some() && !text.starts_with('T') {
        eprintln!("{direction} {text}");
    }
}

fn signed(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 6
        && bytes[bytes.len() - 6] == b' '
        && bytes[bytes.len() - 5] == b'*'
        && bytes[bytes.len() - 4..]
            .iter()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(b))
}

/// One file played to the connector.
struct Player {
    name: String,
    pipe: Arc<Mutex<Pipe>>,
    /// The device clock, in µs.
    clock: u64,
    last_tick: Instant,
    /// The host's lines not yet matched.
    from_host: VecDeque<Line>,
    /// Highest event acknowledged by the host.
    acked: u32,
    /// The file's command numbers to the host's, for this connection.
    numbers: HashMap<u32, u32>,
    /// The lines each of the host's commands was answered with, by its
    /// number, to answer a repetition.
    answers: HashMap<u32, Vec<Line>>,
    /// The file's answers to queries, to answer them again.
    queries: HashMap<String, Vec<Line>>,
    /// The file's configuration checksums to those of the host's lines.
    checksums: HashMap<String, String>,
    /// The checksum the device reported last.
    reported_cfg: String,
    /// A configuration the host sends unasked: its lines so far.
    unasked_cfg: Option<Vec<Vec<String>>>,
    /// Whether the file's next host line is `INFO`, matched as written;
    /// any other `INFO` is answered by the test.
    expects_info: bool,
    /// The word of the host's last command on this connection.
    last_command: String,
    /// The host's last `HELLO` on this connection.
    last_hello: Option<Line>,
    /// The identity `@device` gives: `fw`, `board`, `uid`, `boot`.
    device: Vec<String>,
    /// The fields `INFO` is answered with, but `held`.
    info: Vec<String>,
    /// Whether a session exists, for `held` in `INFO`.
    held: bool,
    /// The clock at the host's last line that counts.
    last_counting: u64,
    /// Whether the file's configuration block is being matched.
    expects_cfg: bool,
    osrp: Option<Osrp>,
    starting: Option<Receiver<Osrp>>,
    taken_rx: Option<Receiver<u32>>,
    taken: Vec<u32>,
}

impl Player {
    fn fail(&self, line: usize, message: impl AsRef<str>) -> ! {
        panic!("{}:{line}: {}", self.name, message.as_ref());
    }

    fn send_bytes(&mut self, text: &str) {
        trace("<", text);
        let mut pipe = self.pipe.lock().unwrap();
        pipe.to_host.extend(text.as_bytes());
        pipe.to_host.push_back(b'\n');
    }

    fn send_line(&mut self, line: &Line) {
        let text = line.encode();
        self.send_bytes(&text);
        if line.kind == Kind::Response {
            let id = line.number.unwrap();
            self.answers.entry(id).or_default().push(line.clone());
        }
    }

    fn answer(&mut self, id: u32, fields: Vec<String>) {
        let line = Line::new(Kind::Response, Some(id), fields);
        self.send_line(&line);
    }

    /// Reads the host's lines, answers those left to it and keeps the
    /// rest; ticks and keeps the host's acknowledgements.
    fn pump(&mut self, at: usize) {
        if let Some(starting) = &self.starting
            && let Ok(osrp) = starting.try_recv()
        {
            self.osrp = Some(osrp);
            self.starting = None;
        }
        if let Some(taken) = &self.taken_rx {
            self.taken.extend(taken.try_iter());
        }
        if self.last_tick.elapsed() >= TICK_EVERY {
            self.last_tick = Instant::now();
            let tick = Line::new(Kind::Tick, None, vec![self.clock.to_string()]);
            if self.pipe.lock().unwrap().open {
                self.send_line(&tick);
            }
        }
        let texts: Vec<String> = {
            let mut pipe = self.pipe.lock().unwrap();
            let mut texts = Vec::new();
            while let Some(end) = pipe.from_host.iter().position(|&b| b == b'\n') {
                let raw: Vec<u8> = pipe.from_host.drain(..=end).collect();
                let text = String::from_utf8_lossy(&raw[..raw.len() - 1]).into_owned();
                texts.push(text.trim_end_matches('\r').to_owned());
            }
            texts
        };
        for text in texts {
            trace(">", &text);
            if !signed(&text) {
                self.fail(at, format!("the host sent a line without checksum: {text}"));
            }
            let line = Line::parse(&text)
                .unwrap_or_else(|e| self.fail(at, format!("the host sent [{text}]: {e:?}")));
            self.take(line, at);
        }
    }

    fn take(&mut self, line: Line, at: usize) {
        let id = line.number.unwrap_or(0);
        match line.kind {
            Kind::Ack => {
                self.acked = self.acked.max(id);
                return;
            }
            Kind::Command => {}
            _ => {
                self.from_host.push_back(line);
                return;
            }
        }
        // A HELLO sent again with its number (section 2) is answered again.
        self.last_command = word(&line).to_owned();
        let repeated = self.last_hello.as_ref() == Some(&line);
        if word(&line) == "HELLO" {
            self.last_hello = Some(line.clone());
        }
        // Lines that count (section 2): all but INFO and a HELLO, which
        // counts once answered OK.
        if !matches!(word(&line), "INFO" | "HELLO") {
            self.last_counting = self.clock;
        }
        if word(&line) == "BYE" {
            self.held = false;
        }
        if word(&line) == "INFO" && !self.expects_info {
            // Held while a session exists: from a HELLO answered OK until
            // BYE, a restart or 60 s past the host's last line that counts.
            let held = self.held && self.clock < self.last_counting + 60_000_000;
            let mut fields = vec!["OK".to_owned()];
            fields.extend(self.info.iter().cloned());
            fields.push(format!("held={}", u8::from(held)));
            self.answer(id, fields);
            return;
        }
        // A command sent again: answered again, as a device does.
        if (word(&line) != "HELLO" || repeated)
            && let Some(lines) = self.answers.get(&id)
            && lines.last().is_some_and(word_is_final)
        {
            for line in lines.clone() {
                let text = line.encode();
                self.send_bytes(&text);
            }
            return;
        }
        if LEFT_TO_HOST.contains(&word(&line)) {
            let mut fields = vec!["OK".to_owned()];
            if matches!(word(&line), "PING" | "TIME") {
                fields.push(self.clock.to_string());
            }
            self.answer(id, fields);
        } else if let Some(lines) = self.queries.get(word(&line)).cloned() {
            for mut reply in lines {
                reply.number = Some(id);
                self.send_line(&reply);
            }
        } else if is_cfg(&line, "BEGIN") && !self.expects_cfg {
            self.unasked_cfg = Some(Vec::new());
            self.answer(id, vec!["OK".into()]);
        } else if word(&line) == "CFG" && self.unasked_cfg.is_some() {
            if is_cfg(&line, "END") {
                let lines = self.unasked_cfg.take().unwrap();
                let sum = cfg_id(&lines).unwrap_or_else(|| self.fail(at, "unreadable CFG lines"));
                if sum != self.reported_cfg {
                    self.fail(at, "the host sent another configuration, unasked");
                }
                self.answer(id, vec!["OK".into(), format!("cfg={sum}")]);
            } else {
                let lines = self.unasked_cfg.as_mut().unwrap();
                lines.push(line.fields[1..].to_vec());
                self.answer(id, vec!["OK".into()]);
            }
        } else {
            self.from_host.push_back(line);
        }
    }

    /// The host's next line that the file must match.
    fn next_from_host(&mut self, at: usize, what: &str) -> Line {
        let deadline = Instant::now() + WAIT;
        loop {
            self.pump(at);
            if let Some(line) = self.from_host.pop_front() {
                return line;
            }
            if Instant::now() > deadline {
                self.fail(at, format!("the host did not send {what}"));
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait(&mut self, at: usize, what: &str, mut done: impl FnMut(&Player) -> bool) {
        let deadline = Instant::now() + WAIT;
        loop {
            self.pump(at);
            if done(self) {
                return;
            }
            if Instant::now() > deadline {
                self.fail(at, format!("timed out waiting for {what}"));
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn connect(&mut self, config: &WiringConfig, timing: Timing) {
        let connection = {
            let mut pipe = self.pipe.lock().unwrap();
            pipe.connection += 1;
            pipe.open = true;
            pipe.to_host.clear();
            pipe.from_host.clear();
            pipe.connection
        };
        self.numbers.clear();
        self.answers.clear();
        self.from_host.clear();
        self.last_command.clear();
        self.last_hello = None;
        if self.osrp.is_some() || self.starting.is_some() {
            return;
        }
        let pipe = self.pipe.clone();
        let again = self.pipe.clone();
        let reopen: Reopen<End> = Box::new(move || {
            let pipe = again.lock().unwrap();
            if pipe.open {
                Ok(End(again.clone(), pipe.connection))
            } else {
                Err(crate::device::OpenError::NoAnswer)
            }
        });
        let (taken_tx, taken_rx) = mpsc::channel();
        let (started_tx, started_rx) = mpsc::channel();
        let config = config.clone();
        let name = self.name.clone();
        thread::spawn(move || {
            let port = End(pipe, connection);
            match begin(port, Some(reopen), config, timing, None, Some(taken_tx)) {
                Ok(osrp) => {
                    let _ = started_tx.send(osrp);
                }
                Err(e) => panic!("{name}: the host could not set up the device: {e}"),
            }
        });
        self.starting = Some(started_rx);
        self.taken_rx = Some(taken_rx);
    }
}

/// Plays `steps` from `index` on; the index after the configuration block
/// when one is matched.
fn play(path: &Path, steps: &[(usize, Step)]) {
    let (config, timing) = host_setup(steps);
    let mut player = Player {
        name: path.display().to_string(),
        pipe: Arc::new(Mutex::new(Pipe::default())),
        clock: 0,
        last_tick: Instant::now(),
        from_host: VecDeque::new(),
        acked: 0,
        numbers: HashMap::new(),
        answers: HashMap::new(),
        queries: HashMap::new(),
        checksums: HashMap::new(),
        reported_cfg: "none".into(),
        unasked_cfg: None,
        expects_info: false,
        last_command: String::new(),
        last_hello: None,
        device: Vec::new(),
        info: Vec::new(),
        held: false,
        last_counting: 0,
        expects_cfg: false,
        osrp: None,
        starting: None,
        taken_rx: None,
        taken: Vec::new(),
    };
    // Which command of the file each response belongs to, by its number.
    let mut words_of: HashMap<u32, String> = HashMap::new();
    let mut skipped: Vec<u32> = Vec::new();
    let mut i = 0;
    while i < steps.len() {
        let (at, step) = &steps[i];
        let at = *at;
        match step {
            Step::Directive(words) => match words[0].as_str() {
                "device" => {
                    player.device = words[1..]
                        .iter()
                        .filter(|w| {
                            ["fw=", "board=", "uid=", "boot="]
                                .iter()
                                .any(|k| w.starts_with(k))
                        })
                        .cloned()
                        .collect();
                    player.info = info_before_hello(&player.device);
                }
                "power-on" => {
                    player.info = info_before_hello(&player.device);
                    player.held = false;
                }
                "at" => player.clock = words[1].parse().unwrap(),
                "edge" => player.clock = words[3].parse().unwrap(),
                "restart" => {
                    player.clock = 0;
                    // A new start: its boot and firmware, nobody greeted.
                    for word in &words[1..] {
                        let key = word.split('=').next().unwrap_or("");
                        for field in &mut player.device {
                            if field.starts_with(&format!("{key}=")) {
                                *field = word.clone();
                            }
                        }
                    }
                    player.info = info_before_hello(&player.device);
                    player.held = false;
                }
                // The host gets a working connection, whatever the
                // transport; one connection at a time.
                "connect" => player.connect(&config, timing),
                "disconnect" => {
                    let mut pipe = player.pipe.lock().unwrap();
                    pipe.open = false;
                    pipe.connection += 1;
                }
                "taken" => {
                    let want: Vec<u32> = words[1..].iter().map(|w| w.parse().unwrap()).collect();
                    player.wait(at, "events to be taken", |p| p.taken.len() >= want.len());
                    thread::sleep(Duration::from_millis(50));
                    player.pump(at);
                    if player.taken != want {
                        player.fail(at, format!("the host took {:?}", player.taken));
                    }
                }
                "end" => {
                    player.wait(at, "the host to give up the session", |p| {
                        p.osrp
                            .as_ref()
                            .is_some_and(|osrp| osrp.controller.ended().is_some())
                    });
                    return;
                }
                _ => {}
            },
            Step::DeviceRaw(text) => {
                let text = text.clone();
                player.send_bytes(&text);
            }
            Step::Device(line) => {
                let mut line = line.clone();
                if line.kind == Kind::Response {
                    let n = line.number.unwrap();
                    if skipped.contains(&n) {
                        i += 1;
                        continue;
                    }
                    let Some(&id) = player.numbers.get(&n) else {
                        player.fail(at, format!("R{n} answers no command of the host"));
                    };
                    line.number = Some(id);
                    if words_of.get(&n).is_some_and(|word| word == "HELLO")
                        && line.fields.first().is_some_and(|w| w == "OK")
                    {
                        player.info = info_after_hello(&line.fields[1..]);
                        player.held = true;
                        player.last_counting = player.clock;
                    }
                    if let Some(word) = words_of.get(&n)
                        && matches!(word.as_str(), "CAPS" | "PINS")
                    {
                        let answers = player.queries.entry(word.clone()).or_default();
                        if answers.last().is_some_and(word_is_final) {
                            answers.clear();
                        }
                        answers.push(line.clone());
                    }
                }
                for field in &mut line.fields {
                    if let Some(sum) = field.strip_prefix("cfg=") {
                        let sum = player.checksums.get(sum).cloned().unwrap_or(sum.to_owned());
                        player.reported_cfg = sum.clone();
                        *field = format!("cfg={sum}");
                    }
                }
                player.send_line(&line);
            }
            Step::Host(line) => match line.kind {
                Kind::Ack => {
                    let s = line.number.unwrap();
                    player.wait(at, &format!("A{s}"), |p| p.acked >= s);
                }
                Kind::Command if LEFT_TO_HOST.contains(&word(line)) => {
                    skipped.push(line.number.unwrap());
                }
                Kind::Command if is_cfg(line, "BEGIN") => {
                    i = match_cfg(&mut player, steps, i);
                    continue;
                }
                Kind::Command => {
                    player.expects_info = word(line) == "INFO";
                    let got = player.next_from_host(at, &format!("[{}]", show(line)));
                    player.expects_info = false;
                    if got.kind != Kind::Command || got.fields != line.fields {
                        player.fail(
                            at,
                            format!("expected [{}], the host sent [{}]", show(line), show(&got)),
                        );
                    }
                    let n = line.number.unwrap();
                    player.numbers.insert(n, got.number.unwrap());
                    words_of.insert(n, word(line).to_owned());
                }
                _ => {
                    let got = player.next_from_host(at, &format!("[{}]", show(line)));
                    if got != *line {
                        player.fail(
                            at,
                            format!("expected [{}], the host sent [{}]", show(line), show(&got)),
                        );
                    }
                }
            },
        }
        i += 1;
    }
    // Nothing more may be asked of the device than the file says.
    let settle = Instant::now() + Duration::from_millis(300);
    while Instant::now() < settle {
        player.pump(steps.last().map_or(0, |s| s.0));
        thread::sleep(Duration::from_millis(5));
    }
    if let Some(line) = player.from_host.front() {
        let at = steps.last().map_or(0, |s| s.0);
        player.fail(at, format!("the host also sent [{}]", show(line)));
    }
}

/// What `INFO` says before any `HELLO` since the device started: the
/// identity of `@device`, `proto=1.0`, an empty name, `conn=0`, `safe=0`.
fn info_before_hello(device: &[String]) -> Vec<String> {
    let get = |key: &str| {
        device
            .iter()
            .find(|f| f.starts_with(&format!("{key}=")))
            .cloned()
            .unwrap_or_else(|| format!("{key}="))
    };
    vec![
        "proto=1.0".into(),
        get("fw"),
        get("board"),
        get("uid"),
        "name=".into(),
        get("boot"),
        "conn=0".into(),
        // Every device is safe from power-up (section 4.6).
        "safe=1".into(),
    ]
}

/// What `INFO` says after a `HELLO` answered with `fields`: the same
/// values, in the order of `INFO`.
fn info_after_hello(fields: &[String]) -> Vec<String> {
    [
        "proto", "fw", "board", "uid", "name", "boot", "conn", "safe",
    ]
    .iter()
    .map(|key| {
        fields
            .iter()
            .find(|f| f.starts_with(&format!("{key}=")))
            .cloned()
            .unwrap_or_else(|| format!("{key}="))
    })
    .collect()
}

fn word_is_final(line: &Line) -> bool {
    matches!(word(line), "OK" | "ERR")
}

fn show(line: &Line) -> String {
    let mut text = line.encode();
    if signed(&text) {
        text.truncate(text.len() - 6);
    }
    text
}

/// Matches the configuration block that starts at `steps[start]` against
/// the host's lines, in any order; the index after the block.
fn match_cfg(player: &mut Player, steps: &[(usize, Step)], start: usize) -> usize {
    let at = steps[start].0;
    let mut wanted: Vec<Vec<String>> = Vec::new();
    let mut end = start + 1;
    let mut end_line = None;
    let mut file_sum = None;
    while end < steps.len() {
        match &steps[end].1 {
            Step::Host(line) if is_cfg(line, "END") => end_line = Some(line.clone()),
            Step::Host(line) => wanted.push(line.fields.clone()),
            Step::Device(line) if end_line.is_some() => {
                file_sum = line
                    .fields
                    .iter()
                    .find_map(|f| f.strip_prefix("cfg=").map(str::to_owned));
                end += 1;
                break;
            }
            _ => {}
        }
        end += 1;
    }
    let end_line = end_line.unwrap_or_else(|| player.fail(at, "a CFG BEGIN without CFG END"));
    player.expects_cfg = true;
    let begin = player.next_from_host(at, "CFG BEGIN");
    if !is_cfg(&begin, "BEGIN") {
        player.fail(
            at,
            format!("expected [CFG BEGIN], the host sent [{}]", show(&begin)),
        );
    }
    player.answer(begin.number.unwrap(), vec!["OK".into()]);
    let mut sent: Vec<Vec<String>> = Vec::new();
    loop {
        let line = player.next_from_host(at, "the configuration");
        let id = line.number.unwrap_or(0);
        if is_cfg(&line, "END") {
            if line.fields != end_line.fields {
                player.fail(at, format!("expected [{}] at the end", show(&end_line)));
            }
            if !wanted.is_empty() {
                player.fail(at, format!("the host left out {wanted:?}"));
            }
            let sum = cfg_id(&sent).unwrap_or_else(|| player.fail(at, "unreadable CFG lines"));
            if let Some(file_sum) = file_sum {
                player.checksums.insert(file_sum, sum.clone());
            }
            player.reported_cfg = sum.clone();
            player.answer(id, vec!["OK".into(), format!("cfg={sum}")]);
            break;
        }
        let Some(index) = wanted.iter().position(|w| *w == line.fields) else {
            player.fail(
                at,
                format!("the host sent [{}], not in the file", show(&line)),
            );
        };
        wanted.remove(index);
        sent.push(line.fields[1..].to_vec());
        player.answer(id, vec!["OK".into()]);
    }
    player.expects_cfg = false;
    end
}

#[test]
fn every_session_vector_for_hosts_plays_as_written() {
    let mut files: Vec<PathBuf> = fs::read_dir(folder())
        .expect("the OSRP submodule is checked out")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "txt"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    let mut played = 0;
    for path in files {
        let (ends, steps) = read_file(&path);
        if !ends.iter().any(|end| end == "host") {
            continue;
        }
        play(&path, &steps);
        played += 1;
    }
    assert!(played > 0);
}
