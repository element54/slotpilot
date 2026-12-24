//! OSRP over Bluetooth LE (section 3.2 of the specification): finding a
//! device by its uid and carrying the byte stream of lines over its two
//! characteristics.
//!
//! The device is a GATT server with the OSRP service. The host writes
//! lines to one characteristic (write without response) and hears the
//! device's lines as notifications of the other. Each piece carries at
//! most ATT_MTU − 3 bytes, and where a piece ends means nothing: a line may
//! span pieces and a piece may hold several lines. [`BleStream`] joins
//! and cuts them, so the session code reads and writes it like a serial
//! port.
//!
//! The link must be encrypted, so the device has to be paired (bonded)
//! with this computer once. SlotPilot never pairs: that happens in the
//! operating system's Bluetooth settings (or `bluetoothctl` on a Raspberry
//! Pi). It only connects and subscribes; a device that is not paired, or
//! whose bond it has cleared, refuses the subscription, which
//! [`BleError::Subscribe`] reports.
//!
//! Devices are found by scanning for the service and are told apart only
//! by their `uid`, never by their name or Bluetooth address: the uid the
//! scan response carries as service data (AD type `0x21`), checked again
//! in the answer to `HELLO` once connected. [`Bluetooth`] connects only to
//! a peripheral that advertises the uid asked for or had it before,
//! remembers which peripheral had which uid (in memory) to reach it again
//! without scanning, and lists the devices nearby for a page without
//! connecting to any: by the uid their scan response carries, or as this
//! process reached them before. It works through the small traits [`Central`] and
//! [`Link`]: [`btle`] implements them with `btleplug` for the real radio,
//! and the `fake` module with a fake device for tests.

pub mod btle;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind, Read, Write};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use slotpilot_core::{CondvarExt, LockExt, RwLockExt};
use uuid::Uuid;

/// The OSRP service.
pub const SERVICE: Uuid = Uuid::from_u128(0xe851b854_500b_458e_b8c2_f2f49bc8574d);
/// The characteristic the host writes to (write without response).
pub const TO_DEVICE: Uuid = Uuid::from_u128(0x9c590e76_ae06_46bb_93cc_816239508219);
/// The characteristic the device notifies on.
pub const FROM_DEVICE: Uuid = Uuid::from_u128(0xc8fb700f_9b9b_4979_a065_a26059653a9d);

/// The ATT_MTU every link has at least.
pub const MIN_MTU: usize = 23;
/// What a write or notification carries besides its bytes.
const ATT_HEADER: usize = 3;

/// How long a read waits for a notification before it times out, as a
/// serial port does, so the session also sends in time.
const READ_WAIT: Duration = Duration::from_millis(20);

/// How long reaching the peripheral remembered may take at most, all
/// steps together, when going on after a break: well within the time a
/// connection has to come back, so that a second attempt fits in.
const AGAIN_WITHIN: Duration = Duration::from_secs(4);

/// Why a device could not be reached over Bluetooth LE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BleError {
    /// No Bluetooth adapter, it is switched off, or the service may not
    /// use it.
    Unavailable(String),
    /// Connecting to a device failed, e.g. it is out of range or switched
    /// off, or it lacks the OSRP service.
    Connect(String),
    /// The device refused the subscription to its notifications, which
    /// needs an encrypted link: it is not paired with this computer, or its
    /// bond was cleared at the device.
    Subscribe(String),
    /// No device with this uid was reached; `searched` tells whether a
    /// scan looked for it (not while a run is in progress).
    NotFound { uid: String, searched: bool },
    /// Searching is not possible now, as while a run is in progress.
    NotNow,
}

impl std::fmt::Display for BleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BleError::Unavailable(why) => write!(f, "Bluetooth is not available: {why}"),
            BleError::Connect(why) => write!(f, "cannot connect over Bluetooth: {why}"),
            BleError::Subscribe(why) => write!(
                f,
                "the device refused the encrypted connection ({why}): pair it in the \
                 operating system's Bluetooth settings, or remove it there and pair it \
                 again if its bond was cleared at the device"
            ),
            BleError::NotFound {
                uid,
                searched: true,
            } => write!(f, "no device with uid {uid} found over Bluetooth"),
            BleError::NotFound {
                uid,
                searched: false,
            } => write!(
                f,
                "the device with uid {uid} cannot be reached over Bluetooth, and no \
                 search runs while a run is in progress"
            ),
            BleError::NotNow => write!(f, "no Bluetooth search while a run is in progress"),
        }
    }
}

impl std::error::Error for BleError {}

/// A peripheral that offers the OSRP service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advertised {
    /// The system's id of the peripheral, only for reaching it again in
    /// this process; not the device's identity, which is its uid.
    pub id: String,
    /// Its advertised name, e.g. `OSRP Basement`, for people.
    pub name: Option<String>,
    /// The uid its scan response carries, if it does (section 3.2).
    pub uid: Option<String>,
}

/// The layout byte of the OSRP service data in a scan response.
const SERVICE_DATA_LAYOUT: u8 = 0x01;

/// The uid in the OSRP service data of a scan response: the layout byte
/// `0x01`, then the uid's bytes. `None` for another layout or no uid.
pub fn uid_from_service_data(data: &[u8]) -> Option<String> {
    let (&layout, uid) = data.split_first()?;
    if layout != SERVICE_DATA_LAYOUT || uid.is_empty() || uid.len() > 8 {
        return None;
    }
    Some(uid.iter().map(|b| format!("{b:02X}")).collect())
}

/// The Bluetooth LE radio, as far as OSRP needs it. Its methods block.
pub trait Central: Send + Sync {
    /// The peripherals with the OSRP service: with `scan`, those
    /// advertising it within that time; without, those the system knows
    /// already (e.g. paired ones), without scanning.
    fn peripherals(&self, scan: Option<Duration>) -> Result<Vec<Advertised>, BleError>;
    /// Connects to the peripheral `id` and finds the OSRP characteristics,
    /// giving up at `until` if given.
    fn connect(&self, id: &str, until: Option<Instant>) -> Result<Box<dyn Link>, BleError>;
}

/// A connection to one peripheral's OSRP service. Dropping it
/// disconnects.
pub trait Link: Send {
    /// The negotiated ATT_MTU.
    fn mtu(&self) -> usize;
    /// Subscribes to the device's notifications; from then on the device
    /// counts the link as its connection and takes what is written. Gives
    /// up at `until` if given.
    fn subscribe(&mut self, until: Option<Instant>) -> Result<(), BleError>;
    /// Writes one piece of at most ATT_MTU − 3 bytes, without response.
    fn write(&mut self, piece: &[u8]) -> io::Result<()>;
    /// The next notification, waiting up to `wait`; `None` if none came.
    /// Fails once the link is gone.
    fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>>;
}

/// A link to a device as a byte stream: reads join the notifications,
/// writes are cut into pieces that fit. Reads time out after a short
/// while without news, as on a serial port.
pub struct BleStream {
    link: Box<dyn Link>,
    /// A notification not read to its end yet.
    incoming: Vec<u8>,
    read: usize,
    /// Marks the peripheral as in use while the stream lives.
    _held: Option<Held>,
}

impl BleStream {
    /// Subscribes on `link` and makes it a stream. Nothing is written
    /// before, since the device drops what comes before the subscription.
    pub fn open(link: Box<dyn Link>) -> Result<BleStream, BleError> {
        BleStream::open_until(link, None)
    }

    /// [`BleStream::open`], giving up at `until` if given.
    fn open_until(mut link: Box<dyn Link>, until: Option<Instant>) -> Result<BleStream, BleError> {
        link.subscribe(until)?;
        Ok(BleStream {
            link,
            incoming: Vec::new(),
            read: 0,
            _held: None,
        })
    }

    /// Bytes per write.
    fn piece(&self) -> usize {
        self.link.mtu().max(MIN_MTU) - ATT_HEADER
    }
}

impl Read for BleStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.read >= self.incoming.len() {
            match self.link.receive(READ_WAIT)? {
                Some(piece) if !piece.is_empty() => {
                    self.incoming = piece;
                    self.read = 0;
                }
                _ => return Err(ErrorKind::TimedOut.into()),
            }
        }
        let rest = &self.incoming[self.read..];
        let n = rest.len().min(buffer.len());
        buffer[..n].copy_from_slice(&rest[..n]);
        self.read += n;
        Ok(n)
    }
}

impl Write for BleStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = bytes.len().min(self.piece());
        if n > 0 {
            self.link.write(&bytes[..n])?;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// How far to look for a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    /// Only the peripheral that had the uid last, e.g. to go on after a
    /// short break.
    Remembered,
    /// Also the peripherals the system knows and, if allowed now, a scan.
    Everywhere,
}

/// Times of finding devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BleTiming {
    /// How long a scan listens for devices.
    pub scan: Duration,
}

impl Default for BleTiming {
    fn default() -> BleTiming {
        BleTiming {
            scan: Duration::from_secs(6),
        }
    }
}

/// A device nearby, as a search found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nearby {
    pub id: String,
    /// Its advertised name.
    pub name: Option<String>,
    pub reached: Reached,
}

/// How a device nearby is known; none is connected to for the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reached {
    /// Its scan response names this uid.
    Advertised(String),
    /// Its scan response has no uid, but the peripheral had this one when
    /// this process last connected to it (e.g. for a race).
    Remembered(String),
    /// This service is connected to it now, with this uid if known.
    InUse(Option<String>),
    /// Its scan response has no uid and this process never reached it:
    /// it cannot be told apart, and is not connected to to find out.
    Unidentified,
}

/// What is known about the peripherals, in memory only.
#[derive(Default)]
struct Memory {
    /// The peripheral that had each uid last.
    by_uid: BTreeMap<String, String>,
    /// Peripherals with a stream open now.
    in_use: BTreeSet<String>,
}

impl Memory {
    /// The uid the peripheral `id` had last.
    fn uid_of(&self, id: &str) -> Option<String> {
        self.by_uid
            .iter()
            .find(|(_, peripheral)| *peripheral == id)
            .map(|(uid, _)| uid.clone())
    }
}

/// Marks a peripheral as in use until dropped.
struct Held {
    memory: Arc<Mutex<Memory>>,
    id: String,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.memory.lock_or_recover().in_use.remove(&self.id);
    }
}

/// Says whether a scan may run now.
pub type ScanAllowed = Arc<dyn Fn() -> bool + Send + Sync>;

/// Finds OSRP devices over Bluetooth LE by their uid and lists those
/// nearby; one connection attempt at a time to each peripheral and one
/// scan at a time, apart, so that neither a scan nor reaching another
/// peripheral holds back a connection to a peripheral remembered.
pub struct Bluetooth {
    central: Arc<dyn Central>,
    timing: BleTiming,
    /// How long reaching the peripheral remembered may take.
    again_within: Duration,
    memory: Arc<Mutex<Memory>>,
    /// The peripherals being connected to now.
    connecting: Mutex<BTreeSet<String>>,
    /// Told when one of `connecting` is done.
    connected: Condvar,
    /// Held while scanning.
    scanning: Mutex<()>,
    scan_allowed: RwLock<ScanAllowed>,
}

/// Claims a peripheral for one connection attempt until dropped.
struct Claim<'a> {
    bluetooth: &'a Bluetooth,
    id: String,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.bluetooth.connecting.lock_or_recover().remove(&self.id);
        self.bluetooth.connected.notify_all();
    }
}

impl Bluetooth {
    pub fn new(central: Arc<dyn Central>, timing: BleTiming) -> Bluetooth {
        Bluetooth {
            central,
            timing,
            again_within: AGAIN_WITHIN,
            memory: Arc::default(),
            connecting: Mutex::default(),
            connected: Condvar::new(),
            scanning: Mutex::new(()),
            scan_allowed: RwLock::new(Arc::new(|| true)),
        }
    }

    /// Sets how long reaching the peripheral remembered may take, all
    /// steps together.
    pub fn again_within(mut self, again_within: Duration) -> Bluetooth {
        self.again_within = again_within;
        self
    }

    /// Sets what says whether scanning is allowed now; it always is
    /// unless set.
    pub fn set_scan_allowed(&self, allowed: ScanAllowed) {
        *self.scan_allowed.write_or_recover() = allowed;
    }

    fn may_scan(&self) -> bool {
        let allowed = self.scan_allowed.read_or_recover().clone();
        allowed()
    }

    /// Connects to the device whose uid is `uid` (any case) and returns
    /// the stream to it, subscribed. Tries the peripheral that had the uid
    /// last first; with [`Search::Everywhere`] then those the system knows
    /// and, if allowed, those a scan finds, but only those that advertise
    /// the uid: a peripheral is never connected to just to find out what
    /// it is. The uid is checked again in the answer to `HELLO`. With
    /// [`Search::Remembered`], to go on after a break, it gives up after
    /// a few seconds.
    pub fn connect(&self, uid: &str, search: Search) -> Result<BleStream, BleError> {
        let until = (search == Search::Remembered).then(|| Instant::now() + self.again_within);
        self.connect_until(uid, search, until)
    }

    /// Connects again after a break, as [`connect`](Self::connect) with
    /// [`Search::Remembered`] does, giving up at `until` at the latest.
    pub fn connect_again(&self, uid: &str, until: Instant) -> Result<BleStream, BleError> {
        let until = until.min(Instant::now() + self.again_within);
        self.connect_until(uid, Search::Remembered, Some(until))
    }

    fn connect_until(
        &self,
        uid: &str,
        search: Search,
        until: Option<Instant>,
    ) -> Result<BleStream, BleError> {
        let uid = uid.to_ascii_uppercase();
        let mut tried = BTreeSet::new();
        let mut refused = None;
        let remembered = self.memory.lock_or_recover().by_uid.get(&uid).cloned();
        if let Some(id) = remembered {
            tried.insert(id.clone());
            match self.reach(&id, &uid, until) {
                Ok(stream) => return Ok(stream),
                Err(BleError::Subscribe(why)) => refused = Some(why),
                Err(e) => tracing::debug!("OSRP: {uid} not at {id}: {e}"),
            }
        }
        let mut searched = false;
        if search == Search::Everywhere {
            let mut scans = vec![None];
            if self.may_scan() {
                scans.push(Some(self.timing.scan));
                searched = true;
            }
            for scan in scans {
                let found = self.peripherals(scan)?;
                let found = found.into_iter().filter(|found| {
                    found
                        .uid
                        .as_ref()
                        .is_some_and(|u| u.eq_ignore_ascii_case(&uid))
                });
                for found in found {
                    let busy = self.memory.lock_or_recover().in_use.contains(&found.id);
                    if busy || !tried.insert(found.id.clone()) {
                        continue;
                    }
                    match self.reach(&found.id, &uid, None) {
                        Ok(stream) => return Ok(stream),
                        Err(BleError::Subscribe(why)) => {
                            let name = found.name.as_deref().unwrap_or(&found.id);
                            refused = Some(format!("{name}: {why}"));
                        }
                        Err(e) => tracing::debug!("OSRP: {uid} not at {}: {e}", found.id),
                    }
                }
            }
        }
        Err(match refused {
            Some(why) => BleError::Subscribe(why),
            None => BleError::NotFound { uid, searched },
        })
    }

    /// Connects to `id`, subscribes and marks it in use as the one with
    /// `uid`; gives up at `until` if given.
    fn reach(&self, id: &str, uid: &str, until: Option<Instant>) -> Result<BleStream, BleError> {
        let _claim = self.claim(id, until)?;
        let link = self.central.connect(id, until)?;
        let mut stream = BleStream::open_until(link, until)?;
        let mut memory = self.memory.lock_or_recover();
        memory.by_uid.insert(uid.to_owned(), id.to_owned());
        memory.in_use.insert(id.to_owned());
        stream._held = Some(Held {
            memory: self.memory.clone(),
            id: id.to_owned(),
        });
        Ok(stream)
    }

    /// Waits until no other attempt connects to `id`, then claims it;
    /// gives up at `until` if given.
    fn claim(&self, id: &str, until: Option<Instant>) -> Result<Claim<'_>, BleError> {
        let mut connecting = self.connecting.lock_or_recover();
        while connecting.contains(id) {
            let left = until.map_or(Duration::from_secs(1), |until| {
                until.saturating_duration_since(Instant::now())
            });
            if left.is_zero() {
                return Err(BleError::Connect(format!(
                    "another attempt is connecting to {id}"
                )));
            }
            connecting = self.connected.wait_timeout_or_recover(connecting, left).0;
        }
        connecting.insert(id.to_owned());
        Ok(Claim {
            bluetooth: self,
            id: id.to_owned(),
        })
    }

    /// The peripherals with the OSRP service, as
    /// [`Central::peripherals`] gives them, one scan at a time.
    fn peripherals(&self, scan: Option<Duration>) -> Result<Vec<Advertised>, BleError> {
        let _scanning = scan.map(|_| self.scanning.lock_or_recover());
        self.central.peripherals(scan)
    }

    /// Forgets that a peripheral had `uid`, e.g. when another device
    /// answered there.
    pub fn forget(&self, uid: &str) {
        self.memory
            .lock_or_recover()
            .by_uid
            .remove(&uid.to_ascii_uppercase());
    }

    /// Scans for devices and tells each one's uid without connecting to
    /// any: from its scan response, else as the peripheral answered when
    /// this process last reached it; one without either is
    /// [`Reached::Unidentified`]. Not while scanning is not allowed.
    pub fn nearby(&self) -> Result<Vec<Nearby>, BleError> {
        if !self.may_scan() {
            return Err(BleError::NotNow);
        }
        let found = self.peripherals(Some(self.timing.scan))?;
        let mut nearby = Vec::with_capacity(found.len());
        for Advertised { id, name, uid } in found {
            let reached = {
                let mut memory = self.memory.lock_or_recover();
                if let Some(uid) = &uid {
                    memory.by_uid.insert(uid.to_ascii_uppercase(), id.clone());
                }
                let known = memory.uid_of(&id);
                if memory.in_use.contains(&id) {
                    Reached::InUse(uid.or(known))
                } else {
                    match (uid, known) {
                        (Some(uid), _) => Reached::Advertised(uid),
                        (None, Some(uid)) => Reached::Remembered(uid),
                        (None, None) => Reached::Unidentified,
                    }
                }
            };
            nearby.push(Nearby { id, name, reached });
        }
        Ok(nearby)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::MutexGuard;
    use std::sync::atomic::Ordering;
    use std::thread;
    use std::time::Instant;

    use slotpilot_cc::TrackEvent;
    use slotpilot_cc_wiring::{Input, LaneConfig, Level, WiringConfig};

    use super::*;
    use crate::device::{OpenError, Options, Osrp, Reopen, start};
    use crate::fake::{FakeAir, FakeBle, FakeState};

    const WAIT: Duration = Duration::from_secs(3);

    fn config() -> WiringConfig {
        WiringConfig::new(
            [1, 2]
                .map(|number| {
                    LaneConfig::new(
                        Input {
                            number,
                            active: Level::Low,
                        },
                        None,
                    )
                })
                .to_vec(),
        )
    }

    fn timing() -> BleTiming {
        BleTiming {
            scan: Duration::from_millis(10),
        }
    }

    fn state(fake: &Arc<Mutex<FakeState>>) -> MutexGuard<'_, FakeState> {
        fake.lock().unwrap()
    }

    fn next(osrp: &Osrp) -> TrackEvent {
        osrp.connection.events.recv_timeout(WAIT).unwrap()
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let until = Instant::now() + WAIT;
        while !done() {
            assert!(Instant::now() < until, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Air with one paired device `F00D`, its state and the radio.
    fn one_device(mtu: usize) -> (Arc<FakeAir>, Arc<Mutex<FakeBle>>, Arc<Mutex<FakeState>>) {
        let air = Arc::new(FakeAir::default());
        let ble = air.add("dev-1", Some("OSRP Basement"), mtu);
        let fake = ble.lock().unwrap().device.clone();
        (air, ble, fake)
    }

    #[test]
    fn a_connection_runs_over_pieces_cut_anywhere() {
        let (air, ble, fake) = one_device(MIN_MTU);
        let stream = BleStream::open(air.connect("dev-1", None).unwrap()).unwrap();
        let osrp = start(stream, config(), Options::default()).unwrap();
        assert_eq!(osrp.controller.hello().uid, "F00D");
        state(&fake).set_input(2, Level::Low);
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 1, .. }));
        let ble = ble.lock().unwrap();
        // Every write fits the MTU, and lines longer than a piece made it.
        assert!(ble.written.iter().all(|&n| (1..=20).contains(&n)));
        assert!(ble.written.contains(&20));
        assert_eq!(state(&fake).received_starting("CFG IN").len(), 2);
        // Notifications were cut at odd places and joined lines too.
        assert!(ble.notified.iter().any(|&n| n < 5));
        assert!(ble.notified.iter().all(|&n| n <= 20));
        assert!(ble.lines_shared_a_piece);
    }

    #[test]
    fn a_larger_mtu_takes_whole_lines_in_one_write() {
        let (air, ble, _fake) = one_device(247);
        let stream = BleStream::open(air.connect("dev-1", None).unwrap()).unwrap();
        let _osrp = start(stream, config(), Options::default()).unwrap();
        let ble = ble.lock().unwrap();
        assert!(ble.written.iter().all(|&n| n <= 244));
        assert!(ble.written.iter().any(|&n| n > 20));
    }

    #[test]
    fn nothing_written_before_the_subscription_counts() {
        let (air, ble, fake) = one_device(MIN_MTU);
        let mut link = air.connect("dev-1", None).unwrap();
        link.write(b"C1 HELLO 1\n").unwrap();
        assert_eq!(ble.lock().unwrap().dropped, 1);
        assert!(state(&fake).received.is_empty());
        // The stream subscribes first, so the device hears it.
        let osrp = start(BleStream::open(link).unwrap(), config(), Options::default()).unwrap();
        assert_eq!(osrp.controller.hello().uid, "F00D");
        assert_eq!(ble.lock().unwrap().dropped, 1);
    }

    #[test]
    fn a_device_is_found_by_its_uid_among_others_and_remembered() {
        let air = Arc::new(FakeAir::default());
        let other = air.add("dev-1", Some("OSRP Garage"), MIN_MTU);
        other.lock().unwrap().device.lock().unwrap().uid = "BEEF".into();
        let wanted = air.add("dev-2", None, MIN_MTU);
        wanted.lock().unwrap().known = false;
        let bluetooth = Bluetooth::new(air.clone(), timing());
        let stream = bluetooth.connect("f00d", Search::Everywhere).unwrap();
        assert_eq!(air.scans.load(Ordering::SeqCst), 1);
        // The other one, advertising another uid, was never connected to.
        assert_eq!(other.lock().unwrap().subscriptions, 0);
        let osrp = start(stream, config(), Options::default()).unwrap();
        assert_eq!(osrp.controller.hello().uid, "F00D");
        osrp.controller.close();
        drop(osrp);
        // Next time it is reached at once, without a scan.
        thread::sleep(Duration::from_millis(50));
        let _stream = bluetooth.connect("F00D", Search::Remembered).unwrap();
        assert_eq!(air.scans.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_device_without_its_uid_in_the_scan_response_is_not_connected_to() {
        let (air, ble, _fake) = one_device(MIN_MTU);
        ble.lock().unwrap().advertises_uid = false;
        let bluetooth = Bluetooth::new(air, timing());
        let error = bluetooth.connect("F00D", Search::Everywhere).err().unwrap();
        assert!(matches!(error, BleError::NotFound { .. }), "{error:?}");
        assert_eq!(ble.lock().unwrap().subscriptions, 0);
    }

    #[test]
    fn a_device_not_paired_is_reported_as_such() {
        let (air, ble, _fake) = one_device(MIN_MTU);
        ble.lock().unwrap().bonded = false;
        let bluetooth = Bluetooth::new(air, timing());
        let error = bluetooth.connect("F00D", Search::Everywhere).err().unwrap();
        assert!(matches!(error, BleError::Subscribe(_)), "{error:?}");
        assert!(error.to_string().contains("pair it"), "{error}");
    }

    #[test]
    fn no_scan_runs_while_it_is_not_allowed() {
        let (air, ble, _fake) = one_device(MIN_MTU);
        ble.lock().unwrap().known = false;
        let bluetooth = Bluetooth::new(air.clone(), timing());
        bluetooth.set_scan_allowed(Arc::new(|| false));
        let error = bluetooth.connect("F00D", Search::Everywhere).err().unwrap();
        assert_eq!(
            error,
            BleError::NotFound {
                uid: "F00D".into(),
                searched: false
            }
        );
        assert_eq!(bluetooth.nearby().err(), Some(BleError::NotNow));
        assert_eq!(air.scans.load(Ordering::SeqCst), 0);
        bluetooth.set_scan_allowed(Arc::new(|| true));
        assert!(bluetooth.connect("F00D", Search::Everywhere).is_ok());
    }

    #[test]
    fn nothing_in_range_is_not_found() {
        let (air, ble, _fake) = one_device(MIN_MTU);
        ble.lock().unwrap().in_range = false;
        let bluetooth = Bluetooth::new(air, timing());
        let error = bluetooth.connect("F00D", Search::Everywhere).err().unwrap();
        assert_eq!(
            error,
            BleError::NotFound {
                uid: "F00D".into(),
                searched: true
            }
        );
    }

    #[test]
    fn a_short_break_goes_on_with_the_peripheral_remembered() {
        let (air, ble, fake) = one_device(MIN_MTU);
        let bluetooth = Arc::new(Bluetooth::new(air.clone(), timing()));
        let stream = bluetooth.connect("F00D", Search::Everywhere).unwrap();
        let again = bluetooth.clone();
        let reopen: Reopen<BleStream> =
            Box::new(move |until| again.connect_again("F00D", until).map_err(OpenError::Ble));
        let options = Options::default().expecting(Some("F00D")).reopening(reopen);
        let osrp = start(stream, config(), options).unwrap();
        let scans = air.scans.load(Ordering::SeqCst);
        // The device goes out of range for a moment; a car passes.
        ble.lock().unwrap().in_range = false;
        state(&fake).set_input(1, Level::Low);
        thread::sleep(Duration::from_millis(300));
        ble.lock().unwrap().in_range = true;
        assert!(matches!(next(&osrp), TrackEvent::Pass { lane: 0, .. }));
        wait_until("connected again", || state(&fake).hellos >= 2);
        assert!(osrp.controller.ended().is_none());
        assert_eq!(air.scans.load(Ordering::SeqCst), scans, "scanned to go on");
        assert_eq!(state(&fake).received_starting("CFG BEGIN").len(), 1);
    }

    #[test]
    fn a_scan_for_the_list_holds_back_no_reconnection() {
        let (air, _ble, _fake) = one_device(MIN_MTU);
        let slow = BleTiming {
            scan: Duration::from_secs(2),
        };
        let bluetooth = Arc::new(Bluetooth::new(air.clone(), slow));
        // Found among the peripherals the system knows, then remembered.
        drop(bluetooth.connect("F00D", Search::Everywhere).unwrap());
        assert_eq!(air.scans.load(Ordering::SeqCst), 0);
        let scanning = bluetooth.clone();
        let scan = thread::spawn(move || scanning.nearby());
        wait_until("the scan", || air.scans.load(Ordering::SeqCst) == 1);
        let began = Instant::now();
        let stream = bluetooth.connect("F00D", Search::Remembered).unwrap();
        assert!(
            began.elapsed() < Duration::from_secs(1),
            "{:?}",
            began.elapsed()
        );
        drop(stream);
        assert_eq!(scan.join().unwrap().map(|nearby| nearby.len()), Ok(1));
    }

    #[test]
    fn reaching_a_remembered_peripheral_again_gives_up_in_time() {
        let (air, ble, _fake) = one_device(MIN_MTU);
        let bluetooth = Bluetooth::new(air, timing()).again_within(Duration::from_millis(300));
        drop(bluetooth.connect("F00D", Search::Everywhere).unwrap());
        thread::sleep(Duration::from_millis(50));
        // The radio would take far longer than the time left to go on.
        ble.lock().unwrap().connect_delay = Duration::from_secs(20);
        let began = Instant::now();
        assert!(bluetooth.connect("F00D", Search::Remembered).is_err());
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
        // Less time is left before the connection ends.
        let bluetooth = bluetooth.again_within(Duration::from_secs(20));
        let began = Instant::now();
        let until = began + Duration::from_millis(100);
        assert!(bluetooth.connect_again("F00D", until).is_err());
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
    }

    #[test]
    fn reaching_one_peripheral_holds_back_no_other() {
        let air = Arc::new(FakeAir::default());
        let slow = air.add("dev-1", Some("OSRP Basement"), MIN_MTU);
        let other = air.add("dev-2", Some("OSRP Garage"), MIN_MTU);
        other.lock().unwrap().device.lock().unwrap().uid = "BEEF".into();
        let bluetooth = Arc::new(Bluetooth::new(air.clone(), timing()));
        drop(bluetooth.connect("F00D", Search::Everywhere).unwrap());
        drop(bluetooth.connect("BEEF", Search::Everywhere).unwrap());
        thread::sleep(Duration::from_millis(50));
        slow.lock().unwrap().connect_delay = Duration::from_secs(2);
        let reaching = bluetooth.clone();
        let first = thread::spawn(move || reaching.connect("F00D", Search::Remembered).is_ok());
        thread::sleep(Duration::from_millis(100));
        let began = Instant::now();
        let stream = bluetooth.connect("BEEF", Search::Remembered).unwrap();
        assert!(
            began.elapsed() < Duration::from_secs(1),
            "{:?}",
            began.elapsed()
        );
        drop(stream);
        assert!(first.join().unwrap());
    }

    #[test]
    fn the_newest_hello_takes_over() {
        let (air, _ble, fake) = one_device(MIN_MTU);
        let ours = start(
            BleStream::open(air.connect("dev-1", None).unwrap()).unwrap(),
            config(),
            Options::default(),
        )
        .unwrap();
        let theirs = start(
            BleStream::open(air.connect("dev-1", None).unwrap()).unwrap(),
            config(),
            Options::default(),
        )
        .unwrap();
        // The same wiring: the configuration in force is taken as it is.
        assert_eq!(state(&fake).received_starting("CFG BEGIN").len(), 1);
        state(&fake).set_input(1, Level::Low);
        assert!(matches!(next(&theirs), TrackEvent::Pass { lane: 0, .. }));
        drop(ours);
    }

    #[test]
    fn the_list_nearby_connects_to_no_device() {
        let air = Arc::new(FakeAir::default());
        let silent = air.add("dev-1", Some("OSRP Basement"), MIN_MTU);
        silent.lock().unwrap().advertises_uid = false;
        let stranger = air.add("dev-2", Some("OSRP Garage"), MIN_MTU);
        stranger.lock().unwrap().device.lock().unwrap().uid = "BEEF".into();
        let ours = air.add("dev-3", None, MIN_MTU);
        ours.lock().unwrap().device.lock().unwrap().uid = "CAFE".into();
        let bluetooth = Bluetooth::new(air.clone(), timing());
        let _stream = bluetooth.connect("CAFE", Search::Everywhere).unwrap();
        let subscriptions = |ble: &Arc<Mutex<FakeBle>>| ble.lock().unwrap().subscriptions;
        let before = [&silent, &stranger, &ours].map(subscriptions);
        let nearby = bluetooth.nearby().unwrap();
        assert_eq!(nearby.len(), 3);
        assert_eq!(nearby[0].reached, Reached::Unidentified);
        assert_eq!(nearby[0].name.as_deref(), Some("OSRP Basement"));
        assert_eq!(nearby[1].reached, Reached::Advertised("BEEF".into()));
        assert_eq!(nearby[2].reached, Reached::InUse(Some("CAFE".into())));
        assert_eq!([&silent, &stranger, &ours].map(subscriptions), before);
    }

    #[test]
    fn a_device_reached_before_is_listed_with_its_uid() {
        let air = Arc::new(FakeAir::default());
        let ble = air.add("dev-1", Some("OSRP Basement"), MIN_MTU);
        let bluetooth = Bluetooth::new(air.clone(), timing());
        drop(bluetooth.connect("F00D", Search::Everywhere).unwrap());
        ble.lock().unwrap().advertises_uid = false;
        thread::sleep(Duration::from_millis(50));
        let subscriptions = ble.lock().unwrap().subscriptions;
        let nearby = bluetooth.nearby().unwrap();
        assert_eq!(nearby[0].reached, Reached::Remembered("F00D".into()));
        assert_eq!(ble.lock().unwrap().subscriptions, subscriptions);
    }

    #[test]
    fn the_uid_is_read_from_the_service_data() {
        assert_eq!(
            uid_from_service_data(&[0x01, 0x7C, 0x1F, 0x0A, 0x93, 0xD2, 0xE4]).as_deref(),
            Some("7C1F0A93D2E4")
        );
        assert_eq!(uid_from_service_data(&[0x02, 0x7C]), None);
        assert_eq!(uid_from_service_data(&[0x01]), None);
        assert_eq!(uid_from_service_data(&[]), None);
    }
}
