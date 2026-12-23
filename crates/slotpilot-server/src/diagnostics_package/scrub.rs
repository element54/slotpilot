//! What must not leave the computer with the diagnostics package: secrets,
//! which are always taken out, and names and addresses, which become
//! placeholders if wished.

use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::ops::Range;
use std::sync::{LazyLock, Mutex};

use regex::{Regex, RegexSet};
use slotpilot_core::LockExt;

use super::device_names;
use super::names::{Names, overlap};

/// Stands where a secret was.
pub const REMOVED: &str = "<removed>";

/// Whom a placeholder stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// E.g. `Driver 1`.
    pub placeholder: String,
    /// Every name they go by.
    pub names: Vec<String>,
}

/// What the service knows that must not get out.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// Taken out always: the key of the guests' sign-up, the password of
    /// their Wi-Fi.
    pub secrets: Vec<String>,
    /// Drivers, users, teams and guests, the first to keep a name shared.
    pub people: Vec<Person>,
}

/// A piece of a text and what comes in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub range: Range<usize>,
    pub replacement: String,
}

/// Takes secrets, and names and addresses if wished, out of texts. The
/// same name or address becomes the same placeholder in all of them.
pub struct Scrubber {
    secrets: Vec<String>,
    /// `None`: names and addresses stay.
    names: Option<Names>,
    /// The numbers of the addresses seen, by their kind.
    numbers: Mutex<HashMap<&'static str, HashMap<String, usize>>>,
}

/// What a pattern finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A secret: the first group.
    Secret,
    /// A setting's or variable's value, up to the end of the line.
    SecretValue,
    Uuid,
    Mac,
    Uid,
    Ipv4,
    Ipv6,
    Host,
    Home,
}

/// The patterns in the order they count; the first group is what goes.
const PATTERNS: &[(Kind, &str)] = &[
    // An OSRP device's setting.
    (
        Kind::SecretValue,
        r"(?:^|[^0-9A-Za-z_])SET [0-9a-z_.]{1,32}=(.+)",
    ),
    // Anything called so. A `::` after it is Rust's.
    (
        Kind::SecretValue,
        r#"(?i)(?:passwor[dt]|passwd|passphrase|psk|secret|credentials?|authorization|cookie|(?:api|access|private|wifi|wpa|signup)[ _-]?key|token)[0-9a-z_-]{0,20}\\?["']?\s{0,2}(?:=>|=|:)(\s*[^:\s].*)"#,
    ),
    (Kind::Secret, r"(?i)(?:bearer|basic)\s+([0-9a-z+/=._-]{8,})"),
    (Kind::Secret, r"(?i)WIFI:([a-z]:.+)"),
    // The password in an address, and the key of a sign-up's link.
    (Kind::Secret, r#"://([^/\s@"']+)@"#),
    (Kind::Secret, r#"(?i)[?&#](?:key|code|t|k)=([^&\s"']+)"#),
    // Session and API tokens and their hashes; the hashes of passwords.
    (Kind::Secret, r"(?i)((?:sp_)?[0-9a-f]{64,}|sp_[0-9a-f]{6,})"),
    (Kind::Secret, r"(\$argon2\S*)"),
    (
        Kind::Uuid,
        r"([0-9A-Fa-f]{8}(?:-[0-9A-Fa-f]{4}){3}-[0-9A-Fa-f]{12})",
    ),
    (Kind::Mac, r"([0-9A-Fa-f]{2}(?:[:_-][0-9A-Fa-f]{2}){5})"),
    (
        Kind::Uid,
        r"(?i)(?:uid[^0-9a-z]{1,4}(?:some[^0-9a-z]{1,3})?|osrp (?:device )?|osrp-)([0-9a-f]{4,32})",
    ),
    (Kind::Uid, r"((?:[0-9A-F]{2}){6,16})"),
    (Kind::Ipv4, r"([0-9]{1,3}(?:\.[0-9]{1,3}){3})"),
    (
        Kind::Ipv6,
        r"([0-9A-Fa-f]{0,4}:[0-9A-Fa-f:]*:[0-9A-Fa-f:]*)",
    ),
    (
        Kind::Host,
        r#"(?i)[a-z][a-z0-9+.-]*://([^/\s:"'<>()\[\],;?#]+)"#,
    ),
    (
        Kind::Host,
        r"(?i)([a-z0-9_][a-z0-9_-]*(?:\.[a-z0-9_-]+)*\.(?:local|localdomain|lan|home|internal|intranet|home\.arpa|fritz\.box|speedport\.ip))",
    ),
    // The folder of a user, on Windows with spaces and perhaps escaped.
    (
        Kind::Home,
        r#"(?i)[a-z]:[\\/]{1,4}(?:users|documents and settings)[\\/]{1,4}([^\\/:"<>|\r\n]+)[\\/]"#,
    ),
    (
        Kind::Home,
        r#"(?i)(?:/home/|/users/|/run/media/|/media/|[a-z]:[\\/]{1,4}users[\\/]{1,4})([^\\/:"'<>|\s,;)]+)"#,
    ),
];

static ANY: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new(PATTERNS.iter().map(|(_, pattern)| pattern)).expect("the patterns are valid")
});
static EACH: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    PATTERNS
        .iter()
        .map(|(_, pattern)| Regex::new(pattern).expect("the patterns are valid"))
        .collect()
});

/// Hosts everyone uses, which tell nothing about the installation.
const PUBLIC_HOSTS: &[&str] = &[
    "localhost",
    "github.com",
    "api.github.com",
    "element54.github.io",
    "huggingface.co",
];

impl Scrubber {
    /// Without `replace_names`, only secrets are taken out.
    pub fn new(known: &Known, replace_names: bool) -> Scrubber {
        // As logged with their quotes escaped, too.
        let mut secrets: Vec<String> = known
            .secrets
            .iter()
            .filter(|secret| secret.len() >= 4)
            .flat_map(|secret| {
                let escaped = format!("{secret:?}");
                [secret.clone(), escaped[1..escaped.len() - 1].to_owned()]
            })
            .collect();
        secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        secrets.dedup();
        Scrubber {
            secrets,
            names: replace_names.then(|| {
                Names::new(
                    known
                        .people
                        .iter()
                        .map(|person| (person.placeholder.as_str(), person.names.as_slice())),
                )
            }),
            numbers: Mutex::default(),
        }
    }

    pub fn replaces_names(&self) -> bool {
        self.names.is_some()
    }

    /// The placeholder of an address: `<kind>-<number>`, counted from 1 in
    /// the order they are met.
    pub fn numbered(&self, kind: &'static str, address: &str) -> String {
        let mut numbers = self.numbers.lock_or_recover();
        let of_kind = numbers.entry(kind).or_default();
        let next = of_kind.len() + 1;
        let number = of_kind.entry(address.to_ascii_lowercase()).or_insert(next);
        format!("{kind}-{number}")
    }

    /// Learns the names of OSRP devices, so that they are replaced
    /// wherever they stand. One that a person has too stays theirs.
    pub fn learn(&mut self, names: &[String]) {
        let things: Vec<_> = names
            .iter()
            .map(|name| (name.clone(), self.device_name(name)))
            .collect();
        if let Some(names) = &mut self.names {
            names.extend(&things);
        }
    }

    fn device_name(&self, name: &str) -> String {
        let known = self.names.as_ref().and_then(|names| names.whole(name));
        known.map_or_else(|| self.numbered("device-name", name), str::to_owned)
    }

    /// What to replace in the line `line`, in order and without overlaps.
    /// Names count only from `names_from` on; `alone` says that the line
    /// is a text of its own, such as a profile's name.
    pub fn findings(&self, line: &str, names_from: usize, alone: bool) -> Vec<Finding> {
        let mut found: Vec<Finding> = Vec::new();
        for secret in &self.secrets {
            for (start, _) in line.match_indices(secret.as_str()) {
                add(&mut found, start..start + secret.len(), REMOVED.to_owned());
            }
        }
        if self.names.is_some() {
            for (range, name) in device_names::in_line(line) {
                add(&mut found, range, self.device_name(&name));
            }
        }
        for index in ANY.matches(line) {
            let kind = PATTERNS[index].0;
            let secret = matches!(kind, Kind::Secret | Kind::SecretValue);
            if !secret && self.names.is_none() {
                continue;
            }
            for captures in EACH[index].captures_iter(line) {
                let Some(group) = captures.get(1) else {
                    continue;
                };
                // Not numbered if it goes with something else.
                let taken = found.iter().any(|f| overlap(&f.range, &group.range()));
                if taken && !secret {
                    continue;
                }
                if let Some(finding) = self.judge(kind, line, group.range(), names_from) {
                    add(&mut found, finding.range, finding.replacement);
                }
            }
        }
        if let Some(names) = &self.names {
            found.sort_by_key(|finding| finding.range.start);
            let mut from = names_from;
            let mut people = Vec::new();
            for end in found
                .iter()
                .map(|finding| finding.range.clone())
                .chain(std::iter::once(line.len()..line.len()))
            {
                if from < end.start {
                    people.extend(names.find(line, from..end.start, alone));
                }
                from = from.max(end.end);
            }
            found.extend(people.into_iter().map(|(range, placeholder)| Finding {
                range,
                replacement: placeholder.to_owned(),
            }));
        }
        found.sort_by_key(|finding| finding.range.start);
        found
    }

    /// Whether what a pattern found is what it looks like, and what comes
    /// in its place.
    fn judge(
        &self,
        kind: Kind,
        line: &str,
        range: Range<usize>,
        message_from: usize,
    ) -> Option<Finding> {
        let text = &line[range.clone()];
        let before = line[..range.start].chars().next_back();
        let after = line[range.end..].chars().next();
        let bounded = |c: Option<char>| !c.is_some_and(|c| c.is_ascii_alphanumeric());
        let is_bounded = bounded(before) && bounded(after);
        let finding = |replacement: String| {
            Some(Finding {
                range: range.clone(),
                replacement,
            })
        };
        match kind {
            Kind::Secret => finding(REMOVED.to_owned()),
            // The part of the program that logs may be called so.
            Kind::SecretValue if range.start < message_from => None,
            Kind::SecretValue => {
                let value = text.trim_start();
                if matches!(value, "<redacted>" | "None" | "None,") || value.is_empty() {
                    return None;
                }
                Some(Finding {
                    range: range.end - value.len()..range.end,
                    replacement: REMOVED.to_owned(),
                })
            }
            Kind::Uuid => is_bounded
                .then(|| finding(self.numbered("id", text)))
                .flatten(),
            Kind::Mac => is_bounded
                .then(|| finding(self.numbered("mac", &text.replace(['_', '-'], ":"))))
                .flatten(),
            Kind::Uid => {
                let named = line[..range.start].to_ascii_lowercase();
                let named = named.ends_with(|c: char| !c.is_ascii_alphanumeric())
                    && ["uid", "osrp"].iter().any(|word| named.contains(word));
                let mixed = text.bytes().any(|b| b.is_ascii_digit())
                    && text.bytes().any(|b| b.is_ascii_alphabetic());
                let digits = text.bytes().any(|b| b.is_ascii_digit());
                (is_bounded && (mixed || (named && digits)))
                    .then(|| finding(self.numbered("device", text)))
                    .flatten()
            }
            Kind::Ipv4 => {
                let ip: Ipv4Addr = text.parse().ok()?;
                let public = ip.is_loopback() || ip.is_unspecified();
                (is_bounded && !public)
                    .then(|| finding(self.numbered("ip", text)))
                    .flatten()
            }
            Kind::Ipv6 => {
                // A colon may follow the address.
                let text = match text.strip_suffix(':') {
                    Some(shorter) if !text.ends_with("::") => shorter,
                    _ => text,
                };
                let ip: Ipv6Addr = text.parse().ok()?;
                // Those in use: global, local and multicast. A path of Rust
                // such as `a::b` reads as one of the others.
                let used = matches!(ip.segments()[0], 0x2000..=0x3fff | 0xfc00..=0xffff);
                (is_bounded && used && after != Some('.')).then(|| Finding {
                    range: range.start..range.start + text.len(),
                    replacement: self.numbered("ip", &ip.to_string()),
                })
            }
            Kind::Host => {
                let host = text.trim_end_matches('.').to_ascii_lowercase();
                let is_ip = host.parse::<Ipv4Addr>().is_ok();
                let service = host.starts_with('_') || host == "osrp._tcp.local";
                if is_ip || service || PUBLIC_HOSTS.contains(&host.as_str()) {
                    return None;
                }
                bounded(after)
                    .then(|| finding(self.numbered("host", &host)))
                    .flatten()
            }
            Kind::Home => finding("home-user".to_owned()),
        }
    }

    /// `line`, scrubbed.
    pub fn line(&self, line: &str) -> String {
        self.applied(line, 0, false)
    }

    /// A text of its own, such as a profile's name, scrubbed.
    pub fn value(&self, text: &str) -> String {
        self.applied(text, 0, true)
    }

    fn applied(&self, line: &str, names_from: usize, alone: bool) -> String {
        let mut out = String::with_capacity(line.len());
        let mut from = 0;
        for finding in self.findings(line, names_from, alone) {
            out.push_str(&line[from..finding.range.start]);
            out.push_str(&finding.replacement);
            from = finding.range.end;
        }
        out.push_str(&line[from..]);
        out
    }

    /// A log of the service, scrubbed line by line. The time, the level
    /// and the part of the program at a line's beginning stay.
    pub fn log(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let content = line.trim_end_matches(['\n', '\r']);
            out.push_str(&self.applied(content, message_start(content), false));
            out.push_str(&line[content.len()..]);
        }
        out
    }
}

/// Adds a finding. One that reaches into others found before is merged
/// with them if it is a secret, and left to them otherwise.
fn add(found: &mut Vec<Finding>, mut range: Range<usize>, replacement: String) {
    if found.iter().any(|other| overlap(&other.range, &range)) {
        if replacement != REMOVED {
            return;
        }
        found.retain(|other| {
            let reaches_in = overlap(&other.range, &range);
            if reaches_in {
                range = range.start.min(other.range.start)..range.end.max(other.range.end);
            }
            !reaches_in
        });
    }
    found.push(Finding { range, replacement });
}

/// Where the message of a line of the service's log begins: after the
/// time, the level and the target; 0 if it has none of these.
fn message_start(line: &str) -> usize {
    static HEAD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T\S+\s+(?:ERROR|WARN|INFO|DEBUG|TRACE)\s+[0-9A-Za-z_:.-]+: ")
            .expect("the pattern is valid")
    });
    HEAD.find(line).map_or(0, |head| head.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn known() -> Known {
        let person = |placeholder: &str, names: &[&str]| Person {
            placeholder: placeholder.to_owned(),
            names: names.iter().map(|name| (*name).to_owned()).collect(),
        };
        Known {
            secrets: vec!["race \"night\" 24".to_owned(), "k7Qx2".to_owned()],
            people: vec![
                person("User 1", &["Bert"]),
                person("Driver 1", &["Anna", "Muster", "Anna Muster", "ERR"]),
            ],
        }
    }

    fn both() -> [Scrubber; 2] {
        [true, false].map(|replace| Scrubber::new(&known(), replace))
    }

    #[test]
    fn secrets_never_stay() {
        for scrubber in both() {
            for (line, secret) in [
                (format!("cookie {TOKEN} seen"), TOKEN),
                (format!("Authorization: Bearer sp_{TOKEN}"), TOKEN),
                (format!("token sp_{}", &TOKEN[..20]), &TOKEN[..20]),
                (
                    "OSRP: no response to SET wifi_password=\"open sesame\"".to_owned(),
                    "sesame",
                ),
                ("SET ap_code=geheim7".to_owned(), "geheim7"),
                ("plugin: apiKey: \"abc-1\"".to_owned(), "abc-1"),
                ("Settings { password: Some(\"x y z\") }".to_owned(), "x y z"),
                ("{\"wifi_password\":\"hunter\"}".to_owned(), "hunter"),
                ("Passwort = geheim".to_owned(), "geheim"),
                ("hash $argon2id$v=19$m=1$c2FsdA$aGFzaA".to_owned(), "c2FsdA"),
                ("join WIFI:T:WPA;S:Club;P:hunter2;;".to_owned(), "hunter2"),
                ("http://track.local/signup?key=abcdef".to_owned(), "abcdef"),
                (
                    "from https://me:mypass@voices.example/".to_owned(),
                    "mypass",
                ),
                ("the key k7Qx2 closed".to_owned(), "k7Qx2"),
                ("joined with race \"night\" 24!".to_owned(), "night"),
                (format!("{:?}", "joined with race \"night\" 24!"), "night"),
            ] {
                for text in [
                    scrubber.line(&line),
                    scrubber.log(&format!("2026-12-23T10:00:00.1Z DEBUG a::b: {line}\n")),
                ] {
                    assert!(!text.contains(secret), "{line} -> {text}");
                    assert!(text.contains(REMOVED), "{line} -> {text}");
                }
            }
        }
    }

    #[test]
    fn what_only_sounds_like_a_secret_stays() {
        for scrubber in both() {
            let line = "2026-12-23T10:00:00Z  INFO slotpilot_server::token_api: made";
            assert_eq!(scrubber.log(line), line);
            for line in [
                "at slotpilot_server::auth::token::check",
                "OSRP: no response to SET wifi_password=<redacted>",
                "R1 SETTING wifi_password secret max=63 empty=0 restart=1",
                "an invalid token was refused",
            ] {
                assert_eq!(scrubber.line(line), line);
                assert_eq!(scrubber.log(line), line);
            }
        }
    }

    #[test]
    fn addresses_become_numbered_placeholders() {
        let [scrubber, keeps] = both();
        for (line, expected) in [
            ("from 192.168.1.20:5000", "from ip-1:5000"),
            ("at 10.0.0.7, again 192.168.1.20.", "at ip-2, again ip-1."),
            ("at fe80::1a2b:3c4d: refused", "at ip-3: refused"),
            ("http://[2001:db8::5]:80", "http://[ip-4]:80"),
            (
                "127.0.0.1 [::1]:80 0.0.0.0 localhost",
                "127.0.0.1 [::1]:80 0.0.0.0 localhost",
            ),
            ("hci0/dev_AA_BB_CC_DD_EE_0F", "hci0/dev_mac-1"),
            ("aa:bb:cc:dd:ee:0f gone", "mac-1 gone"),
            ("usb-Unit_7C:1F:0A:93:D2:E4-if00", "usb-Unit_mac-2-if00"),
            ("3f2504e0-4f89-41d3-9a0c-0305e82c3301", "id-1"),
            ("(uid 7C1F0A93D2E4), firmware", "(uid device-1), firmware"),
            ("uid: Some(\"7C1F0A93D2E4\")", "uid: Some(\"device-1\")"),
            (
                "OSRP device 7C1F0A93D2E4: kept",
                "OSRP device device-1: kept",
            ),
            ("osrp-7c1f0a93d2e4.local.", "osrp-device-1.local."),
            ("open http://clubpc:8080/x", "open http://host-1:8080/x"),
            ("CLUBPC.local and box.fritz.box", "host-2 and host-3"),
            ("https://github.com/a", "https://github.com/a"),
            ("/home/anna/.config", "/home/home-user/.config"),
            (
                "C:\\Users\\Anna Muster\\AppData",
                "C:\\Users\\home-user\\AppData",
            ),
            (
                "\"C:\\\\Users\\\\Anna Muster\\\\x\"",
                "\"C:\\\\Users\\\\home-user\\\\x\"",
            ),
            ("/Users/anna", "/Users/home-user"),
            // Neither versions, times nor paths of Rust.
            (
                "0.2.0 at 19:39:54, a::b, inputs 0xff",
                "0.2.0 at 19:39:54, a::b, inputs 0xff",
            ),
        ] {
            assert_eq!(scrubber.line(line), expected);
            assert_eq!(keeps.line(line), line);
        }
    }

    #[test]
    fn a_line_of_the_log_keeps_its_beginning() {
        let [scrubber, keeps] = both();
        let log = "2026-12-23T10:00:00.123456Z  INFO bert::err: Bert logged in from 10.0.0.7\r\n\
                   no head: Anna\n\nlast ERR";
        assert_eq!(
            scrubber.log(log),
            "2026-12-23T10:00:00.123456Z  INFO bert::err: User 1 logged in from ip-1\r\n\
             no head: Driver 1\n\nlast ERR"
        );
        assert_eq!(keeps.log(log), log);
    }

    #[test]
    fn a_device_keeps_its_placeholder_wherever_its_name_stands() {
        let [mut scrubber, mut keeps] = both();
        let learnt = ["Wave123", "Box", "Lab", "Anna", "Keller West"].map(str::to_owned);
        scrubber.learn(&learnt);
        keeps.learn(&learnt);
        for (line, expected) in [
            (
                "[simulator] connected: esp32-s3-8di-8ro \"Wave123\", uid 7C1F0A93D2E4, firmware 0.1.0",
                "[simulator] connected: esp32-s3-8di-8ro \"device-name-1\", uid device-1, firmware 0.1.0",
            ),
            ("the wave123 is back", "the device-name-1 is back"),
            // Words of the logs only on their own, short ones not in lower case.
            (
                "OSRP: a box \"Box\" (uid 7C1F0A93D2E4)",
                "OSRP: a box \"device-name-2\" (uid device-1)",
            ),
            ("Lab and lab", "device-name-3 and lab"),
            // A driver's name stays the driver's.
            (
                "OSRP device 7C1F0A93D2E4: named \"Anna\"",
                "OSRP device device-1: named \"Driver 1\"",
            ),
            // Only the whole name counts.
            ("keller-west, Keller", "device-name-4, Keller"),
            (
                "connected: esp32 \"\", uid 7C1F0A93D2E4",
                "connected: esp32 \"\", uid device-1",
            ),
            // Not learnt before.
            (
                "OSRP device 7C1F0A93D2E4: named \"a \\\"b\\\" Ünit\"",
                "OSRP device device-1: named \"device-name-5\"",
            ),
        ] {
            assert_eq!(scrubber.line(line), expected);
            assert_eq!(keeps.line(line), line);
        }
    }

    #[test]
    fn a_text_of_its_own_is_a_name_where_a_word_is_not() {
        let [scrubber, _] = both();
        assert_eq!(scrubber.value("err"), "Driver 1");
        assert_eq!(scrubber.line("err"), "err");
        assert_eq!(scrubber.value("Annas Keller"), "Driver 1s Keller");
    }
}
