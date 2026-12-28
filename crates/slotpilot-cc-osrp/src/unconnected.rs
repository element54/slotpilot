//! An OSRP device while nothing is connected to it.

use std::io::{Read, Write};

use slotpilot_cc::{ControllerInfo, Describe, DescribeError};

use crate::device::{OpenError, Options, manage};

/// An OSRP device that is not connected, however it is reached: it can be
/// asked for its pins.
///
/// For that it is connected to as [`manage`] does, which configures
/// nothing and sets no output. A configuration another host left in force
/// stays, with the outputs as they are; without one, the device goes on
/// with what it does on its own.
pub struct Unconnected<O> {
    open: O,
}

impl<P, O> Unconnected<O>
where
    P: Read + Write + Send + 'static,
    O: Fn() -> Result<(P, Options<P>), OpenError>,
{
    /// The device that `open` opens a byte stream to (e.g. with
    /// [`open_port`](crate::open_port)), with how to talk to it. A break
    /// ends the attempt, so [`Options::reopen`] has no use here.
    pub fn new(open: O) -> Unconnected<O> {
        Unconnected { open }
    }
}

impl<P, O> Describe for Unconnected<O>
where
    P: Read + Write + Send + 'static,
    O: Fn() -> Result<(P, Options<P>), OpenError>,
{
    fn can_describe(&self) -> bool {
        true
    }

    fn describe(&self) -> Result<ControllerInfo, DescribeError> {
        let (port, options) = (self.open)()?;
        let device = manage(port, options)?;
        // Managed without a wiring, it has no features.
        let info = device.connection.controller.info();
        device.close();
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::net::TcpStream;
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::time::Duration;

    use slotpilot_cc::{DescribeErrorKind, Features};
    use slotpilot_cc_wiring::Level;

    use super::*;
    use crate::device::{Timing, Transport};
    use crate::fake::{FakeDevice, FakeState, listening};

    fn lock(fake: &Arc<Mutex<FakeState>>) -> MutexGuard<'_, FakeState> {
        fake.lock().unwrap()
    }

    fn timing() -> Timing {
        Timing {
            startup: Duration::from_millis(300),
            ..Timing::default()
        }
    }

    /// The fake device, not connected; the device with `uid`, if given.
    fn unconnected(fake: &Arc<Mutex<FakeState>>, uid: Option<&str>) -> impl Describe + use<> {
        let (fake, uid) = (fake.clone(), uid.map(str::to_owned));
        Unconnected::new(move || {
            let port = FakeDevice::connect(&fake).map_err(OpenError::Connect)?;
            let options = Options::new(timing())
                .expecting(uid.as_deref())
                .over(Transport::Serial);
            Ok((port, options))
        })
    }

    #[test]
    fn tells_its_pins_without_being_configured() {
        let (_, fake) = FakeDevice::new();
        {
            let mut fake = lock(&fake);
            fake.pins = vec![
                (1, "DI1".into(), "in,pullup".into()),
                (9, "RO1".into(), "out".into()),
            ];
            fake.outputs = BTreeMap::from([(9, Level::High)]);
        }
        let device = unconnected(&fake, None);
        assert!(device.can_describe());
        let info = device.describe().unwrap();
        assert_eq!(info.firmware.as_deref(), Some("0.1.0 (fake)"));
        assert_eq!(info.device_id.as_deref(), Some("F00D"));
        assert_eq!(info.features, Features::default());
        let pins: Vec<_> = info
            .pins
            .iter()
            .map(|pin| (pin.number, pin.label.as_str(), pin.input, pin.output))
            .collect();
        assert_eq!(pins, [(1, "DI1", true, false), (9, "RO1", false, true)]);

        let state = lock(&fake);
        for command in ["CFG", "START", "OUT", "SET"] {
            assert!(state.received_starting(command).is_empty(), "{command}");
        }
        assert_eq!(state.outputs, BTreeMap::from([(9, Level::High)]));
        assert_eq!(state.received.last().map(String::as_str), Some("BYE"));
    }

    #[test]
    fn lets_go_of_the_device_before_it_answers() {
        let (_, fake) = FakeDevice::new();
        let before = lock(&fake).connections;
        let device = unconnected(&fake, None);
        for _ in 0..5 {
            device.describe().unwrap();
            // This test and the opener hold the device, no stream does.
            assert_eq!(Arc::strong_count(&fake), 2);
        }
        assert_eq!(lock(&fake).connections, before + 5);
    }

    #[test]
    fn another_hosts_configuration_and_its_outputs_stay() {
        let (_, fake) = FakeDevice::new();
        lock(&fake).cfg = Some("other".into());
        lock(&fake).outputs = BTreeMap::from([(2, Level::High)]);
        unconnected(&fake, None).describe().unwrap();
        let state = lock(&fake);
        assert_eq!(state.cfg.as_deref(), Some("other"));
        assert_eq!(state.outputs, BTreeMap::from([(2, Level::High)]));
        assert!(state.received_starting("BYE").is_empty());
    }

    #[test]
    fn says_why_it_cannot() {
        let (_, fake) = FakeDevice::new();
        let kind = |uid| {
            let error = unconnected(&fake, uid).describe().unwrap_err();
            // Also after an error nothing holds the device.
            assert_eq!(Arc::strong_count(&fake), 1);
            error.kind
        };
        assert_eq!(kind(Some("BEEF")), DescribeErrorKind::WrongDevice);
        lock(&fake).old_firmware = true;
        assert_eq!(kind(None), DescribeErrorKind::OldFirmware);
        lock(&fake).silent = true;
        assert_eq!(kind(None), DescribeErrorKind::NoAnswer);
        lock(&fake).refuse_connections = 1;
        assert_eq!(kind(None), DescribeErrorKind::Unreachable);
    }

    #[test]
    fn a_device_on_the_network_is_asked_too() {
        let (address, fake) = listening();
        let device = Unconnected::new(move || {
            let stream = TcpStream::connect(address).map_err(OpenError::Connect)?;
            stream
                .set_read_timeout(Some(Duration::from_millis(5)))
                .map_err(OpenError::Io)?;
            Ok((stream, Options::default().over(Transport::Tcp)))
        });
        assert_eq!(device.describe().unwrap().pins.len(), 8);
        assert!(lock(&fake).received_starting("CFG").is_empty());
    }
}
