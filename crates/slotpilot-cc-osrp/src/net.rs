//! OSRP over TCP: connecting to a device at an address.

use std::io;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::device::OpenError;

/// How long one attempt to connect to an address may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// How long the lookup of a name may take when going on after a break.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(3);

/// Connects to the first of `addresses` that answers.
pub fn connect(addresses: &[SocketAddr]) -> Result<TcpStream, OpenError> {
    connect_until(addresses, None)
}

/// As [`connect`], but gives up at `until` if given.
pub fn connect_until(
    addresses: &[SocketAddr],
    until: Option<Instant>,
) -> Result<TcpStream, OpenError> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no address");
    for address in addresses {
        let Some(limit) = left(until, CONNECT_TIMEOUT) else {
            return Err(OpenError::Connect(io::ErrorKind::TimedOut.into()));
        };
        match TcpStream::connect_timeout(address, limit) {
            Ok(stream) => {
                // Short reads, as on a serial port, so the reader thread
                // also sends acknowledgements and keepalives in time.
                stream.set_nodelay(true)?;
                stream.set_read_timeout(Some(Duration::from_millis(20)))?;
                stream.set_write_timeout(Some(Duration::from_secs(1)))?;
                return Ok(stream);
            }
            Err(e) => last = e,
        }
    }
    Err(OpenError::Connect(last))
}

/// `limit`, or less if `until` comes before; `None` once it has passed.
fn left(until: Option<Instant>, limit: Duration) -> Option<Duration> {
    let left = until.map_or(limit, |until| {
        until.saturating_duration_since(Instant::now()).min(limit)
    });
    (!left.is_zero()).then_some(left)
}

/// Connects to `host` (a name or an address) on `port`.
pub fn connect_host(host: &str, port: u16) -> Result<TcpStream, OpenError> {
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(OpenError::Connect)?
        .collect();
    connect(&addresses)
}

/// The addresses of `host` (a name or an address) on `port`, looked up
/// until `until` at most. The system's lookup takes no limit and may wait
/// for many seconds while the network is gone, so it runs on a thread of
/// its own, which is left behind then.
pub fn lookup_until(host: &str, port: u16, until: Instant) -> Result<Vec<SocketAddr>, OpenError> {
    if let Ok(address) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(address, port)]);
    }
    let timed_out = || OpenError::Connect(io::ErrorKind::TimedOut.into());
    let limit = left(Some(until), LOOKUP_TIMEOUT).ok_or_else(timed_out)?;
    let (found, answer) = mpsc::channel();
    let host = host.to_owned();
    thread::Builder::new()
        .name("osrp-lookup".into())
        .spawn(move || {
            let addresses = (host.as_str(), port).to_socket_addrs();
            let _ = found.send(addresses.map(Iterator::collect));
        })?;
    answer
        .recv_timeout(limit)
        .map_err(|_| timed_out())?
        .map_err(OpenError::Connect)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use slotpilot_cc::TrackEvent;
    use slotpilot_cc_wiring::{Input, LaneConfig, Level, WiringConfig};

    use super::*;
    use crate::device::{Options, Osrp, Transport, start};
    use crate::fake::listening;

    /// Opens the device at `host` and `port` and sets it up for `config`.
    /// After a break it connects again and goes on.
    fn open_tcp(host: &str, port: u16, config: WiringConfig) -> Result<Osrp, OpenError> {
        let again = host.to_owned();
        let options = Options::default()
            .reopening(Box::new(move |until| {
                connect_until(&lookup_until(&again, port, until)?, Some(until))
            }))
            .over(Transport::Tcp);
        start(connect_host(host, port)?, config, options)
    }

    fn config() -> WiringConfig {
        WiringConfig::new(vec![LaneConfig::new(
            Input {
                number: 1,
                active: Level::Low,
            },
            None,
        )])
    }

    #[test]
    fn a_device_is_reached_over_tcp() {
        let (address, state) = listening();
        let osrp = open_tcp("127.0.0.1", address.port(), config()).unwrap();
        assert_eq!(osrp.controller.hello().uid, state.lock().unwrap().uid);
        state.lock().unwrap().set_input(1, Level::Low);
        let event = osrp
            .connection
            .events
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        assert!(matches!(event, TrackEvent::Pass { lane: 0, .. }));
    }

    #[test]
    fn another_device_than_the_one_asked_for_is_left_alone() {
        let (address, _state) = listening();
        let stream = connect(&[address]).unwrap();
        let result = start(stream, config(), Options::default().expecting(Some("FFFF")));
        assert!(matches!(
            result,
            Err(OpenError::WrongDevice { ref expected, .. }) if expected == "FFFF"
        ));
    }

    #[test]
    fn nobody_listening_is_a_failure_to_connect() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        assert!(matches!(connect(&[address]), Err(OpenError::Connect(_))));
    }

    #[test]
    fn connecting_ends_at_the_time_given() {
        // An address that never answers (one for documentation only); a
        // network that says so at once is as good here.
        let nowhere = SocketAddr::from(([192, 0, 2, 1], 9));
        let began = Instant::now();
        let until = began + Duration::from_millis(200);
        assert!(connect_until(&[nowhere, nowhere, nowhere], Some(until)).is_err());
        assert!(began.elapsed() < Duration::from_secs(2));
        // Past it, not even a device that is there is tried.
        let (address, state) = listening();
        assert!(connect_until(&[address], Some(began)).is_err());
        assert_eq!(state.lock().unwrap().connections, 1, "only the fake's own");
        assert!(connect_until(&[address], Some(Instant::now() + LOOKUP_TIMEOUT)).is_ok());
    }

    #[test]
    fn an_address_needs_no_lookup_and_a_name_is_looked_up_in_time() {
        let past = Instant::now();
        assert_eq!(
            lookup_until("192.0.2.7", 9, past).unwrap(),
            [SocketAddr::from(([192, 0, 2, 7], 9))]
        );
        assert!(lookup_until("localhost", 9, past).is_err());
        let found = lookup_until("localhost", 9, past + Duration::from_secs(10)).unwrap();
        assert!(found.iter().all(|address| address.ip().is_loopback()));
    }

    /// Against the OSC firmware's core, run by hand: start its simulator
    /// `osc_sim` (https://github.com/element54/firmware-osc, built in
    /// `host/`) with cars passing pin 4, then
    /// `OSRP_SIM=127.0.0.1:7350 cargo test -p slotpilot-cc-osrp -- --ignored`.
    #[test]
    #[ignore]
    fn talks_to_the_firmware_simulator() {
        let Ok(address) = std::env::var("OSRP_SIM") else {
            panic!("set OSRP_SIM to the simulator's address");
        };
        let (host, port) = address.rsplit_once(':').unwrap();
        let mut config = WiringConfig::new(
            [4, 5]
                .map(|number| {
                    LaneConfig::new(
                        Input {
                            number,
                            active: Level::Low,
                        },
                        Some(slotpilot_cc_wiring::Output {
                            number: number + 2,
                            on: Level::High,
                        }),
                    )
                })
                .to_vec(),
        );
        config.chaos_buttons = vec![slotpilot_cc_wiring::ChaosButton {
            input: Input {
                number: 10,
                active: Level::Low,
            },
            lane: None,
            switch: false,
        }];
        let osrp = open_tcp(host, port.parse().unwrap(), config).unwrap();
        assert_eq!(osrp.controller.hello().board, "host-sim");
        let event = osrp
            .connection
            .events
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        assert!(
            matches!(event, TrackEvent::Pass { lane: 0, .. }),
            "{event:?}"
        );
        // Still talking a while later: ticks, acknowledgements, keepalive.
        std::thread::sleep(Duration::from_secs(3));
        assert!(osrp.controller.ended().is_none());
        // Another connection takes the device over with HELLO: this one
        // hears nothing more, connects again after 3 s and goes on without
        // losing a pass.
        let mut other = connect_host(host, port.parse().unwrap()).unwrap();
        let hello = crate::message::Command::Hello.line(1).encode();
        std::io::Write::write_all(&mut other, format!("{hello}\n").as_bytes()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        drop(other);
        let mut passes = 0;
        let until = std::time::Instant::now() + Duration::from_secs(8);
        while std::time::Instant::now() < until {
            if let Ok(TrackEvent::Pass { lane: 0, .. }) = osrp
                .connection
                .events
                .recv_timeout(Duration::from_millis(100))
            {
                passes += 1;
            }
        }
        assert!(passes >= 5, "{passes} passes after the break");
        assert!(osrp.controller.ended().is_none());
    }
}
