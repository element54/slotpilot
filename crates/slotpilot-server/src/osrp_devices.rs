//! OSRP devices found besides the one the chosen track profile names, as
//! the controller page lists and manages them (e.g. to set up a spare device):
//! listed only by what they give away without a connection (the USB
//! serial ports and their USB descriptors, the network's mDNS
//! announcements, the scan responses of the last Bluetooth LE search a
//! page started), never connected to for the list; and one connection at
//! a time to manage one of them (settings, name, restart), opened only
//! when a page opens the device, only in setup, without the race's wiring,
//! and closed once the page stops using it or a run begins.

use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc_osrp::{self as osrp, OpenError, OsrpController, Transport};
use slotpilot_cc_wiring::serial::{self, PortName};
use slotpilot_core::{LockExt, device_id::normalize_uid};
use slotpilot_store::OsrpTarget;

use crate::connector::{OsrpBluetooth, OsrpNetwork};
use crate::osrp_ble::BleDeviceDto;

/// How long a session nobody used stays open.
#[cfg(not(test))]
const IDLE: Duration = Duration::from_secs(60);
#[cfg(test)]
const IDLE: Duration = Duration::from_secs(2);

/// A device found or named, by how it is reached: `serial:<port>`,
/// `tcp:<uid>`, `tcp:<host>:<port>` (an IPv6 address in brackets) or
/// `ble:<uid>` as text (its `link`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceTarget {
    Serial(String),
    Tcp(OsrpTarget),
    Ble(String),
}

impl DeviceTarget {
    /// The target a link names; `None` for no link.
    pub fn parse(link: &str) -> Option<DeviceTarget> {
        let (kind, rest) = link.split_once(':')?;
        if rest.is_empty() {
            return None;
        }
        Some(match kind {
            "serial" => DeviceTarget::Serial(rest.to_owned()),
            "tcp" => DeviceTarget::Tcp(OsrpTarget::parse(rest)?),
            "ble" => DeviceTarget::Ble(normalize_uid(rest)?),
            _ => return None,
        })
    }

    /// The link that names it.
    pub fn link(&self) -> String {
        match self {
            DeviceTarget::Serial(port) => format!("serial:{port}"),
            DeviceTarget::Tcp(target) => format!("tcp:{target}"),
            DeviceTarget::Ble(uid) => format!("ble:{uid}"),
        }
    }

    pub fn transport(&self) -> Transport {
        match self {
            DeviceTarget::Serial(_) => Transport::Serial,
            DeviceTarget::Tcp(_) => Transport::Tcp,
            DeviceTarget::Ble(_) => Transport::Ble,
        }
    }

    /// The uid it names, if it is reached by one.
    pub fn uid(&self) -> Option<&str> {
        match self {
            DeviceTarget::Serial(_) | DeviceTarget::Tcp(OsrpTarget::Address { .. }) => None,
            DeviceTarget::Tcp(OsrpTarget::Uid(uid)) | DeviceTarget::Ble(uid) => Some(uid),
        }
    }
}

/// A device announced on the network, as its mDNS TXT record says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announced {
    pub uid: String,
    pub name: Option<String>,
    pub board: Option<String>,
    pub firmware: Option<String>,
    pub proto: Option<String>,
    pub address: Option<String>,
}

/// How devices are found and reached: the hardware, or fakes in tests.
/// Listing (`ports`, `announced`, `nearby`) connects to no device; only
/// `manage` does, when a page opens one.
pub trait Reach: Send + Sync {
    /// The USB serial ports, with their USB descriptors; never opened.
    fn ports(&self) -> Vec<PortName>;
    /// The devices announced on the network so far.
    fn announced(&self) -> Vec<Announced>;
    /// What the last search over Bluetooth LE found.
    fn nearby(&self) -> Vec<BleDeviceDto>;
    /// Opens a connection to manage the device (`osrp::manage`), which
    /// opens it again after a break within `timing`. The network address
    /// connected to, if any.
    fn manage(
        &self,
        target: &DeviceTarget,
        timing: osrp::Timing,
    ) -> Result<(osrp::Osrp, Option<String>), OpenError>;
}

/// The serial ports, the network and the Bluetooth LE radio of the service
/// machine.
pub struct HardwareReach {
    pub network: OsrpNetwork,
    pub bluetooth: OsrpBluetooth,
}

impl Reach for HardwareReach {
    fn ports(&self) -> Vec<PortName> {
        // Only USB ports, where a board is plugged in, never a built-in,
        // PCI or Bluetooth one.
        serial::ports()
            .into_iter()
            .filter(|port| port.usb)
            .collect()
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
                proto: found.proto,
            })
            .collect()
    }

    fn nearby(&self) -> Vec<BleDeviceDto> {
        self.bluetooth.search().devices
    }

    fn manage(
        &self,
        target: &DeviceTarget,
        timing: osrp::Timing,
    ) -> Result<(osrp::Osrp, Option<String>), OpenError> {
        let transport = target.transport();
        match target {
            DeviceTarget::Serial(path) => {
                let again = path.clone();
                let options = osrp::Options::new(timing)
                    .over(transport)
                    .reopening(Box::new(move || osrp::open_port(&again)));
                Ok((osrp::manage(osrp::open_port(path)?, options)?, None))
            }
            DeviceTarget::Tcp(at) => {
                let connected = self.network.connect(at)?;
                let address = connected.address();
                let (network, again) = (self.network.clone(), at.clone());
                let options = osrp::Options::new(timing)
                    .over(transport)
                    .expecting(connected.uid.as_deref())
                    .reopening(Box::new(move || {
                        network.connect(&again).map(|connected| connected.stream)
                    }));
                Ok((osrp::manage(connected.stream, options)?, address))
            }
            DeviceTarget::Ble(uid) => {
                let stream = self.bluetooth.connect(uid, osrp::Search::Everywhere)?;
                let (bluetooth, again) = (self.bluetooth.clone(), uid.clone());
                let options = osrp::Options::new(timing)
                    .over(transport)
                    .expecting(Some(uid))
                    .reopening(Box::new(move || {
                        bluetooth.connect(&again, osrp::Search::Remembered)
                    }));
                Ok((osrp::manage(stream, options)?, None))
            }
        }
    }
}

/// Asks whether something holds now.
pub type Check = Arc<dyn Fn() -> bool + Send + Sync>;

/// The connection to manage a device found, one at a time.
#[derive(Clone)]
pub struct FoundDevices {
    inner: Arc<Inner>,
}

struct Inner {
    reach: Arc<dyn Reach>,
    /// Held only briefly: never while connecting or saying goodbye.
    session: Mutex<Option<Session>>,
    /// Held while a session is opened, so that one opens at a time.
    opening: Mutex<()>,
    /// Whether a session may be open: in setup.
    allowed: Mutex<Check>,
    /// Whether the session must stay open whatever else: a firmware
    /// update of the device runs.
    busy: Mutex<Check>,
}

struct Session {
    target: DeviceTarget,
    device: osrp::Osrp,
    address: Option<String>,
    used: Instant,
}

/// A device managed now.
pub struct Managed {
    pub target: DeviceTarget,
    pub controller: Arc<OsrpController>,
    /// The network address connected to, if any.
    pub address: Option<String>,
}

impl FoundDevices {
    /// Sessions over `reach`; a thread closes one nobody uses, one whose
    /// connection ended and one open when a run begins.
    pub fn new(reach: Arc<dyn Reach>) -> FoundDevices {
        let inner = Arc::new(Inner {
            reach,
            session: Mutex::new(None),
            opening: Mutex::new(()),
            allowed: Mutex::new(Arc::new(|| true)),
            busy: Mutex::new(Arc::new(|| false)),
        });
        let weak = Arc::downgrade(&inner);
        let _ = thread::Builder::new()
            .name("osrp-found_devices".into())
            .spawn(move || reap(&weak));
        FoundDevices { inner }
    }

    /// Sets what says whether a session may be open (in setup) and
    /// whether it must stay open (an update of the device runs).
    pub fn set_rules(&self, allowed: Check, busy: Check) {
        *self.inner.allowed.lock_or_recover() = allowed;
        *self.inner.busy.lock_or_recover() = busy;
    }

    /// The device managed now, if its session is open.
    pub fn current(&self) -> Option<Managed> {
        let session = self.inner.session.lock_or_recover();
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
    /// any other). Connecting takes up to seconds; meanwhile no session
    /// is open, and nothing else waits for it but another `open`.
    pub fn open(&self, target: &DeviceTarget) -> Result<Managed, OpenError> {
        let _opening = self.inner.opening.lock_or_recover();
        let old = {
            let mut session = self.inner.session.lock_or_recover();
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
            session.take()
        };
        if let Some(old) = old {
            end(old);
        }
        let (device, address) = self.inner.reach.manage(target, osrp::Timing::default())?;
        let hello = device.controller.hello();
        tracing::info!(
            "OSRP device {} ({}) on {}: connected to manage it",
            hello.uid,
            hello.board,
            target.link()
        );
        let managed = Managed {
            target: target.clone(),
            controller: device.controller.clone(),
            address: address.clone(),
        };
        *self.inner.session.lock_or_recover() = Some(Session {
            target: target.clone(),
            device,
            address,
            used: Instant::now(),
        });
        Ok(managed)
    }

    /// Ends the session with `target`, if one is open, e.g. before a
    /// firmware update opens a connection of its own; one being opened
    /// is waited for.
    pub fn close(&self, target: &DeviceTarget) {
        let _opening = self.inner.opening.lock_or_recover();
        let old = {
            let mut session = self.inner.session.lock_or_recover();
            session.take_if(|open| open.target == *target)
        };
        if let Some(old) = old {
            end(old);
        }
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
        let allowed = inner.allowed.lock_or_recover().clone();
        let busy = inner.busy.lock_or_recover().clone();
        // Not while a session is opened or closed by hand.
        let _opening = inner.opening.lock_or_recover();
        let over = inner.session.lock_or_recover().take_if(|session| {
            session.device.controller.ended().is_some()
                || (!busy() && (!allowed() || session.used.elapsed() >= IDLE))
        });
        if let Some(session) = over {
            tracing::debug!("the session with {} ends", session.target.link());
            end(session);
        }
    }
}

/// Ends `session`: with `BYE` if the device has no configuration, never
/// over one in force (`OsrpController::close`).
fn end(session: Session) {
    session.device.controller.close();
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use slotpilot_cc_osrp::fake::{FakeDevice, FakeState};

    use super::*;

    /// Devices on fake serial ports and on a fake network.
    #[derive(Default)]
    pub(crate) struct FakeReach {
        pub ports: Mutex<BTreeMap<String, Arc<Mutex<FakeState>>>>,
        /// Serial ports where no OSRP device answers.
        pub silent_ports: Mutex<BTreeSet<String>>,
        pub network: Mutex<BTreeMap<String, Arc<Mutex<FakeState>>>>,
        /// What the last search over Bluetooth LE found.
        pub nearby: Mutex<Vec<BleDeviceDto>>,
        /// How many connections were opened (`info`, `manage`).
        pub opened: AtomicUsize,
        /// How long connecting to manage a device takes.
        pub connecting: Mutex<Duration>,
    }

    /// The USB descriptors every fake port has.
    pub(crate) fn pico() -> serial::UsbDevice {
        serial::UsbDevice {
            vid: 0x2E8A,
            pid: 0x0009,
            manufacturer: Some("Raspberry Pi".into()),
            product: Some("Pico 2".into()),
            serial_number: Some("E6614103E7".into()),
        }
    }

    impl FakeReach {
        fn find(&self, target: &DeviceTarget) -> Result<Arc<Mutex<FakeState>>, OpenError> {
            self.opened.fetch_add(1, Ordering::SeqCst);
            let found = match target {
                DeviceTarget::Serial(port) => self.ports.lock_or_recover().get(port).cloned(),
                DeviceTarget::Tcp(OsrpTarget::Uid(uid)) => {
                    self.network.lock_or_recover().get(uid).cloned()
                }
                DeviceTarget::Tcp(OsrpTarget::Address { host, port }) => self
                    .network
                    .lock_or_recover()
                    .get(&format!("{host}:{port}"))
                    .cloned(),
                DeviceTarget::Ble(_) => None,
            };
            found.ok_or(OpenError::NoAnswer)
        }
    }

    impl Reach for FakeReach {
        fn ports(&self) -> Vec<PortName> {
            let mut names: BTreeSet<String> =
                self.ports.lock_or_recover().keys().cloned().collect();
            names.extend(self.silent_ports.lock_or_recover().iter().cloned());
            names
                .into_iter()
                .map(|name| PortName {
                    name,
                    usb: true,
                    device: Some(pico()),
                })
                .collect()
        }

        fn announced(&self) -> Vec<Announced> {
            self.network
                .lock_or_recover()
                .iter()
                .map(|(uid, fake)| Announced {
                    uid: uid.clone(),
                    name: Some("Keller".into()),
                    board: Some(fake.lock().unwrap().board.clone()),
                    firmware: Some("1.2.0".into()),
                    proto: Some("1.0".into()),
                    address: Some("192.0.2.7:7350".into()),
                })
                .collect()
        }

        fn nearby(&self) -> Vec<BleDeviceDto> {
            self.nearby.lock_or_recover().clone()
        }

        fn manage(
            &self,
            target: &DeviceTarget,
            timing: osrp::Timing,
        ) -> Result<(osrp::Osrp, Option<String>), OpenError> {
            let fake = self.find(target)?;
            thread::sleep(*self.connecting.lock_or_recover());
            let stream = FakeDevice::connect(&fake).map_err(OpenError::Connect)?;
            let options = osrp::Options::new(timing)
                .over(target.transport())
                .reopening(Box::new(move || {
                    FakeDevice::connect(&fake).map_err(OpenError::Connect)
                }));
            Ok((osrp::manage(stream, options)?, None))
        }
    }

    /// A fake device of uid `uid` with settings.
    pub(crate) fn fake_device(uid: &str) -> Arc<Mutex<FakeState>> {
        let (_, fake) = FakeDevice::new();
        {
            let mut state = fake.lock().unwrap();
            state.uid = uid.into();
            state.caps.push("settings".into());
            state.settings = vec![
                [
                    "brightness",
                    "int",
                    "min=0",
                    "max=100",
                    "step=10",
                    "value=60",
                ]
                .map(str::to_owned)
                .into_iter()
                .chain(["label=LED brightness".to_owned()])
                .collect(),
            ];
        }
        fake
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
            assert_eq!(DeviceTarget::parse(link).unwrap().link(), link);
        }
        assert_eq!(
            DeviceTarget::parse("tcp:7c1f"),
            Some(DeviceTarget::Tcp(OsrpTarget::Uid("7C1F".into())))
        );
        assert_eq!(
            DeviceTarget::parse("tcp:Osc.local:7350"),
            Some(DeviceTarget::Tcp(OsrpTarget::Address {
                host: "Osc.local".into(),
                port: 7350
            }))
        );
        assert_eq!(
            DeviceTarget::parse("tcp:osc.local:9000").unwrap().uid(),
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
            assert_eq!(DeviceTarget::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_session_is_kept_while_used_and_closed_when_a_run_begins_or_it_idles() {
        let reach = FakeReach::default();
        let fake = fake_device("5BA2");
        reach
            .ports
            .lock_or_recover()
            .insert("COM7".into(), fake.clone());
        let found_devices = FoundDevices::new(Arc::new(reach));
        let in_setup = Arc::new(AtomicBool::new(true));
        let allowed = in_setup.clone();
        found_devices.set_rules(
            Arc::new(move || allowed.load(Ordering::SeqCst)),
            Arc::new(|| false),
        );
        let target = DeviceTarget::Serial("COM7".into());
        let first = found_devices.open(&target).unwrap();
        let again = found_devices.open(&target).unwrap();
        assert!(Arc::ptr_eq(&first.controller, &again.controller));
        assert_eq!(fake.lock().unwrap().received_starting("HELLO").len(), 1);
        // A run begins: the session ends with BYE.
        in_setup.store(false, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(10);
        while found_devices.current().is_some() {
            assert!(Instant::now() < until, "still open");
            thread::sleep(Duration::from_millis(10));
        }
        in_setup.store(true, Ordering::SeqCst);
        found_devices.open(&target).unwrap();
        // Nobody uses it: it ends by itself.
        let until = Instant::now() + Duration::from_secs(10);
        while found_devices.current().is_some() {
            assert!(Instant::now() < until, "still open");
            thread::sleep(Duration::from_millis(10));
        }
        // Said once the session is taken away.
        while fake.lock().unwrap().received_starting("BYE").len() < 2 {
            assert!(Instant::now() < until, "no BYE");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn nothing_waits_while_a_session_connects() {
        let reach = Arc::new(FakeReach::default());
        *reach.connecting.lock_or_recover() = Duration::from_secs(2);
        reach
            .ports
            .lock_or_recover()
            .insert("COM7".into(), fake_device("5BA2"));
        let found_devices = FoundDevices::new(reach.clone());
        let opening = found_devices.clone();
        let opened = thread::spawn(move || {
            opening
                .open(&DeviceTarget::Serial("COM7".into()))
                .map(|managed| managed.target)
        });
        let until = Instant::now() + Duration::from_secs(10);
        while reach.opened.load(Ordering::SeqCst) == 0 {
            assert!(Instant::now() < until, "not connecting");
            thread::sleep(Duration::from_millis(1));
        }
        let began = Instant::now();
        assert!(found_devices.current().is_none());
        assert!(
            began.elapsed() < Duration::from_secs(1),
            "{:?}",
            began.elapsed()
        );
        assert!(opened.join().unwrap().is_ok());
        assert!(found_devices.current().is_some());
    }

    #[test]
    fn a_device_with_a_configuration_in_force_is_left_without_bye() {
        let reach = FakeReach::default();
        let fake = fake_device("5BA2");
        fake.lock().unwrap().cfg = Some("other".into());
        reach
            .ports
            .lock_or_recover()
            .insert("COM7".into(), fake.clone());
        let found_devices = FoundDevices::new(Arc::new(reach));
        let target = DeviceTarget::Serial("COM7".into());
        found_devices.open(&target).unwrap();
        found_devices.close(&target);
        assert!(found_devices.current().is_none());
        let fake = fake.lock().unwrap();
        assert!(fake.received_starting("BYE").is_empty());
        assert_eq!(fake.cfg.as_deref(), Some("other"));
    }
}
