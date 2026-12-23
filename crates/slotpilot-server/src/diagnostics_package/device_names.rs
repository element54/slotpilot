//! The names OSRP devices were given, where the logs tell them. A device
//! may be gone or renamed since, so its name is taken from the log itself.
//! A log line that tells a device's name in another way needs a form here.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::LazyLock;

use regex::{Regex, RegexSet};

/// How a line of the logs tells a device's name: the first group, written
/// as Rust writes a text for debugging.
const FORMS: &[&str] = &[
    // `connected: <board> "<name>", uid …` in the connector log, and
    // `OSRP: <board> "<name>" (uid …)` in the service's.
    r#""((?:[^"\\]|\\.)+)"(?:, | \()uid "#,
    // Renamed.
    r#"OSRP device \S+: named "((?:[^"\\]|\\.)+)""#,
    // Found over Bluetooth.
    r#"Advertised \{ id: "(?:[^"\\]|\\.)*", name: Some\("(?:OSRP )?((?:[^"\\]|\\.)+)"\)"#,
    // Found on the network, and gone from it. mDNS numbers those of the
    // same name.
    r#"fullname: "(?:OSRP )?((?:[^"\\]|\\.)+?)(?: \([0-9]+\))?\._osrp\._tcp"#,
    r#"Announcement \{.*"name": "((?:[^"\\]|\\.)+)""#,
    r"OSRP: (?:OSRP )?(.+?)(?: \([0-9]+\))?\._osrp\._tcp\S* is gone",
    // A device's own line, given because it cannot be read.
    r#"\bname=\\"(.+?)\\""#,
];

static ANY: LazyLock<RegexSet> =
    LazyLock::new(|| RegexSet::new(FORMS).expect("the patterns are valid"));
static EACH: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    FORMS
        .iter()
        .map(|form| Regex::new(form).expect("the patterns are valid"))
        .collect()
});

/// The names in `line`: where each stands and how it reads.
pub fn in_line(line: &str) -> Vec<(Range<usize>, String)> {
    ANY.matches(line)
        .into_iter()
        .flat_map(|index| EACH[index].captures_iter(line))
        .filter_map(|captures| captures.get(1))
        .map(|group| (group.range(), unescaped(group.as_str()).into_owned()))
        .filter(|(_, name)| !name.trim().is_empty() && !is_uid(name))
        .collect()
}

/// A device without a name goes by its uid.
fn is_uid(name: &str) -> bool {
    name.len() >= 8 && name.len().is_multiple_of(2) && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A text without the escapes Rust writes for debugging.
fn unescaped(text: &str) -> Cow<'_, str> {
    if !text.contains('\\') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let code = rest
            .strip_prefix("u{")
            .and_then(|code| code.split_once('}'))
            .and_then(|(code, after)| {
                let c = u32::from_str_radix(code, 16).ok()?;
                Some((char::from_u32(c)?, after))
            });
        if let Some((c, after)) = code {
            out.push(c);
            rest = after;
        } else if let Some(c) = rest.chars().next() {
            out.push(match c {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '0' => '\0',
                other => other,
            });
            rest = &rest[c.len_utf8()..];
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(line: &str) -> Vec<String> {
        let found = in_line(line);
        found.into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn every_line_that_tells_a_name_is_known() {
        for name in [
            "Wave123",
            "Zoë's Büchse",
            "a \"b\" \\ c",
            "zero\u{200b}width",
            "★",
        ] {
            for line in [
                format!("[x] connected: esp32-s3 {name:?}, uid 7C1F0A93, firmware 0.1.0, OSRP 1.0"),
                format!("[x] connected already: esp32 {name:?}, uid 7C1F0A93, firmware 0.1.0"),
                format!("OSRP: esp32-s3 {name:?} (uid 7C1F0A93), firmware 0.1.0, protocol 1.0"),
                format!("OSRP device 7C1F0A93: named {name:?}"),
                format!(
                    "OSRP: Bluetooth peripherals with the service: [Advertised {{ id: \"hci0/a\", \
                     name: Some({:?}), uid: Some(\"7C1F0A93\") }}]",
                    format!("OSRP {name}")
                ),
            ] {
                assert_eq!(names(&line), [name], "{line}");
            }
        }
    }

    #[test]
    fn names_on_the_network_are_known() {
        let found = "OSRP: found Announcement { fullname: \"OSRP Wave 1 (2)._osrp._tcp.local.\", \
                     host: \"osrp-7c1f.local.\", port: 1, addresses: [], \
                     txt: {\"board\": \"x\", \"name\": \"Wave 1\", \"uid\": \"7C1F\"} }";
        assert_eq!(names(found), ["Wave 1", "Wave 1"]);
        let gone = "OSRP: OSRP Wave 1._osrp._tcp.local. is gone";
        assert_eq!(names(gone), ["Wave 1"]);
        assert_eq!(
            names(r#"no HELLO: "R1 OK name=\"Wave 1\" boot=""#),
            ["Wave 1"]
        );
    }

    #[test]
    fn no_name_is_none() {
        for line in [
            "connected: esp32-s3 \"\", uid 7C1F0A93, firmware 0.1.0",
            "OSRP: OSRP 7C1F0A93._osrp._tcp.local. is gone",
            "Control Unit: Bluetooth peripherals: [Found { id: \"a\", name: Some(\"x\") }]",
        ] {
            assert_eq!(names(line), [""; 0]);
        }
    }

    /// The forms above follow these types; a new field or another order
    /// would hide the names.
    #[test]
    fn found_devices_are_logged_as_expected() {
        use slotpilot_cc_osrp as osrp;
        let advertised = osrp::ble::Advertised {
            id: "a".to_owned(),
            name: Some("OSRP Wave".to_owned()),
            uid: None,
        };
        assert_eq!(names(&format!("{:?}", [advertised])), ["Wave"]);
        let announcement = osrp::discovery::Announcement {
            fullname: "OSRP Wave._osrp._tcp.local.".to_owned(),
            host: "h".to_owned(),
            port: 1,
            addresses: Vec::new(),
            txt: [("name".to_owned(), "Wave".to_owned())].into(),
        };
        assert_eq!(names(&format!("{announcement:?}")), ["Wave", "Wave"]);
    }
}
