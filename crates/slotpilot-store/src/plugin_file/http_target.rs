//! The addresses a plugin may send HTTP requests to, as its manifest names
//! them (`plugin.http`), and whether an address asked for is one of them.
//!
//! A target is an address of `http` or `https` with a host, maybe a port,
//! and a path: `https://hooks.example.net/api/webhooks/` (any path below,
//! as it ends with `/`) or `http://{lamp_host}/json/state` (that path only,
//! on the host a text setting of the plugin names). An address asked for
//! is allowed if its scheme, host and port are the target's exactly, and
//! its path is the target's or, for a target ending with `/`, lies below
//! it: a prefix ends at a segment's boundary, so `/api/webhooks/` never
//! allows `/api/webhooksevil`.
//!
//! Neither may hide anything: no user name or password, no `\`, and in
//! the target no `%`, query or fragment. An address asked for is compared
//! by its normalised path (percent-encoded letters, digits and `-._~`
//! decoded) and refused if any of its segments is empty (`//`), `.` or
//! `..` in any spelling (`%2e`), or holds an encoded `/` or `\`: such a
//! path is never resolved, so a server cannot read it otherwise.
//!
//! This version of SlotPilot reads targets, but refuses a plugin that
//! names any (it sends no requests for plugins yet).

use std::fmt;

use serde::{Serialize, Serializer};

use crate::form::is_key;

/// A target as a plugin names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpTarget {
    /// As written in the manifest.
    text: String,
    secure: bool,
    host: TargetHost,
    /// The port given; the scheme's default if `None`.
    port: Option<u16>,
    /// From `/`, without `%`, dot segments or empty segments.
    path: String,
}

/// The host of a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetHost {
    /// A host name or an IPv4 address, in lower case.
    Name(String),
    /// `{key}`: the host, maybe with a port, of the plugin's text setting
    /// `key`.
    Setting(String),
}

impl fmt::Display for HttpTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl Serialize for HttpTarget {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

/// Whether `host` is a host name or an IPv4 address: labels of 1 to 63 of
/// `a-z 0-9 -`, not starting or ending with `-`, at most 253 in all.
fn is_host(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// A host and maybe a port (`host:8080`), the host in lower case.
fn host_and_port(text: &str) -> Option<(String, Option<u16>)> {
    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) => {
            let digits = !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit());
            let port = port
                .parse::<u16>()
                .ok()
                .filter(|port| digits && *port > 0)?;
            (host, Some(port))
        }
        None => (text, None),
    };
    let host = host.to_ascii_lowercase();
    is_host(&host).then_some((host, port))
}

/// Whether `byte` may stand in a target's path as it is: unreserved,
/// sub-delimiters, `:`, `@` and `/`.
fn is_path_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/".contains(&byte)
}

fn default_port(secure: bool) -> u16 {
    if secure { 443 } else { 80 }
}

/// Whether `byte` is unreserved (RFC 3986), so its percent-encoding means
/// the same as the byte itself.
fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~".contains(&byte)
}

/// The path of an address asked for, normalised; `None` if it is to be
/// refused (see the module).
fn normalised_path(path: &str) -> Option<String> {
    if path.is_empty() {
        return Some("/".into());
    }
    if path.contains('\\') {
        return None;
    }
    let segments: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
    let last = segments.len() - 1;
    let mut normal = String::with_capacity(path.len());
    for (index, segment) in segments.into_iter().enumerate() {
        normal.push('/');
        if segment.is_empty() && index != last {
            return None;
        }
        let bytes = segment.as_bytes();
        let mut decoded = String::with_capacity(segment.len());
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] != b'%' {
                decoded.push(char::from(bytes[at]));
                at += 1;
                continue;
            }
            let hex = segment.get(at + 1..at + 3)?;
            let byte = u8::from_str_radix(hex, 16).ok()?;
            if byte == b'/' || byte == b'\\' {
                return None;
            }
            if is_unreserved(byte) {
                decoded.push(char::from(byte));
            } else {
                decoded.push_str(&format!("%{byte:02X}"));
            }
            at += 3;
        }
        if decoded == "." || decoded == ".." {
            return None;
        }
        normal.push_str(&decoded);
    }
    Some(normal)
}

impl HttpTarget {
    /// Reads a target; the error says why it is none.
    pub fn parse(text: &str) -> Result<HttpTarget, String> {
        let (secure, rest) = if let Some(rest) = text.strip_prefix("https://") {
            (true, rest)
        } else if let Some(rest) = text.strip_prefix("http://") {
            (false, rest)
        } else {
            return Err("is no address starting with http:// or https://".into());
        };
        let Some(slash) = rest.find('/') else {
            return Err("names no path: end it with / for every path of the host".into());
        };
        let (authority, path) = rest.split_at(slash);
        if authority.contains('@') {
            return Err("has a user name or password".into());
        }
        let host = if let Some(key) = authority
            .strip_prefix('{')
            .and_then(|inner| inner.strip_suffix('}'))
        {
            if !is_key(key) {
                return Err(format!("{{{key}}} names no setting's key"));
            }
            (TargetHost::Setting(key.to_owned()), None)
        } else if authority.contains(['{', '}']) {
            return Err("a {setting} stands only for the whole host, without a port".into());
        } else {
            let (host, port) = host_and_port(authority)
                .ok_or("has no host name or IPv4 address, with maybe a port, as its host")?;
            (TargetHost::Name(host), port)
        };
        if path.contains(['{', '}']) {
            return Err("a {setting} stands only for the whole host".into());
        }
        if path.contains(['%', '?', '#']) {
            return Err("has %, a query or a fragment in its path".into());
        }
        if !path.bytes().all(is_path_byte) {
            return Err("has characters in its path that an address must encode".into());
        }
        let segments: Vec<&str> = path[1..].split('/').collect();
        let last = segments.len() - 1;
        for (index, segment) in segments.into_iter().enumerate() {
            if segment == "." || segment == ".." {
                return Err("has . or .. in its path".into());
            }
            if segment.is_empty() && index != last {
                return Err("has // in its path".into());
            }
        }
        Ok(HttpTarget {
            text: text.to_owned(),
            secure,
            host: host.0,
            port: host.1,
            path: path.to_owned(),
        })
    }

    /// The key of the text setting that names the host, if one does.
    pub fn setting(&self) -> Option<&str> {
        match &self.host {
            TargetHost::Setting(key) => Some(key),
            TargetHost::Name(_) => None,
        }
    }

    /// Whether the target allows `url`. `setting` gives the value of the
    /// plugin's text setting by key, for a target whose host is one: a host
    /// and maybe a port (`192.168.1.20:8080`); one of another form, or
    /// none, allows nothing.
    pub fn allows(&self, url: &str, setting: impl Fn(&str) -> Option<String>) -> bool {
        let rest = if self.secure {
            url.strip_prefix("https://")
        } else {
            url.strip_prefix("http://")
        };
        let Some(rest) = rest else {
            return false;
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, rest) = rest.split_at(end);
        if authority.contains('@') {
            return false;
        }
        let Some((host, port)) = host_and_port(authority) else {
            return false;
        };
        let default = default_port(self.secure);
        let wanted = match &self.host {
            TargetHost::Name(name) => (name.clone(), self.port.unwrap_or(default)),
            TargetHost::Setting(key) => {
                match setting(key)
                    .as_deref()
                    .map(str::trim)
                    .and_then(host_and_port)
                {
                    Some((name, port)) => (name, port.unwrap_or(default)),
                    None => return false,
                }
            }
        };
        if (host, port.unwrap_or(default)) != wanted {
            return false;
        }
        let path = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
        let Some(path) = normalised_path(path) else {
            return false;
        };
        if self.path.ends_with('/') {
            path.starts_with(&self.path)
        } else {
            path == self.path
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(text: &str) -> HttpTarget {
        HttpTarget::parse(text).unwrap()
    }

    fn no_setting(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn targets_are_addresses_with_a_host_and_a_path() {
        for text in [
            "https://hooks.example.net/api/webhooks/",
            "http://{lamp_host}/json/state",
            "http://192.168.1.20:8080/",
            "https://Example.NET/a:b@c/d;e=f",
        ] {
            assert_eq!(target(text).to_string(), text);
        }
        assert_eq!(target("http://{lamp_host}/x").setting(), Some("lamp_host"));
        assert_eq!(target("http://lamp/x").setting(), None);
    }

    #[test]
    fn targets_hide_nothing() {
        for text in [
            "ftp://example.net/",
            "https://example.net",
            "https://user:secret@example.net/",
            "https://@example.net/",
            "https://example.net/a/../b",
            "https://example.net/a/./b",
            "https://example.net/a//b",
            "https://example.net/%2e%2e/b",
            "https://example.net/a%2Fb",
            "https://example.net/a?b=c",
            "https://example.net/a#b",
            "https://example.net/a b",
            "https://example.net/a\\b",
            "https://exa_mple.net/",
            "https://example.net:0/",
            "https://example.net:99999/",
            "https://[::1]/",
            "http://{lamp_host}.example.net/",
            "http://{lamp_host}:8080/",
            "http://{Lamp}/",
            "http://lamp/{path}",
        ] {
            assert!(HttpTarget::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_prefix_ends_at_a_segments_boundary() {
        let hooks = target("https://hooks.example.net/api/webhooks/");
        for url in [
            "https://hooks.example.net/api/webhooks/1/abc",
            "https://hooks.example.net/api/webhooks/",
            "https://HOOKS.example.net:443/api/webhooks/1?wait=true",
            "https://hooks.example.net/api/%77ebhooks/1",
        ] {
            assert!(hooks.allows(url, no_setting), "{url}");
        }
        for url in [
            "https://hooks.example.net/api/webhooks",
            "https://hooks.example.net/api/webhooksevil/1",
            "https://hooks.example.net/api/other",
            "http://hooks.example.net/api/webhooks/1",
            "https://hooks.example.net:8443/api/webhooks/1",
            "https://hooks.example.net.evil.net/api/webhooks/1",
            "https://evil.net/hooks.example.net/api/webhooks/1",
            "https://hooks.example.net@evil.net/api/webhooks/1",
            "https://user@hooks.example.net/api/webhooks/1",
        ] {
            assert!(!hooks.allows(url, no_setting), "{url}");
        }
        let exact = target("http://lamp.local/json/state");
        assert!(exact.allows("http://lamp.local/json/state", no_setting));
        assert!(exact.allows("http://lamp.local:80/json/state?x=1", no_setting));
        assert!(!exact.allows("http://lamp.local/json/state/", no_setting));
        assert!(!exact.allows("http://lamp.local/json/states", no_setting));
    }

    #[test]
    fn a_path_is_compared_normalised_and_never_resolved() {
        let hooks = target("https://hooks.example.net/api/webhooks/");
        for url in [
            "https://hooks.example.net/api/webhooks/../../admin",
            "https://hooks.example.net/api/webhooks/%2e%2e/%2E%2E/admin",
            "https://hooks.example.net/api/webhooks/.%2e/admin",
            "https://hooks.example.net/api/webhooks/./1",
            "https://hooks.example.net/api/webhooks//1",
            "https://hooks.example.net/api/webhooks/a%2F..%2F..",
            "https://hooks.example.net/api/webhooks/a%5c..",
            "https://hooks.example.net/api/webhooks/a\\..",
            "https://hooks.example.net/api/webhooks/%zz",
            "https://hooks.example.net/api/webhooks/%2",
        ] {
            assert!(!hooks.allows(url, no_setting), "{url}");
        }
        assert_eq!(
            normalised_path("/a/%7e%41b/%3a").as_deref(),
            Some("/a/~Ab/%3A")
        );
        assert_eq!(normalised_path("").as_deref(), Some("/"));
    }

    #[test]
    fn a_setting_names_the_whole_host() {
        let lamp = target("http://{lamp_host}/json/state");
        let at = |value: &'static str| move |key: &str| (key == "lamp_host").then(|| value.into());
        assert!(lamp.allows("http://192.168.1.20/json/state", at("192.168.1.20")));
        assert!(lamp.allows("http://lamp.local:8080/json/state", at(" lamp.local:8080 ")));
        assert!(!lamp.allows("http://lamp.local/json/state", at("lamp.local:8080")));
        assert!(!lamp.allows("http://evil.net/json/state", at("lamp.local")));
        for value in [
            "",
            "lamp.local/x",
            "user@lamp.local",
            "http://lamp.local",
            "a b",
        ] {
            assert!(
                !lamp.allows("http://lamp.local/json/state", at(value)),
                "{value}"
            );
        }
        assert!(!lamp.allows("http://lamp.local/json/state", no_setting));
    }
}
