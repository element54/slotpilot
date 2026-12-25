//! OSRP devices found besides the one the chosen track profile names, as
//! the controller page lists and manages them (e.g. to set up a spare device):
//! listed only by what they give away without a connection (the USB
//! serial ports and their USB descriptors, the network's mDNS
//! announcements, the scan responses of the last Bluetooth LE search a
//! page started), never connected to for the list; and one connection at
//! a time to manage one of them (settings, name, restart), opened only
//! when a page opens the device, only in setup, without the race's wiring,
//! and closed once the page stops using it, a run begins, the track
//! profile wants the device or a connector test takes it.

use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc_osrp::{self as osrp, OpenError, OsrpController, Transport};
use slotpilot_cc_wiring::serial::{self, PortName};
use slotpilot_core::{LockExt, device_id::normalize_uid};
use slotpilot_store::OsrpTarget;

use crate::connector::{Device, OsrpBluetooth, OsrpNetwork, same_port};
use crate::osrp_ble::BleDeviceDto;

/// How long a session nobody used stays open.
const IDLE: Duration = Duration::from_secs(60);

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
                    .reopening(Box::new(move |_| osrp::open_port(&again)));
                Ok((osrp::manage(osrp::open_port(path)?, options)?, None))
            }
            DeviceTarget::Tcp(at) => {
                let connected = self.network.connect(at)?;
                let (address, last) = (connected.address(), connected.peer());
                let (network, again) = (self.network.clone(), at.clone());
                let options = osrp::Options::new(timing)
                    .over(transport)
                    .expecting(connected.uid.as_deref())
                    .reopening(Box::new(move |until| {
                        network.connect_again(&again, last, until)
                    }));
                Ok((osrp::manage(connected.stream, options)?, address))
            }
            DeviceTarget::Ble(uid) => {
                let stream = self.bluetooth.connect(uid, osrp::Search::Everywhere)?;
                let (bluetooth, again) = (self.bluetooth.clone(), uid.clone());
                let options = osrp::Options::new(timing)
                    .over(transport)
                    .expecting(Some(uid))
                    .reopening(Box::new(move |until| {
                        bluetooth.connect_again(&again, until)
                    }));
                Ok((osrp::manage(stream, options)?, None))
            }
        }
    }
}

/// Asks whether something holds now.
pub type Check = Arc<dyn Fn() -> bool + Send + Sync>;

/// Asks whether the track profile uses the device a target names or whose
/// uid is given.
pub type Wanted = Arc<dyn Fn(&DeviceTarget, &str) -> bool + Send + Sync>;

/// How long a connector test waits for what a page is doing with a device.
const WORK_WAIT: Duration = Duration::from_secs(3);

/// Why a device found cannot be managed.
#[derive(Debug)]
pub enum ManageError {
    /// A connector test has it, or one that may be it.
    InTest,
    /// It could not be connected to.
    Open(OpenError),
}

/// Why a connector test cannot take its device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeError {
    /// A firmware update runs.
    Updating,
    /// A page is still doing something with a device.
    Working,
}

/// The device a connector test has.
struct Tested {
    device: Device,
    /// Its uid, once the test connected it.
    uid: Option<String>,
}

impl Tested {
    /// Whether the device `target` names (of `uid`, if known) may be the
    /// one tested, so that a connection to it would disturb the test: on
    /// the same serial port, whatever is tested there, or an OSRP device
    /// not known to be another one. A device takes the host that greeted
    /// it last, over whichever transport.
    fn may_be(&self, target: &DeviceTarget, uid: Option<&str>) -> bool {
        let port = match target {
            DeviceTarget::Serial(port) => Some(port.as_str()),
            _ => None,
        };
        let ports = port.zip(self.device.port());
        if ports.is_some_and(|(a, b)| same_port(a, b)) {
            return true;
        }
        if !matches!(
            self.device,
            Device::Osrp(_) | Device::OsrpTcp(_) | Device::OsrpBle(_)
        ) {
            return false;
        }
        let tested = self.uid.as_deref().or(self.device.uid());
        match uid.or(target.uid()).zip(tested) {
            Some((a, b)) => a.eq_ignore_ascii_case(b),
            // Two ports are two devices.
            None => ports.is_none(),
        }
    }
}

/// The connection to manage a device found, one at a time.
#[derive(Clone)]
pub struct FoundDevices {
    inner: Arc<Inner>,
}

struct Inner {
    reach: Arc<dyn Reach>,
    /// How long a session nobody used stays open.
    idle: Duration,
    /// Held only briefly: never while connecting or saying goodbye.
    session: Mutex<Option<Session>>,
    /// Held while a session is opened, so that one opens at a time.
    opening: Mutex<()>,
    /// Whether a session may be open: in setup.
    allowed: Mutex<Check>,
    /// Whether the session must stay open whatever else: a firmware
    /// update of the device runs.
    busy: Mutex<Check>,
    /// Whether the track profile uses a device: the race's connection
    /// needs it then.
    wanted: Mutex<Wanted>,
    /// The device a connector test has, until it is over.
    tested: Mutex<Option<Tested>>,
    /// Held by everyone working with a device ([`Managed`]).
    work: Arc<()>,
}

impl Inner {
    /// Whether nobody works with a device now.
    fn at_rest(&self) -> bool {
        Arc::strong_count(&self.work) == 1
    }

    /// Whether a connector test has the device `target` names, or one that
    /// may be it.
    fn in_test(&self, target: &DeviceTarget, uid: Option<&str>) -> bool {
        let tested = self.tested.lock_or_recover();
        tested
            .as_ref()
            .is_some_and(|tested| tested.may_be(target, uid))
    }
}

struct Session {
    target: DeviceTarget,
    device: osrp::Osrp,
    address: Option<String>,
    used: Instant,
}

impl Session {
    fn uid(&self) -> String {
        self.device.controller.hello().uid
    }
}

/// A device managed now. While one is held, no connector test and no
/// connection of the race takes the device away.
pub struct Managed {
    pub target: DeviceTarget,
    pub controller: Arc<OsrpController>,
    /// The network address connected to, if any.
    pub address: Option<String>,
    /// Marks the work with it ([`Inner::work`]).
    _work: Arc<()>,
}

impl FoundDevices {
    /// Sessions over `reach`; a thread closes one nobody uses, one whose
    /// connection ended and one open when a run begins.
    pub fn new(reach: Arc<dyn Reach>) -> FoundDevices {
        FoundDevices::idling(reach, IDLE)
    }

    /// As [`new`](Self::new), with a session nobody used for `idle` closed.
    pub(crate) fn idling(reach: Arc<dyn Reach>, idle: Duration) -> FoundDevices {
        let inner = Arc::new(Inner {
            reach,
            idle,
            session: Mutex::new(None),
            opening: Mutex::new(()),
            allowed: Mutex::new(Arc::new(|| true)),
            busy: Mutex::new(Arc::new(|| false)),
            wanted: Mutex::new(Arc::new(|_, _| false)),
            tested: Mutex::new(None),
            work: Arc::new(()),
        });
        let weak = Arc::downgrade(&inner);
        let _ = thread::Builder::new()
            .name("osrp-found_devices".into())
            .spawn(move || reap(&weak));
        FoundDevices { inner }
    }

    /// Sets what says whether a session may be open (in setup), whether
    /// it must stay open (an update of the device runs) and whether the
    /// track profile uses its device.
    pub fn set_rules(&self, allowed: Check, busy: Check, wanted: Wanted) {
        *self.inner.allowed.lock_or_recover() = allowed;
        *self.inner.busy.lock_or_recover() = busy;
        *self.inner.wanted.lock_or_recover() = wanted;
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
                _work: self.inner.work.clone(),
            })
    }

    /// The session with `target`: the one open, or a new one (which ends
    /// any other). Connecting takes up to seconds; meanwhile no session
    /// is open, and nothing else waits for it but another `open`. Refused
    /// for a device a connector test has.
    pub fn open(&self, target: &DeviceTarget) -> Result<Managed, ManageError> {
        let _opening = self.inner.opening.lock_or_recover();
        let old = {
            let mut session = self.inner.session.lock_or_recover();
            let open = session
                .as_mut()
                .filter(|open| open.target == *target && open.device.controller.ended().is_none());
            let uid = open.as_ref().map(|open| open.uid());
            if self.inner.in_test(target, uid.as_deref()) {
                return Err(ManageError::InTest);
            }
            if let Some(open) = open {
                open.used = Instant::now();
                return Ok(Managed {
                    target: target.clone(),
                    controller: open.device.controller.clone(),
                    address: open.address.clone(),
                    _work: self.inner.work.clone(),
                });
            }
            session.take()
        };
        if let Some(old) = old {
            end(old);
        }
        let (device, address) = self
            .inner
            .reach
            .manage(target, osrp::Timing::default())
            .map_err(ManageError::Open)?;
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
            _work: self.inner.work.clone(),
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

    /// Leaves `device` to a connector test until [`test_over`]: ends the
    /// session that may be with it, by whatever name or transport, and
    /// opens none meanwhile. Waits for one being opened and for what a
    /// page is doing; refused, with everything left as it was, if that
    /// takes too long or a firmware update runs.
    ///
    /// [`test_over`]: Self::test_over
    pub fn take_for_test(&self, device: &Device) -> Result<(), TakeError> {
        // Named first, so that no page begins anything new with it.
        *self.inner.tested.lock_or_recover() = Some(Tested {
            device: device.clone(),
            uid: None,
        });
        let taken = self.end_for_test();
        if taken.is_err() {
            self.test_over();
        }
        taken
    }

    fn end_for_test(&self) -> Result<(), TakeError> {
        drop(self.inner.opening.lock_or_recover());
        let deadline = Instant::now() + WORK_WAIT;
        while !self.inner.at_rest() {
            if Instant::now() >= deadline {
                return Err(TakeError::Working);
            }
            thread::sleep(Duration::from_millis(5));
        }
        // An update a page asked for has begun by now.
        let busy = self.inner.busy.lock_or_recover().clone();
        if busy() {
            return Err(TakeError::Updating);
        }
        let _opening = self.inner.opening.lock_or_recover();
        let old = self
            .inner
            .session
            .lock_or_recover()
            .take_if(|open| self.inner.in_test(&open.target, Some(&open.uid())));
        if let Some(old) = old {
            tracing::debug!("the session with {} ends for a test", old.target.link());
            end(old);
        }
        Ok(())
    }

    /// The device tested has this uid, so others can be told from it.
    pub fn tested_uid(&self, uid: &str) {
        if let Some(tested) = self.inner.tested.lock_or_recover().as_mut() {
            tested.uid = Some(uid.to_owned());
        }
    }

    /// The connector test is over: its device can be managed again.
    pub fn test_over(&self) {
        *self.inner.tested.lock_or_recover() = None;
    }
}

/// Closes the session when nobody used it for a while, when a run begins,
/// when the track profile uses its device (whose port the race's
/// connection needs) or when its connection ended; ends with the sessions.
fn reap(inner: &Weak<Inner>) {
    loop {
        thread::sleep(Duration::from_millis(100));
        let Some(inner) = inner.upgrade() else {
            return;
        };
        let allowed = inner.allowed.lock_or_recover().clone();
        let busy = inner.busy.lock_or_recover().clone();
        let wanted = inner.wanted.lock_or_recover().clone();
        // Not while a session is opened or closed by hand.
        let _opening = inner.opening.lock_or_recover();
        let over = inner.session.lock_or_recover().take_if(|session| {
            session.device.controller.ended().is_some()
                || (!busy()
                    && (!allowed()
                        || session.used.elapsed() >= inner.idle
                        || (inner.at_rest() && wanted(&session.target, &session.uid()))))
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
                .reopening(Box::new(move |_| {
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
        let found_devices = FoundDevices::idling(Arc::new(reach), Duration::from_secs(1));
        let in_setup = Arc::new(AtomicBool::new(true));
        let allowed = in_setup.clone();
        found_devices.set_rules(
            Arc::new(move || allowed.load(Ordering::SeqCst)),
            Arc::new(|| false),
            Arc::new(|_, _| false),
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
    fn a_device_tested_is_told_from_others_where_it_can_be() {
        let tested = |device: Device, uid: Option<&str>| Tested {
            device,
            uid: uid.map(str::to_owned),
        };
        let at = |link: &str| DeviceTarget::parse(link).unwrap();
        let usb = tested(Device::Osrp("COM7".into()), None);
        assert!(usb.may_be(&at(r"serial:\\.\com7"), None));
        assert!(!usb.may_be(&at("serial:COM8"), Some("5BA2")));
        // Until its uid is known, it may be any on the network.
        assert!(usb.may_be(&at("tcp:5BA2"), None));
        let usb = tested(Device::Osrp("COM7".into()), Some("5BA2"));
        assert!(usb.may_be(&at("tcp:5BA2"), None));
        assert!(usb.may_be(&at("ble:5BA2"), None));
        assert!(!usb.may_be(&at("tcp:7C1F"), None));
        assert!(usb.may_be(&at("tcp:192.0.2.9:7350"), None));
        assert!(!usb.may_be(&at("tcp:192.0.2.9:7350"), Some("7C1F")));
        let network = Device::OsrpTcp(OsrpTarget::Uid("5BA2".into()));
        let network = tested(network, None);
        assert!(network.may_be(&at("serial:COM7"), Some("5BA2")));
        assert!(network.may_be(&at("serial:COM7"), None));
        assert!(!network.may_be(&at("ble:7C1F"), None));
        // Another kind of controller only shares a port.
        let cockpitxp = tested(Device::CockpitXpDue("COM7".into()), None);
        assert!(cockpitxp.may_be(&at("serial:COM7"), Some("5BA2")));
        assert!(!cockpitxp.may_be(&at("tcp:5BA2"), None));
        assert!(!tested(Device::RpiGpio, None).may_be(&at("serial:COM7"), None));
    }

    #[test]
    fn a_session_ends_once_the_track_profile_uses_its_device() {
        let reach = FakeReach::default();
        let fake = fake_device("5BA2");
        reach
            .ports
            .lock_or_recover()
            .insert("COM7".into(), fake.clone());
        let found_devices = FoundDevices::idling(Arc::new(reach), Duration::from_secs(3600));
        let target = DeviceTarget::Serial("COM7".into());
        let managed = found_devices.open(&target).unwrap();
        let wanted = target.clone();
        found_devices.set_rules(
            Arc::new(|| true),
            Arc::new(|| false),
            Arc::new(move |target, uid| *target == wanted && uid == "5BA2"),
        );
        // Not in the middle of what a page does with it.
        thread::sleep(Duration::from_millis(300));
        assert!(managed.controller.ended().is_none());
        drop(managed);
        let until = Instant::now() + Duration::from_secs(10);
        while fake.lock().unwrap().received_starting("BYE").is_empty() {
            assert!(Instant::now() < until, "still open");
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
