//! OSRP devices found besides the one the chosen track profile names, as
//! the controller page lists and manages them (e.g. to set up a spare):
//! found on the serial ports, on the network (mDNS) and over Bluetooth LE
//! (the last search a page started), each asked with `INFO` only; and one
//! session at a time to manage one of them (settings, key, firmware),
//! opened only in setup, without the race's wiring, and closed once the
//! page stops using it or a run begins.

use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc_osrp::{self as osrp, Info, OpenError, OsrpController, Transport};
use slotpilot_core::device_id::normalize_uid;
use slotpilot_store::OsrpTarget;

use crate::connector::{OsrpBluetooth, OsrpNetwork};
use crate::osrp_ble::BleDeviceDto;

/// How long a session nobody used stays open.
#[cfg(not(test))]
const IDLE: Duration = Duration::from_secs(60);
#[cfg(test)]
const IDLE: Duration = Duration::from_millis(500);
/// How long a device may take to answer `INFO` when the list is made.
const INFO_WAIT: Duration = Duration::from_millis(1_500);

/// A device found or named, by how it is reached: `serial:<port>`,
/// `tcp:<uid>`, `tcp:<host>:<port>` (an IPv6 address in brackets) or
/// `ble:<uid>` as text (its `link`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpareTarget {
    Serial(String),
    Tcp(OsrpTarget),
    Ble(String),
}

impl SpareTarget {
    /// The target a link names; `None` for no link.
    pub fn parse(link: &str) -> Option<SpareTarget> {
        let (kind, rest) = link.split_once(':')?;
        if rest.is_empty() {
            return None;
        }
        Some(match kind {
            "serial" => SpareTarget::Serial(rest.to_owned()),
            "tcp" => SpareTarget::Tcp(tcp_target(rest)?),
            "ble" => SpareTarget::Ble(normalize_uid(rest)?),
            _ => return None,
        })
    }

    /// The link that names it.
    pub fn link(&self) -> String {
        match self {
            SpareTarget::Serial(port) => format!("serial:{port}"),
            SpareTarget::Tcp(OsrpTarget::Uid(uid)) => format!("tcp:{uid}"),
            SpareTarget::Tcp(OsrpTarget::Address { host, port }) if host.contains(':') => {
                format!("tcp:[{host}]:{port}")
            }
            SpareTarget::Tcp(OsrpTarget::Address { host, port }) => format!("tcp:{host}:{port}"),
            SpareTarget::Ble(uid) => format!("ble:{uid}"),
        }
    }

    pub fn transport(&self) -> Transport {
        match self {
            SpareTarget::Serial(_) => Transport::Serial,
            SpareTarget::Tcp(_) => Transport::Tcp,
            SpareTarget::Ble(_) => Transport::Ble,
        }
    }

    /// The uid it names, if it is reached by one.
    pub fn uid(&self) -> Option<&str> {
        match self {
            SpareTarget::Serial(_) | SpareTarget::Tcp(OsrpTarget::Address { .. }) => None,
            SpareTarget::Tcp(OsrpTarget::Uid(uid)) | SpareTarget::Ble(uid) => Some(uid),
        }
    }
}

/// The network device `rest` of a `tcp:` link names: a uid (upper case),
/// or a host and port, the host of an IPv6 address in brackets.
fn tcp_target(rest: &str) -> Option<OsrpTarget> {
    let Some((host, port)) = rest.rsplit_once(':') else {
        return normalize_uid(rest).map(OsrpTarget::Uid);
    };
    let port: u16 = port.parse().ok().filter(|port| *port != 0)?;
    let host = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    (!host.is_empty() && !host.contains(char::is_whitespace)).then(|| OsrpTarget::Address {
        host: host.to_owned(),
        port,
    })
}

/// A device announced on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announced {
    pub uid: String,
    pub name: Option<String>,
    pub board: Option<String>,
    pub firmware: Option<String>,
    pub address: Option<String>,
}

/// How devices are found and reached: the hardware, or fakes in tests.
pub trait Reach: Send + Sync {
    /// The serial ports to look at.
    fn ports(&self) -> Vec<String>;
    /// The devices announced on the network so far.
    fn announced(&self) -> Vec<Announced>;
    /// What the last search over Bluetooth LE found.
    fn nearby(&self) -> Vec<BleDeviceDto>;
    /// Asks the device `INFO`, which disturbs no race, and nothing else.
    fn info(&self, target: &SpareTarget) -> Result<Info, OpenError>;
    /// Opens a session to manage the device (`osrp::manage`), going on
    /// with `session` first if given (one of this service's lost without
    /// `BYE`); never with one another host holds (`OpenError::Held`). The
    /// network address connected to, if any.
    fn manage(
        &self,
        target: &SpareTarget,
        session: Option<&osrp::PriorSession>,
    ) -> Result<(osrp::Osrp, Option<String>), OpenError>;
}

/// The serial ports, the network and the Bluetooth LE radio of the service
/// machine.
pub struct HardwareReach {
    pub network: OsrpNetwork,
    pub bluetooth: OsrpBluetooth,
}

impl Reach for HardwareReach {
    fn ports(&self) -> Vec<String> {
        let ports = serialport::available_ports().unwrap_or_else(|error| {
            tracing::warn!("cannot list the serial ports: {error}");
            Vec::new()
        });
        usb_ports(
            ports
                .into_iter()
                .map(|port| (port.port_name, port.port_type))
                .collect(),
        )
    }

    fn announced(&self) -> Vec<Announced> {
        self.network
            .devices()
            .unwrap_or_else(|error| {
                tracing::warn!("cannot look for OSRP devices on the network: {error}");
                Vec::new()
            })
            .into_iter()
            .map(|found| Announced {
                address: found
                    .socket_addrs()
                    .first()
                    .map(|address| address.to_string()),
                uid: found.uid,
                name: found.name,
                board: found.board,
                firmware: found.firmware,
            })
            .collect()
    }

    fn nearby(&self) -> Vec<BleDeviceDto> {
        self.bluetooth.search().devices
    }

    fn info(&self, target: &SpareTarget) -> Result<Info, OpenError> {
        match target {
            SpareTarget::Serial(port) => {
                osrp::identify(osrp::open_port(port)?, INFO_WAIT).map(|(info, _)| info)
            }
            SpareTarget::Tcp(network) => {
                let connected = self.network.connect(network)?;
                osrp::identify(connected.stream, INFO_WAIT).map(|(info, _)| info)
            }
            SpareTarget::Ble(uid) => {
                let stream = self.bluetooth.connect(uid, osrp::Search::Everywhere)?;
                osrp::identify(stream, INFO_WAIT).map(|(info, _)| info)
            }
        }
    }

    fn manage(
        &self,
        target: &SpareTarget,
        session: Option<&osrp::PriorSession>,
    ) -> Result<(osrp::Osrp, Option<String>), OpenError> {
        let timing = osrp::Timing::default();
        let (device, address) = match target {
            SpareTarget::Serial(port) => {
                let port = osrp::open_port(port)?;
                (osrp::manage(port, timing, None, session)?, None)
            }
            SpareTarget::Tcp(network) => {
                let connected = self.network.connect(network)?;
                let address = connected.address();
                let uid = connected.uid.clone();
                let device = osrp::manage(connected.stream, timing, uid.as_deref(), session)?;
                (device, address)
            }
            SpareTarget::Ble(uid) => {
                let stream = self.bluetooth.connect(uid, osrp::Search::Everywhere)?;
                (osrp::manage(stream, timing, Some(uid), session)?, None)
            }
        };
        device.controller.set_transport(target.transport());
        Ok((device, address))
    }
}

/// The USB serial ports among `ports`, the only ones asked for devices:
/// by the type the system gives a port where it gives one, else by the
/// names USB serial ports have (`ttyUSB*`, `ttyACM*`, macOS's `*.usb*`);
/// never a built-in, PCI or Bluetooth serial port. Each port once (macOS
/// lists a port twice).
fn usb_ports(ports: Vec<(String, serialport::SerialPortType)>) -> Vec<String> {
    use serialport::SerialPortType;
    let named_usb = |name: &str| {
        let base = name.rsplit('/').next().unwrap_or(name);
        base.starts_with("ttyUSB")
            || base.starts_with("ttyACM")
            || base.starts_with("cu.usb")
            || base.starts_with("tty.usb")
    };
    slotpilot_cc_legacy::due::usable_ports(
        ports
            .into_iter()
            .filter(|(name, kind)| match kind {
                SerialPortType::UsbPort(_) => true,
                SerialPortType::Unknown => named_usb(name),
                SerialPortType::PciPort | SerialPortType::BluetoothPort => false,
            })
            .map(|(name, _)| name)
            .collect(),
    )
}

/// Asks whether something holds now.
pub type Check = Arc<dyn Fn() -> bool + Send + Sync>;

/// The session to manage a device found, one at a time.
#[derive(Clone)]
pub struct Spares {
    inner: Arc<Inner>,
}

struct Inner {
    reach: Arc<dyn Reach>,
    session: Mutex<Option<Session>>,
    /// Whether a session may be open: in setup.
    allowed: Mutex<Check>,
    /// Whether the session must stay open whatever else: a firmware
    /// update of the device runs.
    busy: Mutex<Check>,
    /// A session whose connection broke without `BYE`: the device keeps
    /// it for 60 s, so the next session with that device goes on with it.
    lost: Mutex<Option<(SpareTarget, osrp::PriorSession)>>,
}

struct Session {
    target: SpareTarget,
    device: osrp::Osrp,
    address: Option<String>,
    used: Instant,
}

/// A device managed now.
pub struct Managed {
    pub target: SpareTarget,
    pub controller: Arc<OsrpController>,
    /// The network address connected to, if any.
    pub address: Option<String>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Spares {
    /// Sessions over `reach`; a thread closes one nobody uses, one whose
    /// connection ended and one open when a run begins.
    pub fn new(reach: Arc<dyn Reach>) -> Spares {
        let inner = Arc::new(Inner {
            reach,
            session: Mutex::new(None),
            allowed: Mutex::new(Arc::new(|| true)),
            busy: Mutex::new(Arc::new(|| false)),
            lost: Mutex::new(None),
        });
        let weak = Arc::downgrade(&inner);
        let _ = thread::Builder::new()
            .name("osrp-spares".into())
            .spawn(move || reap(&weak));
        Spares { inner }
    }

    /// Sets what says whether a session may be open (in setup) and
    /// whether it must stay open (an update of the device runs).
    pub fn set_rules(&self, allowed: Check, busy: Check) {
        *lock(&self.inner.allowed) = allowed;
        *lock(&self.inner.busy) = busy;
    }

    pub fn reach(&self) -> &dyn Reach {
        self.inner.reach.as_ref()
    }

    /// The device managed now, if its session is open.
    pub fn current(&self) -> Option<Managed> {
        let session = lock(&self.inner.session);
        let session = session.as_ref()?;
        session
            .device
            .controller
            .ended()
            .is_none()
            .then(|| Managed {
                target: session.target.clone(),
                controller: session.device.controller.clone(),
                address: session.address.clone(),
            })
    }

    /// The session with `target`: the one open, or a new one (which ends
    /// any other with `BYE`, so that device is free at once).
    pub fn open(&self, target: &SpareTarget) -> Result<Managed, OpenError> {
        let mut session = lock(&self.inner.session);
        if let Some(open) = session.as_mut()
            && open.target == *target
            && open.device.controller.ended().is_none()
        {
            open.used = Instant::now();
            return Ok(Managed {
                target: target.clone(),
                controller: open.device.controller.clone(),
                address: open.address.clone(),
            });
        }
        if let Some(old) = session.take() {
            end(&self.inner, old);
        }
        let lost = lock(&self.inner.lost)
            .clone()
            .filter(|(lost, _)| lost == target)
            .map(|(_, id)| id);
        let (device, address) = match self.inner.reach.manage(target, lost.as_ref()) {
            Ok(opened) => opened,
            // Resumed, then cut short: the session goes on under its new
            // id, to go on with next time.
            Err(OpenError::Unfinished { session, error }) => {
                *lock(&self.inner.lost) = Some((target.clone(), session));
                return Err(*error);
            }
            Err(error) => return Err(error),
        };
        *lock(&self.inner.lost) = None;
        let hello = device.controller.hello();
        tracing::info!(
            "OSRP device {} ({}) on {}: a session to manage it",
            hello.uid,
            hello.board,
            target.link()
        );
        let managed = Managed {
            target: target.clone(),
            controller: device.controller.clone(),
            address: address.clone(),
        };
        *session = Some(Session {
            target: target.clone(),
            device,
            address,
            used: Instant::now(),
        });
        Ok(managed)
    }
}

/// Closes the session when nobody used it for a while, when a run begins
/// or when its connection ended; ends with the sessions.
fn reap(inner: &Weak<Inner>) {
    loop {
        thread::sleep(Duration::from_millis(100));
        let Some(inner) = inner.upgrade() else {
            return;
        };
        let allowed = lock(&inner.allowed).clone();
        let busy = lock(&inner.busy).clone();
        let mut session = lock(&inner.session);
        let over = session.as_ref().is_some_and(|session| {
            session.device.controller.ended().is_some()
                || (!busy() && (!allowed() || session.used.elapsed() >= IDLE))
        });
        if over && let Some(session) = session.take() {
            tracing::debug!("the session with {} ends", session.target.link());
            end(&inner, session);
        }
    }
}

/// Ends `session` with `BYE`, so the device is free at once; one whose
/// connection broke without it is remembered, to go on with.
fn end(inner: &Inner, session: Session) {
    let controller = &session.device.controller;
    if controller.ended().is_some() {
        if let Some(id) = controller.session() {
            let prior = osrp::PriorSession {
                uid: controller.hello().uid,
                session: id,
            };
            *lock(&inner.lost) = Some((session.target.clone(), prior));
        }
    } else {
        controller.close();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, Ordering};

    use slotpilot_cc_osrp::fake::{FakeDevice, FakeState};

    use super::*;

    /// Devices on fake serial ports and on a fake network.
    #[derive(Default)]
    pub(crate) struct FakeReach {
        pub ports: Mutex<BTreeMap<String, Arc<Mutex<FakeState>>>>,
        pub network: Mutex<BTreeMap<String, Arc<Mutex<FakeState>>>>,
    }

    impl FakeReach {
        fn find(&self, target: &SpareTarget) -> Result<Arc<Mutex<FakeState>>, OpenError> {
            let found = match target {
                SpareTarget::Serial(port) => lock(&self.ports).get(port).cloned(),
                SpareTarget::Tcp(OsrpTarget::Uid(uid)) => lock(&self.network).get(uid).cloned(),
                SpareTarget::Tcp(OsrpTarget::Address { host, port }) => {
                    lock(&self.network).get(&format!("{host}:{port}")).cloned()
                }
                SpareTarget::Ble(_) => None,
            };
            found.ok_or(OpenError::NoAnswer)
        }
    }

    impl Reach for FakeReach {
        fn ports(&self) -> Vec<String> {
            lock(&self.ports).keys().cloned().collect()
        }

        fn announced(&self) -> Vec<Announced> {
            lock(&self.network)
                .iter()
                .map(|(uid, fake)| Announced {
                    uid: uid.clone(),
                    name: None,
                    board: Some(fake.lock().unwrap().board.clone()),
                    firmware: None,
                    address: Some("192.0.2.7:7350".into()),
                })
                .collect()
        }

        fn nearby(&self) -> Vec<BleDeviceDto> {
            Vec::new()
        }

        fn info(&self, target: &SpareTarget) -> Result<Info, OpenError> {
            let stream = FakeDevice::connect(&self.find(target)?).map_err(OpenError::Connect)?;
            osrp::identify(stream, Duration::from_secs(1)).map(|(info, _)| info)
        }

        fn manage(
            &self,
            target: &SpareTarget,
            session: Option<&osrp::PriorSession>,
        ) -> Result<(osrp::Osrp, Option<String>), OpenError> {
            let stream = FakeDevice::connect(&self.find(target)?).map_err(OpenError::Connect)?;
            let device = osrp::manage(stream, osrp::Timing::default(), None, session)?;
            device.controller.set_transport(target.transport());
            Ok((device, None))
        }
    }

    /// A fake device of uid `uid` with settings.
    pub(crate) fn spare(uid: &str) -> Arc<Mutex<FakeState>> {
        let (_, fake) = FakeDevice::new();
        {
            let mut state = fake.lock().unwrap();
            state.uid = uid.into();
            state.caps.push("settings".into());
            state.settings = vec![
                slotpilot_cc_osrp::line::Line::parse(
                    r#"R1 SETTING brightness int min=0 max=100 step=10 value=60 label="LED brightness""#,
                )
                .unwrap()
                .fields,
            ];
        }
        fake
    }

    #[test]
    fn only_usb_serial_ports_are_asked() {
        use serialport::{SerialPortType, UsbPortInfo};
        let usb = || {
            SerialPortType::UsbPort(UsbPortInfo {
                vid: 0x2E8A,
                pid: 0x000A,
                serial_number: None,
                manufacturer: None,
                product: None,
            })
        };
        let ports = vec![
            ("/dev/ttyS0".to_owned(), SerialPortType::Unknown),
            ("/dev/ttyAMA0".to_owned(), SerialPortType::Unknown),
            ("/dev/ttyACM0".to_owned(), usb()),
            ("/dev/ttyUSB0".to_owned(), SerialPortType::Unknown),
            ("/dev/rfcomm0".to_owned(), SerialPortType::BluetoothPort),
            ("/dev/ttyS4".to_owned(), SerialPortType::PciPort),
            ("COM1".to_owned(), SerialPortType::Unknown),
            ("COM5".to_owned(), usb()),
            ("/dev/cu.usbmodem1101".to_owned(), usb()),
            ("/dev/tty.usbmodem1101".to_owned(), usb()),
        ];
        assert_eq!(
            usb_ports(ports),
            [
                "/dev/ttyACM0",
                "/dev/ttyUSB0",
                "COM5",
                "/dev/cu.usbmodem1101"
            ]
        );
    }

    #[test]
    fn links_name_how_a_device_is_reached() {
        for link in [
            "serial:/dev/ttyACM0",
            "serial:COM3",
            "tcp:7C1F",
            "tcp:192.168.1.20:7350",
            "tcp:osc.local:9000",
            "tcp:[fe80::1]:7350",
            "ble:7C1F",
        ] {
            assert_eq!(SpareTarget::parse(link).unwrap().link(), link);
        }
        assert_eq!(
            SpareTarget::parse("tcp:7c1f"),
            Some(SpareTarget::Tcp(OsrpTarget::Uid("7C1F".into())))
        );
        assert_eq!(
            SpareTarget::parse("tcp:Osc.local:7350"),
            Some(SpareTarget::Tcp(OsrpTarget::Address {
                host: "Osc.local".into(),
                port: 7350
            }))
        );
        assert_eq!(
            SpareTarget::parse("tcp:osc.local:9000").unwrap().uid(),
            None
        );
        for bad in [
            "",
            "serial:",
            "usb:1",
            "COM3",
            "tcp:osc.local:0",
            "tcp:osc.local:70000",
            "tcp::7350",
            "tcp:[]:7350",
            "tcp:osc.local:",
            "tcp:a b:7350",
        ] {
            assert_eq!(SpareTarget::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_session_is_kept_while_used_and_closed_when_a_run_begins_or_it_idles() {
        let reach = FakeReach::default();
        let fake = spare("5BA2");
        lock(&reach.ports).insert("COM7".into(), fake.clone());
        let spares = Spares::new(Arc::new(reach));
        let in_setup = Arc::new(AtomicBool::new(true));
        let allowed = in_setup.clone();
        spares.set_rules(
            Arc::new(move || allowed.load(Ordering::SeqCst)),
            Arc::new(|| false),
        );
        let target = SpareTarget::Serial("COM7".into());
        let first = spares.open(&target).unwrap();
        let again = spares.open(&target).unwrap();
        assert!(Arc::ptr_eq(&first.controller, &again.controller));
        assert_eq!(fake.lock().unwrap().received_starting("HELLO").len(), 1);
        // A run begins: the session ends with BYE.
        in_setup.store(false, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(3);
        while spares.current().is_some() {
            assert!(Instant::now() < until, "still open");
            thread::sleep(Duration::from_millis(10));
        }
        in_setup.store(true, Ordering::SeqCst);
        spares.open(&target).unwrap();
        // Nobody uses it: it ends by itself.
        let until = Instant::now() + Duration::from_secs(3);
        while spares.current().is_some() {
            assert!(Instant::now() < until, "still open");
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(fake.lock().unwrap().received_starting("BYE").len(), 2);
    }

    #[test]
    fn a_session_whose_connection_broke_goes_on_rather_than_being_held() {
        let reach = FakeReach::default();
        let fake = spare("5BA2");
        lock(&reach.ports).insert("COM7".into(), fake.clone());
        let spares = Spares::new(Arc::new(reach));
        let target = SpareTarget::Serial("COM7".into());
        let first = spares.open(&target).unwrap();
        let id = first.controller.session().unwrap();
        // The cable is pulled: no BYE, the device keeps the session.
        fake.lock().unwrap().cut();
        let until = Instant::now() + Duration::from_secs(5);
        while spares.current().is_some() {
            assert!(Instant::now() < until, "still open");
            thread::sleep(Duration::from_millis(10));
        }
        // The resume is accepted, then the device falls silent: the new
        // id is kept for the next try.
        fake.lock().unwrap().mute.push("CAPS".into());
        assert!(spares.open(&target).is_err());
        let newer = fake.lock().unwrap().session.clone().unwrap();
        assert_ne!(newer, id);
        fake.lock().unwrap().mute.clear();
        let again = spares.open(&target).unwrap();
        assert!(again.controller.session().is_some());
        let fake = fake.lock().unwrap();
        for resumed in [&id, &newer] {
            let line = format!("HELLO 1 resume={resumed}");
            assert_eq!(fake.received_starting(&line).len(), 1, "{line}");
        }
        assert!(fake.received_starting("BYE").is_empty());
    }
}
