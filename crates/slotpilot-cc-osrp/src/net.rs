//! OSRP over TCP: connecting to a device at an address.

use std::io;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::device::OpenError;

/// How long one attempt to connect to an address may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Connects to the first of `addresses` that answers.
pub fn connect(addresses: &[SocketAddr]) -> Result<TcpStream, OpenError> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no address");
    for address in addresses {
        match TcpStream::connect_timeout(address, CONNECT_TIMEOUT) {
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

/// Connects to `host` (a name or an address) on `port`.
pub fn connect_host(host: &str, port: u16) -> Result<TcpStream, OpenError> {
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(OpenError::Connect)?
        .collect();
    connect(&addresses)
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
            .reopening(Box::new(move || connect_host(&again, port)))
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
