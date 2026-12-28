//! Asking a device that is not connected which inputs and outputs it has,
//! for the track profile editor: how each kind of device is reached for it
//! through its connector ([`Describe`]), and which kinds can be asked.
//! [`ConnectorTest::read_pins`](crate::connector_test::ConnectorTest::read_pins)
//! asks one, after taking it from the service's own connections.

use std::sync::Arc;

use slotpilot_cc::{Describe, DescribeError, DescribeErrorKind};
use slotpilot_cc_cockpitxp::{due, usbbox};
use slotpilot_cc_osrp as osrp;
use slotpilot_cc_sim::SimOptions;
use slotpilot_cc_wiring::Tap;
use slotpilot_store::{BepfeRelays, ControllerKind};

use crate::connector::{Attach, Device, Failure, OsrpBluetooth, OsrpNetwork};
use crate::connector_test::TestError;
use crate::controller_log::{ControllerLog, redact_osrp_sets};
use crate::protocol::ControllerError;

/// Gives what a track profile's connection leads to as something that can
/// be described, or says that it cannot. It only prepares that: no port is
/// opened before [`Describe::describe`].
pub type Describer = Arc<dyn Fn(&Attach) -> Box<dyn Describe> + Send + Sync>;

/// Why the pins of a device could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The device was not asked, for the same reasons as a connector test
    /// of it is refused; `Unsupported` if its connector reads no pins.
    Refused(TestError),
    /// The device was asked, in vain.
    Failed(Failure),
}

impl From<TestError> for ReadError {
    fn from(error: TestError) -> ReadError {
        ReadError::Refused(error)
    }
}

impl From<DescribeError> for ReadError {
    fn from(error: DescribeError) -> ReadError {
        use DescribeErrorKind as Kind;
        let code = match error.kind {
            Kind::NotSupported => return ReadError::Refused(TestError::Unsupported),
            Kind::Port => ControllerError::Port,
            Kind::Access => ControllerError::Access,
            Kind::NotFound => ControllerError::NotFound,
            Kind::Several => ControllerError::SeveralBoxes,
            Kind::Unreachable => ControllerError::Unreachable,
            Kind::NotAnnounced => ControllerError::NotAnnounced,
            Kind::BluetoothUnavailable => ControllerError::BluetoothUnavailable,
            Kind::NotPaired => ControllerError::NotPaired,
            Kind::NotInRange => ControllerError::NotInRange,
            Kind::NoAnswer => ControllerError::NoAnswer,
            Kind::UnknownDevice => ControllerError::UnknownBoard,
            Kind::WrongDevice => ControllerError::WrongDevice,
            Kind::OldFirmware => ControllerError::OldFirmware,
            Kind::Io => ControllerError::Io,
        };
        ReadError::Failed(Failure {
            error: code,
            detail: error.detail,
        })
    }
}

/// The describer for real hardware. The bytes said with a device are
/// written to `log` whenever that is on.
pub fn hardware_describer(
    log: ControllerLog,
    network: OsrpNetwork,
    bluetooth: OsrpBluetooth,
) -> Describer {
    Arc::new(move |attach| {
        let log = log.clone();
        let note = move |device: &Device| {
            log.note(&format!("reading the pins of {device:?}"));
            log.clone()
        };
        let Attach::Device(device) = attach else {
            return Box::new(slotpilot_cc_sim::Unconnected);
        };
        let named = device.clone();
        match device {
            Device::CockpitXpDue(path) => {
                let port = path.clone();
                Box::new(due::Unconnected::new(path, move || {
                    let log = note(&named);
                    Ok(Tap::new(due::open_port(&port)?, log.sink()))
                }))
            }
            Device::CockpitXpUsbBox(number) => {
                let number = *number;
                Box::new(usbbox::Unconnected::new(move || {
                    let log = note(&named);
                    Ok(Tap::new(usbbox::open_transport(number)?, log.sink()))
                }))
            }
            Device::Osrp(path) => {
                let path = path.clone();
                Box::new(osrp::Unconnected::new(move || {
                    let sink = redact_osrp_sets(note(&named).sink());
                    let port = Tap::new(osrp::open_port(&path)?, sink);
                    Ok((port, osrp::Options::default().over(osrp::Transport::Serial)))
                }))
            }
            Device::OsrpTcp(target) => {
                let (network, target) = (network.clone(), target.clone());
                Box::new(osrp::Unconnected::new(move || {
                    let sink = redact_osrp_sets(note(&named).sink());
                    let connected = network.connect(&target)?;
                    let options = osrp::Options::default()
                        .expecting(connected.uid.as_deref())
                        .over(osrp::Transport::Tcp);
                    Ok((Tap::new(connected.stream, sink), options))
                }))
            }
            Device::OsrpBle(uid) => {
                let (bluetooth, uid) = (bluetooth.clone(), uid.clone());
                Box::new(osrp::Unconnected::new(move || {
                    let sink = redact_osrp_sets(note(&named).sink());
                    let stream = bluetooth.connect(&uid, osrp::Search::Everywhere)?;
                    let options = osrp::Options::default()
                        .expecting(Some(&uid))
                        .over(osrp::Transport::Ble);
                    Ok((Tap::new(stream, sink), options))
                }))
            }
            Device::RpiGpio => Box::new(slotpilot_cc_rpigpio::Unconnected),
            Device::Adalight(_) => Box::new(slotpilot_cc_adalight::Unconnected),
            Device::CarreraCu(_) | Device::CarreraCuBle(_) => {
                Box::new(slotpilot_cc_carrera_cu::Unconnected)
            }
            Device::Bepfe { .. } => Box::new(slotpilot_cc_bepfe::Unconnected),
        }
    })
}

/// Every kind of device a track profile can name.
const KINDS: [ControllerKind; 11] = [
    ControllerKind::Simulator,
    ControllerKind::CockpitXpDue,
    ControllerKind::CockpitXpUsbBox,
    ControllerKind::OsrpSerial,
    ControllerKind::OsrpTcp,
    ControllerKind::OsrpBle,
    ControllerKind::RpiGpio,
    ControllerKind::Adalight,
    ControllerKind::CarreraCuSerial,
    ControllerKind::CarreraCuBle,
    ControllerKind::Bepfe,
];

/// The kinds of device whose pins can be read, as their connectors say.
/// Asks no device.
pub fn readable_kinds(describer: &Describer) -> Vec<ControllerKind> {
    KINDS
        .into_iter()
        .filter(|kind| describer(&any_of(*kind)).can_describe())
        .collect()
}

/// Some connection of `kind`, to ask its connector what it can do.
fn any_of(kind: ControllerKind) -> Attach {
    let nowhere = String::new;
    Attach::Device(match kind {
        ControllerKind::Simulator => return Attach::Simulator(SimOptions::default()),
        ControllerKind::CockpitXpDue => Device::CockpitXpDue(nowhere()),
        ControllerKind::CockpitXpUsbBox => Device::CockpitXpUsbBox(None),
        ControllerKind::OsrpSerial => Device::Osrp(nowhere()),
        ControllerKind::OsrpTcp => Device::OsrpTcp(slotpilot_store::OsrpTarget::Uid(nowhere())),
        ControllerKind::OsrpBle => Device::OsrpBle(nowhere()),
        ControllerKind::RpiGpio => Device::RpiGpio,
        ControllerKind::Adalight => Device::Adalight(nowhere()),
        ControllerKind::CarreraCuSerial => Device::CarreraCu(nowhere()),
        ControllerKind::CarreraCuBle => Device::CarreraCuBle(None),
        ControllerKind::Bepfe => Device::Bepfe {
            port: nowhere(),
            relays: BepfeRelays::default(),
            start_light: None,
        },
    })
}

#[cfg(test)]
mod tests {
    use slotpilot_cc_osrp::fake::FakeAir;
    use slotpilot_store::OsrpTarget;

    use super::*;

    fn hardware(air: &Arc<FakeAir>) -> Describer {
        hardware_describer(
            ControllerLog::default(),
            OsrpNetwork::default(),
            crate::osrp_ble::tests::fake(air),
        )
    }

    #[test]
    fn the_connectors_say_which_kinds_can_be_asked() {
        assert_eq!(
            readable_kinds(&hardware(&Arc::default())),
            [
                ControllerKind::CockpitXpDue,
                ControllerKind::CockpitXpUsbBox,
                ControllerKind::OsrpSerial,
                ControllerKind::OsrpTcp,
                ControllerKind::OsrpBle,
            ]
        );
        for kind in KINDS {
            let kind_of = match any_of(kind) {
                Attach::Simulator(_) => ControllerKind::Simulator,
                Attach::Device(device) => device.kind(),
            };
            assert_eq!(kind_of, kind);
        }
    }

    #[test]
    fn every_kind_of_a_track_profile_is_listed() {
        let spec = crate::openapi::specification();
        let named = &spec["components"]["schemas"]["ControllerKind"]["enum"];
        assert_eq!(named, &serde_json::to_value(KINDS).unwrap());
    }

    #[test]
    fn an_osrp_device_is_asked_over_the_network_and_over_bluetooth() {
        let air = Arc::new(FakeAir::default());
        let near = air.add("a", Some("OSRP Basement"), 185);
        let (address, on_network) = slotpilot_cc_osrp::fake::listening();
        let describer = hardware(&air);
        let at = OsrpTarget::Address {
            host: address.ip().to_string(),
            port: address.port(),
        };
        let near = near.lock().unwrap().device.clone();
        for (device, fake) in [
            (Device::OsrpTcp(at), on_network),
            (Device::OsrpBle("F00D".into()), near),
        ] {
            let info = describer(&Attach::Device(device)).describe().unwrap();
            assert_eq!(info.device_id.as_deref(), Some("F00D"));
            assert_eq!(info.pins.len(), 8);
            let fake = fake.lock().unwrap();
            assert!(fake.received_starting("CFG").is_empty());
            assert!(fake.received_starting("OUT").is_empty());
        }
    }

    #[test]
    fn a_device_out_of_reach_is_told_in_the_services_own_codes() {
        let describer = hardware(&Arc::default());
        let failed = |device: Device| {
            let error = describer(&Attach::Device(device)).describe().unwrap_err();
            match ReadError::from(error) {
                ReadError::Failed(failure) => failure.error,
                refused => panic!("not asked: {refused:?}"),
            }
        };
        let nowhere = "/dev/slotpilot-no-such-port".to_owned();
        assert_eq!(
            failed(Device::CockpitXpDue(nowhere.clone())),
            ControllerError::Port
        );
        assert_eq!(failed(Device::Osrp(nowhere)), ControllerError::Port);
        assert_eq!(
            failed(Device::OsrpBle("BEEF".into())),
            ControllerError::NotInRange
        );
        let error = describer(&Attach::Device(Device::RpiGpio))
            .describe()
            .unwrap_err();
        assert_eq!(
            ReadError::from(error),
            ReadError::Refused(TestError::Unsupported)
        );
    }

    /// Reading the pins and connecting tell the same error for the same
    /// cause.
    #[test]
    fn errors_are_told_as_when_connecting() {
        use std::io::{Error, ErrorKind};
        fn both<E: Into<Failure> + Into<DescribeError>>(make: impl Fn() -> E) {
            let connecting: Failure = make().into();
            let reading: DescribeError = make().into();
            assert_eq!(ReadError::from(reading), ReadError::Failed(connecting));
        }
        let denied = || Error::from(ErrorKind::PermissionDenied);
        let late = || Error::from(ErrorKind::TimedOut);
        let gone = || serialport::Error::new(serialport::ErrorKind::NoDevice, "gone");
        both(|| due::OpenError::Port(gone()));
        both(|| due::OpenError::Port(denied().into()));
        both(|| due::OpenError::Io(late()));
        both(|| due::OpenError::NoAnswer);
        both(|| due::OpenError::UnknownBoard([1, 1]));
        both(|| usbbox::OpenError::NotFound);
        both(|| usbbox::OpenError::NoSuchBox(2));
        both(|| usbbox::OpenError::SeveralBoxes(2));
        both(|| usbbox::OpenError::Io(denied()));
        both(|| usbbox::OpenError::Io(late()));
        both(|| usbbox::OpenError::UnknownKind(9));
        both(|| osrp::OpenError::Port(gone()));
        both(|| osrp::OpenError::Connect(late()));
        both(|| osrp::OpenError::NotFound("F00D".into()));
        both(|| osrp::OpenError::Ble(osrp::BleError::Unavailable("off".into())));
        both(|| osrp::OpenError::Ble(osrp::BleError::Subscribe("no".into())));
        both(|| osrp::OpenError::Ble(osrp::BleError::NotNow));
        both(|| osrp::OpenError::Ble(osrp::BleError::Connect("no".into())));
        both(|| osrp::OpenError::WrongDevice {
            expected: "F00D".into(),
            found: "BEEF".into(),
        });
        both(|| osrp::OpenError::NoAnswer);
        both(|| osrp::OpenError::OldFirmware);
        both(|| osrp::OpenError::Incompatible("2.0".into()));
        both(|| osrp::OpenError::Io(denied()));
    }
}
