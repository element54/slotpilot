//! What OSRP lines mean: the host's commands and what the device sends.

use slotpilot_cc_wiring::Level;

use crate::line::{Kind, Line};

pub use crate::line::number;

/// The protocol major version this connector speaks.
pub const MAJOR: u32 = 1;
/// The highest pin number OSRP allows.
pub const MAX_PIN: u8 = 128;

/// A pull resistor on an input.
pub use slotpilot_cc_wiring::Pull;

/// An input of a configuration (`CFG IN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputSetup {
    pub pin: u8,
    pub pull: Pull,
    /// In µs.
    pub debounce_us: u32,
    /// The level at which it is a chaos input that fires (section 4.3).
    pub chaos: Option<Level>,
}

/// An output of a configuration (`CFG OUT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputSetup {
    pub pin: u8,
    /// The level at which what it drives is off.
    pub off: Level,
    /// Whether chaos inputs switch it off (`false`: `chaos=0`, e.g. a
    /// lamp).
    pub chaos: bool,
}

/// A command of the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Greets the device in this connector's major version.
    Hello,
    Caps,
    Pins,
    CfgBegin,
    CfgIn(InputSetup),
    CfgOut(OutputSetup),
    /// Puts the configuration in force under the host's `id`.
    CfgEnd {
        id: String,
    },
    Start,
    /// Sets these outputs at once.
    Out(Vec<(u8, Level)>),
    Io,
    Ping,
    Bye,
    Restart,
    /// Gives the device a name and stores it; empty for none.
    Name {
        name: String,
    },
    /// Lists every setting, or the one named.
    Settings {
        key: Option<String>,
    },
    /// Changes one setting, `value` as `SET` takes it.
    Set {
        key: String,
        value: String,
    },
    /// Begins a firmware update of `size` bytes whose SHA-256 is `sha256`.
    UpdateBegin {
        size: usize,
        sha256: String,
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

fn pull_text(pull: Pull) -> &'static str {
    match pull {
        Pull::None => "none",
        Pull::Up => "up",
        Pull::Down => "down",
    }
}

impl Command {
    /// The command's words.
    pub fn words(&self) -> Vec<String> {
        let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        match self {
            Command::Hello => vec!["HELLO".into(), MAJOR.to_string()],
            Command::Caps => words(&["CAPS"]),
            Command::Pins => words(&["PINS"]),
            Command::CfgBegin => words(&["CFG", "BEGIN"]),
            Command::CfgIn(input) => {
                let mut line = vec![
                    "CFG".to_owned(),
                    "IN".to_owned(),
                    input.pin.to_string(),
                    format!("pull={}", pull_text(input.pull)),
                    format!("debounce={}", input.debounce_us),
                ];
                if let Some(level) = input.chaos {
                    line.push(format!("chaos={}", level_text(level)));
                }
                line
            }
            Command::CfgOut(output) => {
                let mut line = vec![
                    "CFG".to_owned(),
                    "OUT".to_owned(),
                    output.pin.to_string(),
                    format!("off={}", level_text(output.off)),
                ];
                if !output.chaos {
                    line.push("chaos=0".into());
                }
                line
            }
            Command::CfgEnd { id } => vec!["CFG".into(), "END".into(), format!("id={id}")],
            Command::Start => words(&["START"]),
            Command::Out(outputs) => std::iter::once("OUT".to_owned())
                .chain(
                    outputs
                        .iter()
                        .map(|(pin, value)| format!("{pin}={}", level_text(*value))),
                )
                .collect(),
            Command::Io => words(&["IO"]),
            Command::Ping => words(&["PING"]),
            Command::Bye => words(&["BYE"]),
            Command::Restart => words(&["RESTART"]),
            Command::Name { name } => vec!["NAME".into(), name.clone()],
            Command::Settings { key } => std::iter::once("SETTINGS".to_owned())
                .chain(key.iter().cloned())
                .collect(),
            Command::Set { key, value } => vec!["SET".into(), format!("{key}={value}")],
            Command::UpdateBegin { size, sha256 } => vec![
                "UPDATE".into(),
                "BEGIN".into(),
                format!("size={size}"),
                format!("sha256={sha256}"),
            ],
            Command::UpdateData { offset, data } => vec![
                "UPDATE".into(),
                "DATA".into(),
                offset.to_string(),
                data.clone(),
            ],
            Command::UpdateEnd => words(&["UPDATE", "END"]),
            Command::UpdateApply => words(&["UPDATE", "APPLY"]),
        }
    }

    /// The command for messages and the log, without the value of a `SET`:
    /// it may be a secret, such as a Wi-Fi password.
    pub fn described(&self) -> String {
        match self {
            Command::Set { key, .. } => format!("SET {key}=<redacted>"),
            command => command.words().join(" "),
        }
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
    /// The final line `ERR`: its code, a text if one follows, and its
    /// fields after them.
    Err {
        code: String,
        text: Option<String>,
        fields: Vec<String>,
    },
}

impl Reply {
    /// Whether the line ends the response.
    pub fn is_final(&self) -> bool {
        !matches!(self, Reply::Data(_))
    }
}

/// An event of the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A configured input changed to `level` at device time `at` (µs).
    Input { pin: u8, level: Level, at: u64 },
    /// The device dropped `count` events because its buffer was full.
    Lost { count: u32, at: u64 },
    /// The device kept the firmware on trial (section 8).
    Kept { at: u64 },
    /// An event this connector does not know: its words.
    Unknown(Vec<String>),
    /// An event of a known kind whose arguments cannot be read (missing,
    /// malformed or out of range), a fault of the device: its words. It
    /// is taken in like an unknown one, but stands for an event lost
    /// (section 4.4).
    Unreadable(Vec<String>),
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
    /// The device clock now (µs) and the last event number given.
    Tick {
        at: u64,
        last: u32,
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

/// Whether `field` is `key=value` rather than an argument.
fn is_key_value(field: &str) -> bool {
    field.find('=').is_some_and(|at| at > 0)
}

impl FromDevice {
    /// What `line` from the device means; `None` for a line a host drops
    /// (one of the host's kinds).
    pub fn from_line(line: Line) -> Result<FromDevice, Malformed> {
        let bad = || Malformed(format!("{line:?}"));
        let fields = &line.fields;
        match line.kind {
            Kind::Response => {
                let id = u16::try_from(line.number.ok_or_else(bad)?).map_err(|_| bad())?;
                let reply = match fields[0].as_str() {
                    "OK" => Reply::Ok(fields[1..].to_vec()),
                    "ERR" => {
                        let code = fields.get(1).cloned().ok_or_else(bad)?;
                        let rest = &fields[2..];
                        let (text, rest) = match rest.first() {
                            Some(text) if !is_key_value(text) => (Some(text.clone()), &rest[1..]),
                            _ => (None, rest),
                        };
                        Reply::Err {
                            code,
                            text,
                            fields: rest.to_vec(),
                        }
                    }
                    _ => Reply::Data(fields.clone()),
                };
                Ok(FromDevice::Reply { id, reply })
            }
            Kind::Event => {
                let seq = line.number.ok_or_else(bad)?;
                let event = read_event(fields).unwrap_or_else(|| Event::Unreadable(fields.clone()));
                Ok(FromDevice::Event { seq, event })
            }
            Kind::Tick => Ok(FromDevice::Tick {
                at: fields.first().and_then(|t| number(t)).ok_or_else(bad)?,
                last: fields.get(1).and_then(|t| number(t)).ok_or_else(bad)?,
            }),
            Kind::Command | Kind::Ack => Err(bad()),
        }
    }
}

/// The event `fields` give; `None` for one of a known kind whose arguments
/// cannot be read.
fn read_event(fields: &[String]) -> Option<Event> {
    let argument = |at: usize| fields.get(at).map(String::as_str);
    Some(match fields[0].as_str() {
        "IN" => Event::Input {
            pin: argument(1)
                .and_then(number::<u8>)
                .filter(|pin| (1..=MAX_PIN).contains(pin))?,
            level: argument(2).and_then(parse_level)?,
            at: argument(3).and_then(number)?,
        },
        "LOST" => Event::Lost {
            count: argument(1).and_then(number)?,
            at: argument(2).and_then(number)?,
        },
        "KEPT" => Event::Kept {
            at: argument(1).and_then(number)?,
        },
        _ => Event::Unknown(fields.to_vec()),
    })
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
pub fn proto(fields: &[String]) -> Option<(u32, u32)> {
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
    /// The id of the configuration in force, `None` for none.
    pub cfg: Option<String>,
    /// The last event number given.
    pub last: u32,
    /// Whether the firmware running is on trial, for a device with the
    /// capability `update` (`None` from one without).
    pub trial: Option<bool>,
}

/// Why an answer to `HELLO` cannot be taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelloError {
    /// A firmware of the protocol before this one, with sessions: it
    /// answers with `session=`, and must be updated over USB.
    OldFirmware,
    /// Something else in it makes no sense.
    Malformed(String),
}

impl Hello {
    /// Reads the fields of the `OK` answering `HELLO`.
    pub fn from_fields(fields: &[String]) -> Result<Hello, HelloError> {
        if field(fields, "session").is_some() {
            return Err(HelloError::OldFirmware);
        }
        let bad =
            |what: &str| HelloError::Malformed(format!("HELLO answer without a valid {what}"));
        let proto = proto(fields).ok_or_else(|| bad("proto"))?;
        let text = |key| field(fields, key).unwrap_or_default().to_owned();
        let uid = field(fields, "uid")
            .filter(|uid| upper_hex(uid, None) && uid.len() % 2 == 0)
            .ok_or_else(|| bad("uid"))?
            .to_owned();
        let cfg = match field(fields, "cfg") {
            Some("none") => None,
            Some(cfg) if valid_token(cfg) => Some(cfg.to_owned()),
            _ => return Err(bad("cfg")),
        };
        Ok(Hello {
            proto,
            firmware: text("fw"),
            board: text("board"),
            uid,
            name: text("name"),
            boot: field(fields, "boot")
                .filter(|boot| upper_hex(boot, Some(8)))
                .ok_or_else(|| bad("boot"))?
                .to_owned(),
            cfg,
            last: field(fields, "last")
                .and_then(number)
                .ok_or_else(|| bad("last"))?,
            trial: match field(fields, "trial") {
                None => None,
                Some("0") => Some(false),
                Some("1") => Some(true),
                Some(_) => return Err(bad("trial")),
            },
        })
    }
}

/// Whether `text` is a token a host may choose as a configuration's id:
/// 1–32 bytes of `A`–`Z`, `a`–`z`, `0`–`9`, `_` and `-` (section 2), but
/// not `none`.
pub fn valid_token(text: &str) -> bool {
    (1..=32).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && text != "none"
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
        let id: u8 = number(id).filter(|id| (1..=MAX_PIN).contains(id))?;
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

/// A capability the device reported (`CAP <name> [key=value …]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cap {
    pub name: String,
    pub fields: Vec<String>,
}

impl Cap {
    /// Reads a `CAP` data line.
    pub fn from_words(words: &[String]) -> Option<Cap> {
        let [word, name, fields @ ..] = words else {
            return None;
        };
        (word == "CAP").then(|| Cap {
            name: name.clone(),
            fields: fields.to_vec(),
        })
    }
}

/// Reads a `LEVEL <pin> <level>` data line.
pub fn level_line(words: &[String]) -> Option<(u8, Level)> {
    let [word, pin, value, ..] = words else {
        return None;
    };
    (word == "LEVEL").then_some(())?;
    Some((number(pin)?, parse_level(value)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    fn device(text: &str) -> FromDevice {
        let crc = crate::line::crc16(text.as_bytes());
        let line = Line::parse(&format!("{text} *{crc:04X}")).unwrap();
        FromDevice::from_line(line).unwrap()
    }

    #[test]
    fn a_command_described_never_tells_the_value_of_a_setting() {
        let set = Command::Set {
            key: "wifi_password".into(),
            value: "\"race night 24\"".into(),
        };
        assert_eq!(set.described(), "SET wifi_password=<redacted>");
        assert_eq!(Command::CfgBegin.described(), "CFG BEGIN");
    }

    #[test]
    fn commands_are_written_as_the_specification_shows() {
        let cases = [
            (Command::Hello, "HELLO 1"),
            (Command::Caps, "CAPS"),
            (Command::Settings { key: None }, "SETTINGS"),
            (
                Command::Settings {
                    key: Some("radios".into()),
                },
                "SETTINGS radios",
            ),
            (
                Command::Set {
                    key: "radios".into(),
                    value: "wifi,ble".into(),
                },
                "SET radios=wifi,ble",
            ),
            (
                Command::UpdateBegin {
                    size: 300,
                    sha256: "00B8".into(),
                },
                "UPDATE BEGIN size=300 sha256=00B8",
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
                Command::CfgIn(InputSetup {
                    pin: 4,
                    pull: Pull::Up,
                    debounce_us: 500,
                    chaos: None,
                }),
                "CFG IN 4 pull=up debounce=500",
            ),
            (
                Command::CfgIn(InputSetup {
                    pin: 8,
                    pull: Pull::Up,
                    debounce_us: 20000,
                    chaos: Some(Level::Low),
                }),
                "CFG IN 8 pull=up debounce=20000 chaos=L",
            ),
            (
                Command::CfgOut(OutputSetup {
                    pin: 6,
                    off: Level::High,
                    chaos: true,
                }),
                "CFG OUT 6 off=H",
            ),
            (
                Command::CfgOut(OutputSetup {
                    pin: 5,
                    off: Level::Low,
                    chaos: false,
                }),
                "CFG OUT 5 off=L chaos=0",
            ),
            (Command::CfgEnd { id: "club2".into() }, "CFG END id=club2"),
            (Command::Start, "START"),
            (
                Command::Out(vec![(5, Level::High), (6, Level::Low)]),
                "OUT 5=H 6=L",
            ),
            (Command::Ping, "PING"),
            (Command::Io, "IO"),
            (Command::Bye, "BYE"),
        ];
        for (command, text) in cases {
            assert_eq!(command.words(), words(text));
        }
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
            device("E10 KEPT 4000000"),
            FromDevice::Event {
                seq: 10,
                event: Event::Kept { at: 4_000_000 }
            }
        );
        assert_eq!(
            device("E10 CAR 1 3 99"),
            FromDevice::Event {
                seq: 10,
                event: Event::Unknown(words("CAR 1 3 99"))
            }
        );
        for unreadable in [
            "IN 0 H 5",
            "IN 4 X 5",
            "IN 4 L",
            "LOST 4294967296 5",
            "KEPT soon",
        ] {
            assert_eq!(
                device(&format!("E11 {unreadable}")),
                FromDevice::Event {
                    seq: 11,
                    event: Event::Unreadable(words(unreadable))
                },
                "{unreadable}"
            );
        }
        assert_eq!(
            device("T 1520003 7"),
            FromDevice::Tick {
                at: 1_520_003,
                last: 7
            }
        );
        assert_eq!(
            device(r#"R13 ERR no_such_pin "no pin 70" x=1"#),
            FromDevice::Reply {
                id: 13,
                reply: Reply::Err {
                    code: "no_such_pin".into(),
                    text: Some("no pin 70".into()),
                    fields: vec!["x=1".into()],
                }
            }
        );
        assert_eq!(
            device("R1 ERR unsupported proto=2.0"),
            FromDevice::Reply {
                id: 1,
                reply: Reply::Err {
                    code: "unsupported".into(),
                    text: None,
                    fields: vec!["proto=2.0".into()],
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
    }

    #[test]
    fn hello_answers_are_read() {
        let fields = words(
            "proto=1.0 fw=0.1.0 board=esp32-s3 uid=7C1F0A93D2E4 name=Basement boot=5D21A7F0 \
             cfg=track2 last=17 trial=1",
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
                cfg: Some("track2".into()),
                last: 17,
                trial: Some(true),
            })
        );
        let none =
            Hello::from_fields(&words("proto=1.0 uid=AB boot=00000001 cfg=none last=0")).unwrap();
        assert_eq!((none.cfg, none.trial), (None, None));
        assert!(matches!(
            Hello::from_fields(&words("fw=1")),
            Err(HelloError::Malformed(_))
        ));
        // A firmware of the protocol before, with sessions.
        assert_eq!(
            Hello::from_fields(&words(
                "proto=1.0 uid=AB boot=00000001 cfg=none last=0 conn=1 \
                 session=0000000000000001 safe=0"
            )),
            Err(HelloError::OldFirmware)
        );
        assert!(
            Hello::from_fields(&words("proto=1.0 uid=AB boot=00000001 cfg=none last=01")).is_err()
        );
    }

    #[test]
    fn pins_caps_and_levels_are_read() {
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
        assert_eq!(
            Cap::from_words(&words("CAP update max=1024")),
            Some(Cap {
                name: "update".into(),
                fields: vec!["max=1024".into()]
            })
        );
        assert_eq!(level_line(&words("LEVEL 46 H")), Some((46, Level::High)));
        assert!(valid_token("sp-0A1b_2"));
        assert!(!valid_token("none"));
        assert!(!valid_token(""));
        assert!(!valid_token(&"a".repeat(33)));
    }
}
