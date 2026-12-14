//! Whether a SlotPilot service answers at an address, whoever started it.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;

/// It is on this machine, so it answers soon or not at all.
const WAIT: Duration = Duration::from_secs(2);
/// More than the answer ever is.
const MAX_ANSWER: u64 = 64 * 1024;

/// Where a service that listens on `listen` is reached from this machine.
fn local(listen: SocketAddr) -> SocketAddr {
    let ip = match listen.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
        IpAddr::V6(ip) if ip.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
        ip => ip,
    };
    SocketAddr::new(ip, listen.port())
}

/// The version of the SlotPilot service in an HTTP answer to
/// `GET /api/about`; `None` if it is something else's.
fn version_in(answer: &str) -> Option<String> {
    let (head, body) = answer.split_once("\r\n\r\n")?;
    if head.lines().next()?.split(' ').nth(1)? != "200" {
        return None;
    }
    let about: serde_json::Value = serde_json::from_str(body).ok()?;
    let repository = about["repository"].as_str()?;
    repository
        .contains("slotpilot")
        .then(|| about["version"].as_str().map(str::to_owned))?
}

/// The version of the service that listens on `listen`, if one answers.
pub fn service_at(listen: SocketAddr) -> Option<String> {
    // Port 0 asks the system for any free one: nothing listens there yet.
    if listen.port() == 0 {
        return None;
    }
    let mut stream = TcpStream::connect_timeout(&local(listen), WAIT).ok()?;
    stream.set_read_timeout(Some(WAIT)).ok()?;
    stream.set_write_timeout(Some(WAIT)).ok()?;
    // HTTP 1.0: the answer comes whole and ends with the connection.
    write!(
        stream,
        "GET /api/about HTTP/1.0\r\nHost: localhost\r\nAccept: application/json\r\n\r\n"
    )
    .ok()?;
    let mut answer = String::new();
    stream.take(MAX_ANSWER).read_to_string(&mut answer).ok()?;
    version_in(&answer)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    const ABOUT: &str = "HTTP/1.0 200 OK\r\ncontent-type: application/json\r\n\r\n\
        {\"version\":\"0.1.0\",\"commit\":null,\
        \"repository\":\"https://github.com/element54/slotpilot\"}";

    #[test]
    fn only_slotpilot_counts() {
        assert_eq!(version_in(ABOUT).as_deref(), Some("0.1.0"));
        assert_eq!(version_in(&ABOUT.replace("200 OK", "404 Not Found")), None);
        assert_eq!(version_in("HTTP/1.0 200 OK\r\n\r\n<html>"), None);
        assert_eq!(
            version_in("HTTP/1.0 200 OK\r\n\r\n{\"version\":\"1\"}"),
            None
        );
        assert_eq!(version_in("SSH-2.0-OpenSSH"), None);
    }

    #[test]
    fn asks_on_this_machine() {
        for (listen, asked) in [
            ("0.0.0.0:8080", "127.0.0.1:8080"),
            ("[::]:8080", "[::1]:8080"),
            ("192.168.1.20:80", "192.168.1.20:80"),
        ] {
            assert_eq!(local(listen.parse().unwrap()).to_string(), asked);
        }
    }

    #[test]
    fn finds_a_service_that_answers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 512];
            let length = stream.read(&mut request).unwrap();
            assert!(request[..length].starts_with(b"GET /api/about "));
            stream.write_all(ABOUT.as_bytes()).unwrap();
        });
        assert_eq!(service_at(addr).as_deref(), Some("0.1.0"));
        // Closed since.
        assert_eq!(service_at(addr), None);
    }
}
