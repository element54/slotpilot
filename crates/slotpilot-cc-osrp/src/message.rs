//! What OSRP lines mean: the host's commands and what the device sends.

use slotpilot_cc_wiring::Level;

use crate::line::{Kind, Line};

/// The protocol major version this connector speaks.
pub const MAJOR: u32 = 1;
/// The highest pin number OSRP allows.
pub const MAX_PIN: u8 = 128;

/// A pull resistor on an input.
pub use slotpilot_cc_wiring::Pull;

/// A command of the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Greets the device; with `resume`, continues that session.
    Hello {
        major: u32,
        resume: Option<String>,
    },
    /// Asks what the device is, on any connection, changing nothing.
    Info,
    Caps,
    Pins,
    CfgBegin,
    CfgIn {
        pin: u8,
        pull: Pull,
        debounce_us: u32,
    },
    CfgOut {
        pin: u8,
        init: Level,
        safe: Level,
    },
    /// Links `input` to `output` in the device: when the input reaches
    /// `when`, the output is held at `set`, until released (`latch`) or
    /// while the input stays there.
    CfgLink {
        input: u8,
        output: u8,
        when: Level,
        set: Level,
        latch: bool,
    },
    CfgWatchdog {
        ms: u32,
    },
    CfgEnd {
        save: bool,
    },
    Start {
        from: u32,
    },
    /// Sets these outputs at once.
    Out(Vec<(u8, Level)>),
    /// Releases these outputs held by links.
    Release(Vec<u8>),
    Io,
    Ping,
    Time,
    Bye,
    /// Lists every setting, or the one named.
    Settings {
        key: Option<String>,
    },
    SetBegin,
    /// Collects the change of one setting, `value` as `SET` takes it.
    Set {
        key: String,
        value: String,
    },
    /// Ends the collection; `proof` for a setting marked `auth=1`.
    SetEnd {
        proof: Option<String>,
    },
    Restart,
    /// Gives the device a name and stores it (capability `persist`); empty
    /// for none.
    Name {
        name: String,
    },
    /// Asks for a nonce for one proof (section 7.1).
    Auth,
    /// Sets the device's key (64 hex digits); with `proof` while it has
    /// one. Only over a serial link.
    KeySet {
        key: String,
        proof: Option<String>,
    },
    KeyClear {
        proof: Option<String>,
    },
    Bootloader {
        proof: String,
    },
    /// Begins a firmware update of `size` bytes whose SHA-256 is `sha256`.
    UpdateBegin {
        size: usize,
        sha256: String,
        version: Option<String>,
        proof: String,
    },
    /// The bytes from `offset` on, in Base64.
    UpdateData {
        offset: usize,
        data: String,
    },
    UpdateEnd,
    UpdateApply,
}

/// A level as written on the wire.
pub fn level_text(level: Level) -> &'static str {
    match level {
        Level::High => "H",
        Level::Low => "L",
    }
}

impl Command {
    /// The command's words.
    pub fn words(&self) -> Vec<String> {
        let words: Vec<String> = match self {
            Command::Hello { major, resume } => {
                let mut words = vec!["HELLO".to_owned(), major.to_string()];
                if let Some(session) = resume {
                    words.push(format!("resume={session}"));
                }
                words
            }
            Command::Info => vec!["INFO".into()],
            Command::Caps => vec!["CAPS".into()],
            Command::Pins => vec!["PINS".into()],
            Command::CfgBegin => vec!["CFG".into(), "BEGIN".into()],
            Command::CfgIn {
                pin,
                pull,
                debounce_us,
            } => {
                let pull = match pull {
                    Pull::None => "none",
                    Pull::Up => "up",
                    Pull::Down => "down",
                };
                vec![
                    "CFG".into(),
                    "IN".into(),
                    pin.to_string(),
                    format!("pull={pull}"),
                    format!("debounce={debounce_us}"),
                ]
            }
            Command::CfgOut { pin, init, safe } => vec![
                "CFG".into(),
                "OUT".into(),
                pin.to_string(),
                format!("init={}", level_text(*init)),
                format!("safe={}", level_text(*safe)),
            ],
            Command::CfgLink {
                input,
                output,
                when,
                set,
                latch,
            } => vec![
                "CFG".into(),
                "LINK".into(),
                input.to_string(),
                output.to_string(),
                format!("when={}", level_text(*when)),
                format!("set={}", level_text(*set)),
                format!("mode={}", if *latch { "latch" } else { "follow" }),
            ],
            Command::Release(outputs) => std::iter::once("RELEASE".to_owned())
                .chain(outputs.iter().map(u8::to_string))
                .collect(),
            Command::CfgWatchdog { ms } => vec!["CFG".into(), "WATCHDOG".into(), ms.to_string()],
            Command::CfgEnd { save } => {
                let mut words = vec!["CFG".to_owned(), "END".to_owned()];
                if *save {
                    words.push("save=1".into());
                }
                words
            }
            Command::Start { from } => vec!["START".into(), format!("from={from}")],
            Command::Out(outputs) => std::iter::once("OUT".to_owned())
                .chain(
                    outputs
                        .iter()
                        .map(|(pin, value)| format!("{pin}={}", level_text(*value))),
                )
                .collect(),
            Command::Io => vec!["IO".into()],
            Command::Ping => vec!["PING".into()],
            Command::Time => vec!["TIME".into()],
            Command::Bye => vec!["BYE".into()],
            Command::Settings { key } => std::iter::once("SETTINGS".to_owned())
                .chain(key.iter().cloned())
                .collect(),
            Command::SetBegin => vec!["SET".into(), "BEGIN".into()],
            Command::Set { key, value } => vec!["SET".into(), format!("{key}={value}")],
            Command::SetEnd { proof } => {
                let mut words = vec!["SET".to_owned(), "END".to_owned()];
                words.extend(proof.iter().map(|proof| format!("proof={proof}")));
                words
            }
            Command::Restart => vec!["RESTART".into()],
            Command::Name { name } => vec!["NAME".into(), name.clone()],
            Command::Auth => vec!["AUTH".into(), "hmac".into()],
            Command::KeySet { key, proof } => {
                let mut words = vec!["KEY".to_owned(), "set".to_owned(), key.clone()];
                words.extend(proof.iter().map(|proof| format!("proof={proof}")));
                words
            }
            Command::KeyClear { proof } => {
                let mut words = vec!["KEY".to_owned(), "clear".to_owned()];
                words.extend(proof.iter().map(|proof| format!("proof={proof}")));
                words
            }
            Command::Bootloader { proof } => vec!["BOOTLOADER".into(), format!("proof={proof}")],
            Command::UpdateBegin {
                size,
                sha256,
                version,
                proof,
            } => {
                let mut words = vec![
                    "UPDATE".to_owned(),
                    "BEGIN".to_owned(),
                    format!("size={size}"),
                    format!("sha256={sha256}"),
                ];
                words.extend(version.iter().map(|version| format!("version={version}")));
                words.push(format!("proof={proof}"));
                words
            }
            Command::UpdateData { offset, data } => {
                vec![
                    "UPDATE".into(),
                    "DATA".into(),
                    offset.to_string(),
                    data.clone(),
                ]
            }
            Command::UpdateEnd => vec!["UPDATE".into(), "END".into()],
            Command::UpdateApply => vec!["UPDATE".into(), "APPLY".into()],
        };
        words
    }

    /// The command as line number `id`.
    pub fn line(&self, id: u16) -> Line {
        Line::new(Kind::Command, Some(u32::from(id)), self.words())
    }
}

/// A line of a response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// A data line before the final one: its words.
    Data(Vec<String>),
    /// The final line `OK`: its fields after `OK`.
    Ok(Vec<String>),
    /// The final line `ERR`.
    Err { code: String, text: Option<String> },
}

/// An event of the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A configured input changed to `level` at device time `at` (µs).
    Input { pin: u8, level: Level, at: u64 },
    /// The device dropped `count` events because its buffer was full.
    Lost { count: u32, at: u64 },
    /// A link holds `output` (`held`) or released it.
    Link { output: u8, held: bool, at: u64 },
    /// The device entered the safe state at `at`, for `reason`
    /// (`watchdog`, `hello`, `bye`, `power`, or one this connector does
    /// not know).
    Safe { at: u64, reason: String },
    /// The setting `key` changed at the device other than by `SET END`.
    Setting { key: String, at: u64 },
    /// An event this connector does not know: its words.
    Unknown(Vec<String>),
}

/// Something the device sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromDevice {
    Reply {
        id: u16,
        reply: Reply,
    },
    Event {
        seq: u32,
        event: Event,
    },
    /// The device clock now (µs).
    Tick {
        at: u64,
    },
    Log {
        level: String,
        text: String,
    },
}

/// Why a line from the device makes no sense.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed(pub String);

/// A level as read from the wire.
pub fn parse_level(text: &str) -> Option<Level> {
    match text {
        "H" => Some(Level::High),
        "L" => Some(Level::Low),
        _ => None,
    }
}

/// The value of `key=value` among `fields`, if given.
pub fn field<'a>(fields: &'a [String], key: &str) -> Option<&'a str> {
    fields.iter().find_map(|field| {
        field
            .split_once('=')
            .filter(|(k, _)| *k == key)
            .map(|(_, value)| value)
    })
}

impl FromDevice {
    /// What `line` from the device means.
    pub fn from_line(line: Line) -> Result<FromDevice, Malformed> {
        let bad = || Malformed(format!("{line:?}"));
        let fields = &line.fields;
        match line.kind {
            Kind::Response => {
                let id = u16::try_from(line.number.ok_or_else(bad)?).map_err(|_| bad())?;
                let reply = match fields[0].as_str() {
                    "OK" => Reply::Ok(fields[1..].to_vec()),
                    "ERR" => Reply::Err {
                        code: fields.get(1).cloned().ok_or_else(bad)?,
                        text: fields.get(2).cloned(),
                    },
                    _ => Reply::Data(fields.clone()),
                };
                Ok(FromDevice::Reply { id, reply })
            }
            Kind::Event => {
                let seq = line.number.ok_or_else(bad)?;
                let event = match fields[0].as_str() {
                    "IN" if fields.len() >= 4 => Event::Input {
                        pin: fields[1].parse().map_err(|_| bad())?,
                        level: parse_level(&fields[2]).ok_or_else(bad)?,
                        at: fields[3].parse().map_err(|_| bad())?,
                    },
                    "LOST" if fields.len() >= 3 => Event::Lost {
                        count: fields[1].parse().map_err(|_| bad())?,
                        at: fields[2].parse().map_err(|_| bad())?,
                    },
                    "LINK" if fields.len() >= 4 => Event::Link {
                        output: fields[1].parse().map_err(|_| bad())?,
                        held: match fields[2].as_str() {
                            "held" => true,
                            "released" => false,
                            _ => return Err(bad()),
                        },
                        at: fields[3].parse().map_err(|_| bad())?,
                    },
                    "SAFE" if fields.len() >= 2 => Event::Safe {
                        at: number(&fields[1]).ok_or_else(bad)?,
                        reason: fields.get(2).cloned().unwrap_or_default(),
                    },
                    "SETTING" if fields.len() >= 3 => Event::Setting {
                        key: fields[1].clone(),
                        at: number(&fields[2]).ok_or_else(bad)?,
                    },
                    "IN" | "LOST" | "LINK" | "SAFE" | "SETTING" => return Err(bad()),
                    _ => Event::Unknown(fields.clone()),
                };
                Ok(FromDevice::Event { seq, event })
            }
            Kind::Tick => Ok(FromDevice::Tick {
                at: fields
                    .first()
                    .and_then(|t| t.parse().ok())
                    .ok_or_else(bad)?,
            }),
            Kind::Log => Ok(FromDevice::Log {
                level: fields.first().cloned().unwrap_or_default(),
                text: fields.get(1).cloned().unwrap_or_default(),
            }),
            Kind::Command | Kind::Ack | Kind::Nack => Err(bad()),
        }
    }
}

/// A decimal number as OSRP writes them: digits only, no leading zero.
pub fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    let plain = !text.is_empty()
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    plain.then(|| text.parse().ok()).flatten()
}

/// Whether `text` is upper-case hex digits, `len` of them if given.
fn upper_hex(text: &str, len: Option<usize>) -> bool {
    !text.is_empty()
        && len.is_none_or(|len| text.len() == len)
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

/// `proto=<major>.<minor>`.
fn proto(fields: &[String]) -> Option<(u32, u32)> {
    field(fields, "proto")
        .and_then(|proto| proto.split_once('.'))
        .and_then(|(major, minor)| Some((number(major)?, number(minor)?)))
}

/// What the device said about itself in answer to `HELLO`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    /// Its protocol version, major and minor.
    pub proto: (u32, u32),
    pub firmware: String,
    pub board: String,
    pub uid: String,
    pub name: String,
    /// The id of this start of the device.
    pub boot: String,
    /// The id of its configuration in force (16 hex digits), `None` for
    /// none.
    pub cfg: Option<String>,
    /// The last event number given.
    pub last: u32,
    /// How many valid `HELLO`s the device has had since it started.
    pub conn: u32,
    /// The id of the session this `HELLO` began, to resume it.
    pub session: String,
    /// Whether the device is in the safe state.
    pub safe: bool,
    /// Whether the firmware running was applied by an update and is on
    /// trial, not kept yet (section 8; a device without the capability
    /// `update` sends none: `false`).
    pub trial: bool,
    /// The authentication methods it offers, e.g. `hmac`.
    pub auth: Option<String>,
}

impl Hello {
    /// Reads the fields of the `OK` answering `HELLO`.
    pub fn from_fields(fields: &[String]) -> Result<Hello, Malformed> {
        let bad = |what: &str| Malformed(format!("HELLO answer without a valid {what}"));
        let proto = proto(fields).ok_or_else(|| bad("proto"))?;
        let text = |key| field(fields, key).unwrap_or_default().to_owned();
        let cfg = match field(fields, "cfg") {
            Some("none") => None,
            Some(cfg) if upper_hex(cfg, Some(16)) => Some(cfg.to_owned()),
            _ => return Err(bad("cfg")),
        };
        let session = field(fields, "session")
            .filter(|session| upper_hex(session, Some(16)))
            .ok_or_else(|| bad("session"))?
            .to_owned();
        Ok(Hello {
            proto,
            firmware: text("fw"),
            board: text("board"),
            uid: text("uid"),
            name: text("name"),
            boot: text("boot"),
            cfg,
            last: field(fields, "last")
                .and_then(number)
                .ok_or_else(|| bad("last"))?,
            conn: field(fields, "conn")
                .and_then(number)
                .ok_or_else(|| bad("conn"))?,
            session,
            safe: field(fields, "safe") == Some("1"),
            trial: field(fields, "trial") == Some("1"),
            auth: field(fields, "auth")
                .filter(|auth| !auth.is_empty())
                .map(str::to_owned),
        })
    }
}

/// What the device said about itself in answer to `INFO`, on any
/// connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub proto: (u32, u32),
    pub firmware: String,
    pub board: String,
    pub uid: String,
    pub name: String,
    pub boot: String,
    /// The `conn` of the last valid `HELLO`, 0 before any.
    pub conn: u32,
    pub safe: bool,
    /// Whether a host holds the device now.
    pub held: bool,
    /// Whether the firmware running is on trial, not kept yet (section 8;
    /// `false` if the device does not say).
    pub trial: bool,
}

impl Info {
    /// Reads the fields of the `OK` answering `INFO`.
    pub fn from_fields(fields: &[String]) -> Result<Info, Malformed> {
        let bad = |what: &str| Malformed(format!("INFO answer without a valid {what}"));
        let text = |key| field(fields, key).unwrap_or_default().to_owned();
        Ok(Info {
            proto: proto(fields).ok_or_else(|| bad("proto"))?,
            firmware: text("fw"),
            board: text("board"),
            uid: field(fields, "uid")
                .filter(|uid| !uid.is_empty())
                .ok_or_else(|| bad("uid"))?
                .to_owned(),
            name: text("name"),
            boot: text("boot"),
            conn: field(fields, "conn").and_then(number).unwrap_or(0),
            safe: field(fields, "safe") == Some("1"),
            held: field(fields, "held") == Some("1"),
            trial: field(fields, "trial") == Some("1"),
        })
    }
}

/// A pin the device offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub id: u8,
    pub label: String,
    pub input: bool,
    pub output: bool,
    pub pull_up: bool,
    pub pull_down: bool,
}

impl Pin {
    /// Reads a `PIN <id> <label> <caps>` data line.
    pub fn from_words(words: &[String]) -> Option<Pin> {
        let [word, id, label, caps, ..] = words else {
            return None;
        };
        if word != "PIN" {
            return None;
        }
        let id: u8 = id.parse().ok().filter(|id| (1..=MAX_PIN).contains(id))?;
        let has = |cap: &str| caps.split(',').any(|c| c == cap);
        Some(Pin {
            id,
            label: label.clone(),
            input: has("in"),
            output: has("out"),
            pull_up: has("pullup"),
            pull_down: has("pulldown"),
        })
    }
}

/// Reads a `LEVEL <pin> <level>` data line.
pub fn level_line(words: &[String]) -> Option<(u8, Level)> {
    let [word, pin, value, ..] = words else {
        return None;
    };
    (word == "LEVEL").then_some(())?;
    Some((pin.parse().ok()?, parse_level(value)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    fn device(text: &str) -> FromDevice {
        FromDevice::from_line(Line::parse(text).unwrap()).unwrap()
    }

    #[test]
    fn commands_are_written_as_the_specification_shows() {
        let cases = [
            (
                Command::Hello {
                    major: 1,
                    resume: None,
                },
                "HELLO 1",
            ),
            (
                Command::Hello {
                    major: 1,
                    resume: Some("5E55000000000001".into()),
                },
                "HELLO 1 resume=5E55000000000001",
            ),
            (Command::Info, "INFO"),
            (Command::Settings { key: None }, "SETTINGS"),
            (
                Command::Settings {
                    key: Some("radios".into()),
                },
                "SETTINGS radios",
            ),
            (Command::SetBegin, "SET BEGIN"),
            (
                Command::Set {
                    key: "radios".into(),
                    value: "wifi,ble".into(),
                },
                "SET radios=wifi,ble",
            ),
            (Command::SetEnd { proof: None }, "SET END"),
            (
                Command::SetEnd {
                    proof: Some("AB".into()),
                },
                "SET END proof=AB",
            ),
            (Command::Auth, "AUTH hmac"),
            (
                Command::KeySet {
                    key: "00FF".into(),
                    proof: None,
                },
                "KEY set 00FF",
            ),
            (
                Command::KeyClear {
                    proof: Some("CD".into()),
                },
                "KEY clear proof=CD",
            ),
            (
                Command::Bootloader { proof: "EF".into() },
                "BOOTLOADER proof=EF",
            ),
            (
                Command::UpdateBegin {
                    size: 300,
                    sha256: "00B8".into(),
                    version: Some("0.2.0".into()),
                    proof: "12".into(),
                },
                "UPDATE BEGIN size=300 sha256=00B8 version=0.2.0 proof=12",
            ),
            (
                Command::UpdateData {
                    offset: 128,
                    data: "T1NS".into(),
                },
                "UPDATE DATA 128 T1NS",
            ),
            (Command::UpdateEnd, "UPDATE END"),
            (Command::UpdateApply, "UPDATE APPLY"),
            (Command::Restart, "RESTART"),
            (Command::CfgBegin, "CFG BEGIN"),
            (
                Command::CfgIn {
                    pin: 4,
                    pull: Pull::Up,
                    debounce_us: 500,
                },
                "CFG IN 4 pull=up debounce=500",
            ),
            (
                Command::CfgOut {
                    pin: 6,
                    init: Level::High,
                    safe: Level::Low,
                },
                "CFG OUT 6 init=H safe=L",
            ),
            (Command::CfgWatchdog { ms: 2000 }, "CFG WATCHDOG 2000"),
            (
                Command::CfgLink {
                    input: 5,
                    output: 3,
                    when: Level::Low,
                    set: Level::Low,
                    latch: true,
                },
                "CFG LINK 5 3 when=L set=L mode=latch",
            ),
            (Command::Release(vec![3, 4]), "RELEASE 3 4"),
            (Command::CfgEnd { save: false }, "CFG END"),
            (Command::CfgEnd { save: true }, "CFG END save=1"),
            (Command::Start { from: 1 }, "START from=1"),
            (
                Command::Out(vec![(5, Level::High), (6, Level::Low)]),
                "OUT 5=H 6=L",
            ),
            (Command::Ping, "PING"),
            (Command::Bye, "BYE"),
        ];
        for (command, text) in cases {
            assert_eq!(command.words(), words(text));
        }
        assert_eq!(
            Command::Ping.line(9),
            Line::new(Kind::Command, Some(9), words("PING"))
        );
        // A name goes quoted where it must be, as the specification shows.
        let sent = |name: &str| {
            let line = Command::Name { name: name.into() }.line(11).encode();
            line[..line.rfind(" *").unwrap()].to_owned()
        };
        assert_eq!(sent("Basement Track"), "C11 NAME \"Basement Track\"");
        assert_eq!(sent("Bahn"), "C11 NAME Bahn");
        assert_eq!(sent(""), "C11 NAME \"\"");
    }

    #[test]
    fn device_lines_are_understood() {
        assert_eq!(
            device("E1 IN 4 L 1734550"),
            FromDevice::Event {
                seq: 1,
                event: Event::Input {
                    pin: 4,
                    level: Level::Low,
                    at: 1_734_550
                }
            }
        );
        assert_eq!(
            device("E9 LOST 3 2000000"),
            FromDevice::Event {
                seq: 9,
                event: Event::Lost {
                    count: 3,
                    at: 2_000_000
                }
            }
        );
        assert_eq!(
            device("E10 SAFE 4000000 watchdog"),
            FromDevice::Event {
                seq: 10,
                event: Event::Safe {
                    at: 4_000_000,
                    reason: "watchdog".into()
                }
            }
        );
        assert_eq!(
            device("E6 SETTING brightness 1500000"),
            FromDevice::Event {
                seq: 6,
                event: Event::Setting {
                    key: "brightness".into(),
                    at: 1_500_000
                }
            }
        );
        assert_eq!(
            device("E10 CAR 1 3 99"),
            FromDevice::Event {
                seq: 10,
                event: Event::Unknown(words("CAR 1 3 99"))
            }
        );
        assert_eq!(device("T 1520003"), FromDevice::Tick { at: 1_520_003 });
        assert_eq!(
            device("E3 LINK 6 held 500"),
            FromDevice::Event {
                seq: 3,
                event: Event::Link {
                    output: 6,
                    held: true,
                    at: 500
                }
            }
        );
        assert!(FromDevice::from_line(Line::parse("E3 LINK 6 maybe 500").unwrap()).is_err());
        assert_eq!(
            device(r#"R13 ERR no_such_pin "no pin 70""#),
            FromDevice::Reply {
                id: 13,
                reply: Reply::Err {
                    code: "no_such_pin".into(),
                    text: Some("no pin 70".into())
                }
            }
        );
        assert_eq!(
            device("R2 CAP io"),
            FromDevice::Reply {
                id: 2,
                reply: Reply::Data(words("CAP io"))
            }
        );
        assert!(FromDevice::from_line(Line::parse("E1 IN 4 X 5").unwrap()).is_err());
        assert!(FromDevice::from_line(Line::parse("C1 HELLO 1").unwrap()).is_err());
    }

    fn ok_fields(text: &str) -> Vec<String> {
        let FromDevice::Reply {
            reply: Reply::Ok(fields),
            ..
        } = device(text)
        else {
            panic!("{text}")
        };
        fields
    }

    #[test]
    fn hello_answers_are_read() {
        let fields = ok_fields(
            r#"R1 OK proto=1.0 fw=0.1.0 board=esp32-s3 uid=7C1F0A93D2E4 name="Basement" boot=5D21A7F0 cfg=024A23FEB0AF9C01 last=12 conn=3 session=3B9F0C21D4E87A65 safe=1 trial=1 auth=hmac"#,
        );
        assert_eq!(
            Hello::from_fields(&fields),
            Ok(Hello {
                proto: (1, 0),
                firmware: "0.1.0".into(),
                board: "esp32-s3".into(),
                uid: "7C1F0A93D2E4".into(),
                name: "Basement".into(),
                boot: "5D21A7F0".into(),
                cfg: Some("024A23FEB0AF9C01".into()),
                last: 12,
                conn: 3,
                session: "3B9F0C21D4E87A65".into(),
                safe: true,
                trial: true,
                auth: Some("hmac".into()),
            })
        );
        let none = Hello::from_fields(&words(
            "proto=1.0 uid=AB boot=00000001 cfg=none last=0 conn=1 session=0000000000000001 safe=0",
        ))
        .unwrap();
        assert_eq!((none.cfg, none.safe, none.auth), (None, false, None));
        assert!(Hello::from_fields(&words("fw=1")).is_err());
        // The old four-digit checksum and leading zeros are no more.
        assert!(
            Hello::from_fields(&words(
                "proto=1.0 cfg=9A3E last=0 conn=1 session=0000000000000001"
            ))
            .is_err()
        );
        assert!(
            Hello::from_fields(&words(
                "proto=1.0 cfg=none last=01 conn=1 session=0000000000000001"
            ))
            .is_err()
        );
    }

    #[test]
    fn info_answers_are_read() {
        let fields = ok_fields(
            r#"R1 OK proto=1.0 fw=0.1.0 board=esp32-s3 uid=7C1F0A93D2E4 name="Basement" boot=5D21A7F0 conn=1 safe=0 held=1"#,
        );
        assert_eq!(
            Info::from_fields(&fields),
            Ok(Info {
                proto: (1, 0),
                firmware: "0.1.0".into(),
                board: "esp32-s3".into(),
                uid: "7C1F0A93D2E4".into(),
                name: "Basement".into(),
                boot: "5D21A7F0".into(),
                conn: 1,
                safe: false,
                held: true,
                trial: false,
            })
        );
        assert!(Info::from_fields(&words("proto=1.0 held=0")).is_err());
        let on_trial = Info::from_fields(&words("proto=1.0 uid=AB held=1 trial=1")).unwrap();
        assert!(on_trial.trial);
    }

    #[test]
    fn pins_and_levels_are_read() {
        assert_eq!(
            Pin::from_words(&words("PIN 4 GPIO4 in,out,pullup")),
            Some(Pin {
                id: 4,
                label: "GPIO4".into(),
                input: true,
                output: true,
                pull_up: true,
                pull_down: false,
            })
        );
        assert_eq!(
            Pin::from_words(&words("PIN 128 A73 in")).map(|pin| pin.id),
            Some(128)
        );
        assert_eq!(Pin::from_words(&words("PIN 129 X in")), None);
        assert_eq!(Pin::from_words(&words("CAP io")), None);
        assert_eq!(level_line(&words("LEVEL 46 H")), Some((46, Level::High)));
    }
}
