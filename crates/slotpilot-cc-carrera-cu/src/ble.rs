//! The Control Unit over Bluetooth LE, through Carrera AppConnect (plugged
//! into the Control Unit's PC unit socket).
//!
//! AppConnect advertises as `Control_Unit` and has one service with two
//! characteristics: the host writes each request, a frame without the
//! serial port's `"` and `$`, to one (write without response) and hears
//! each answer as one notification of the other ([`codec::ble_frame`]
//! takes it with or without its leading letter). No pairing: hosts
//! connect and subscribe. It takes one connection at a time, so the
//! Carrera app must be closed.
//!
//! [`Bluetooth`] finds a Control Unit, by its address if the track profile
//! gives one, else the first one found: the one reached last first, then
//! those the system knows, then, if allowed now, those a scan finds.
//! [`BleLink`] carries the frames and bridges a short break itself: it
//! reaches the peripheral remembered again within a few seconds, without
//! scanning, as the OSRP connector does, and the poll loop sends the mask
//! again. It works through the small traits [`Central`] and [`Link`]:
//! [`btle`] implements them with `btleplug` for the real radio, the
//! `fake` module with the fake Control Unit for tests.
//!
//! [`codec::ble_frame`]: crate::codec::ble_frame

pub mod btle;

use std::io;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::InterruptionFlag;
use slotpilot_core::{LockExt, RwLockExt};
use uuid::Uuid;

use crate::codec::ble_frame;
use crate::link::Transport;
use crate::poll::{Cu, OpenError, Options, Timing, start};

/// The AppConnect service.
pub const SERVICE: Uuid = Uuid::from_u128(0x39df7777_b1b4_b90b_57f1_7144ae4e4a6a);
/// The characteristic the host writes to.
pub const TO_CU: Uuid = Uuid::from_u128(0x39df8888_b1b4_b90b_57f1_7144ae4e4a6a);
/// The characteristic the Control Unit notifies on.
pub const FROM_CU: Uuid = Uuid::from_u128(0x39df9999_b1b4_b90b_57f1_7144ae4e4a6a);
/// The name AppConnect advertises.
pub const NAME: &str = "Control_Unit";

/// The pause after connecting before the first request: without it the
/// first one is often lost.
pub const SETTLE: Duration = Duration::from_millis(150);

/// How long reaching the peripheral remembered may take at most, all
/// steps together, when going on after a break.
const AGAIN_WITHIN: Duration = Duration::from_secs(4);

/// Why a Control Unit could not be reached over Bluetooth LE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BleError {
    /// No Bluetooth adapter, it is switched off, or the service may not
    /// use it.
    Unavailable(String),
    /// Connecting failed, e.g. it is out of range, switched off, connected
    /// to another program, or lacks the AppConnect service.
    Connect(String),
    /// It refused the subscription to its notifications.
    Subscribe(String),
    /// No Control Unit (with this address, if one is given) was reached;
    /// `searched` tells whether a scan looked for it (not while a run is in
    /// progress).
    NotFound {
        address: Option<String>,
        searched: bool,
    },
}

impl std::fmt::Display for BleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BleError::Unavailable(why) => write!(f, "Bluetooth is not available: {why}"),
            BleError::Connect(why) => write!(f, "cannot connect over Bluetooth: {why}"),
            BleError::Subscribe(why) => {
                write!(f, "the Control Unit refused the subscription: {why}")
            }
            BleError::NotFound { address, searched } => {
                match address {
                    Some(address) => write!(f, "no Control Unit at {address} found")?,
                    None => write!(f, "no Control Unit found")?,
                }
                if !searched {
                    write!(f, ", and no search runs while a run is in progress")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for BleError {}

impl From<BleError> for OpenError {
    fn from(e: BleError) -> OpenError {
        OpenError::Ble(e)
    }
}

/// A peripheral that is a Control Unit (by its name or service).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The system's id of the peripheral, for reaching it in this process.
    pub id: String,
    /// Its Bluetooth address where the system tells it (not on macOS,
    /// which gives the id only).
    pub address: Option<String>,
    pub name: Option<String>,
}

impl Found {
    /// Whether it is the one at `address` (any case): its address, or the
    /// system's id where there is no address.
    pub fn is_at(&self, address: &str) -> bool {
        self.address
            .as_deref()
            .is_some_and(|own| own.eq_ignore_ascii_case(address))
            || self.id.eq_ignore_ascii_case(address)
    }

    /// What tells it apart: its address, else the system's id.
    pub fn address_or_id(&self) -> &str {
        self.address.as_deref().unwrap_or(&self.id)
    }
}

/// The Bluetooth LE radio, as far as the Control Unit needs it. Its
/// methods block.
pub trait Central: Send + Sync {
    /// The Control Units: with `scan`, those advertising within that
    /// time; without, those the system knows already.
    fn peripherals(&self, scan: Option<Duration>) -> Result<Vec<Found>, BleError>;
    /// Connects to the peripheral `id`, finds the characteristics and
    /// subscribes, giving up at `until` if given.
    fn connect(&self, id: &str, until: Option<Instant>) -> Result<Box<dyn Link>, BleError>;
}

/// A connection to one Control Unit. Dropping it disconnects.
pub trait Link: Send {
    /// Writes one frame, without response.
    fn write(&mut self, frame: &[u8]) -> io::Result<()>;
    /// The next notification, waiting up to `wait`; `None` if none came.
    /// Fails once the link is gone.
    fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>>;
}

/// How far to look for a Control Unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    /// Only the peripheral reached last, e.g. to go on after a break.
    Remembered,
    /// Also the peripherals the system knows and, if allowed now, a scan.
    Everywhere,
}

/// Says whether a scan may run now.
pub type ScanAllowed = Arc<dyn Fn() -> bool + Send + Sync>;

/// Finds Control Units over Bluetooth LE.
pub struct Bluetooth {
    central: Arc<dyn Central>,
    /// How long a scan listens.
    scan: Duration,
    again_within: Duration,
    /// The Control Unit reached last.
    remembered: Mutex<Option<Found>>,
    scan_allowed: RwLock<ScanAllowed>,
}

impl Bluetooth {
    /// Scans `scan` long when it scans.
    pub fn new(central: Arc<dyn Central>, scan: Duration) -> Bluetooth {
        Bluetooth {
            central,
            scan,
            again_within: AGAIN_WITHIN,
            remembered: Mutex::new(None),
            scan_allowed: RwLock::new(Arc::new(|| true)),
        }
    }

    /// Sets how long reaching the peripheral remembered may take.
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

    /// Connects to the Control Unit at `address`, else to the first one
    /// found, and subscribes; see the module documentation for where it
    /// looks. With [`Search::Remembered`] it gives up after a few seconds.
    pub fn connect(
        &self,
        address: Option<&str>,
        search: Search,
    ) -> Result<(Box<dyn Link>, Found), BleError> {
        let wanted = |found: &Found| address.is_none_or(|address| found.is_at(address));
        let until = (search == Search::Remembered).then(|| Instant::now() + self.again_within);
        let remembered = self.remembered.lock_or_recover().clone().filter(wanted);
        let mut failed = None;
        if let Some(found) = &remembered {
            match self.central.connect(&found.id, until) {
                Ok(link) => return Ok((link, found.clone())),
                Err(e) => {
                    tracing::debug!("Control Unit: not at {}: {e}", found.id);
                    failed = Some(e);
                }
            }
        }
        let mut searched = false;
        if search == Search::Everywhere {
            let mut scans = vec![None];
            if self.may_scan() {
                scans.push(Some(self.scan));
                searched = true;
            }
            for scan in scans {
                for found in self.central.peripherals(scan)? {
                    if !wanted(&found) || remembered.as_ref().is_some_and(|r| r.id == found.id) {
                        continue;
                    }
                    match self.central.connect(&found.id, None) {
                        Ok(link) => {
                            *self.remembered.lock_or_recover() = Some(found.clone());
                            return Ok((link, found));
                        }
                        Err(e) => {
                            tracing::debug!("Control Unit: not at {}: {e}", found.id);
                            failed = Some(e);
                        }
                    }
                }
            }
        }
        Err(match failed {
            Some(e @ (BleError::Subscribe(_) | BleError::Unavailable(_))) => e,
            _ => BleError::NotFound {
                address: address.map(str::to_owned),
                searched,
            },
        })
    }

    /// The Control Units nearby, by a scan; none is connected to. Not
    /// while scanning is not allowed.
    pub fn nearby(&self) -> Result<Vec<Found>, BleError> {
        if !self.may_scan() {
            return Err(BleError::NotFound {
                address: None,
                searched: false,
            });
        }
        self.central.peripherals(Some(self.scan))
    }
}

/// Reaches the Control Unit again after a break.
pub type Reopen = Box<dyn FnMut() -> Result<Box<dyn Link>, BleError> + Send>;

/// Carries frames over a [`Link`]: each request one write, each answer one
/// notification, and reaches the Control Unit again after a break.
pub struct BleLink {
    link: Option<Box<dyn Link>>,
    reopen: Reopen,
    settle: Duration,
    renewed: bool,
    /// Set from a break until the Control Unit answers again.
    interruption: Arc<InterruptionFlag>,
}

impl BleLink {
    pub fn new(link: Box<dyn Link>, reopen: Reopen) -> BleLink {
        BleLink {
            link: Some(link),
            reopen,
            settle: SETTLE,
            renewed: false,
            interruption: Arc::new(InterruptionFlag::new()),
        }
    }

    /// Sets the pause after reconnecting.
    pub fn settle(mut self, settle: Duration) -> BleLink {
        self.settle = settle;
        self
    }

    /// The link, reached again if it broke; fails if it cannot be.
    fn link(&mut self) -> io::Result<&mut Box<dyn Link>> {
        if self.link.is_none() {
            let link = (self.reopen)().map_err(io::Error::other)?;
            tracing::info!("Control Unit: Bluetooth link back");
            thread::sleep(self.settle);
            self.link = Some(link);
            self.renewed = true;
        }
        Ok(self.link.as_mut().expect("set above"))
    }

    /// Lets go of a broken link, to reach it again with the next request.
    fn broke(&mut self, error: &io::Error) {
        tracing::debug!("Control Unit: Bluetooth link broke: {error}");
        // Before the link is let go of, which may take a moment. The
        // Control Unit is not known to keep every pass of a break.
        self.interruption.begin(false);
        self.link = None;
    }
}

impl Transport for BleLink {
    fn send(&mut self, frame: &[u8]) -> io::Result<()> {
        let result = self.link()?.write(frame);
        if let Err(e) = &result {
            self.broke(e);
            // Once more, reaching it again.
            return self.link()?.write(frame);
        }
        result
    }

    fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        let Some(link) = self.link.as_mut() else {
            return Ok(None);
        };
        match link.receive(wait) {
            Ok(notification) => Ok(notification.map(|n| ble_frame(&n))),
            Err(e) => {
                // The request is lost; the next one reaches it again.
                self.broke(&e);
                Ok(None)
            }
        }
    }

    fn renewed(&mut self) -> bool {
        std::mem::take(&mut self.renewed)
    }

    fn interruptions(&self) -> Option<Arc<InterruptionFlag>> {
        Some(self.interruption.clone())
    }
}

/// How the service tells the Control Unit at `address` (its Bluetooth
/// address, or the system's id of it) apart from others:
/// `carrera-cu-ble:<address>`.
pub fn device_id(address: &str) -> String {
    format!("carrera-cu-ble:{address}")
}

/// Connects to the Control Unit at `address`, else the first one found,
/// and starts polling it; a break is bridged by reaching it again.
pub fn open(
    bluetooth: Arc<Bluetooth>,
    address: Option<&str>,
    timing: Timing,
) -> Result<Cu, OpenError> {
    open_with(bluetooth, address, timing, SETTLE)
}

/// [`open`] with `settle` as the pause after connecting.
pub fn open_with(
    bluetooth: Arc<Bluetooth>,
    address: Option<&str>,
    timing: Timing,
    settle: Duration,
) -> Result<Cu, OpenError> {
    let (link, found) = bluetooth.connect(address, Search::Everywhere)?;
    thread::sleep(settle);
    let id = found.id.clone();
    let reopen: Reopen = Box::new(move || {
        bluetooth
            .connect(Some(&id), Search::Remembered)
            .map(|(link, _)| link)
    });
    start(
        BleLink::new(link, reopen).settle(settle),
        Options {
            timing,
            device_id: Some(device_id(found.address_or_id())),
        },
    )
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use slotpilot_cc::{Controller, Drive, TrackEvent};

    use super::*;
    use crate::codec::Key;
    use crate::fake::{FakeCu, FakeRadio, Settings};
    use crate::tests::until_the_end;

    const WAIT: Duration = Duration::from_secs(3);

    fn timing() -> Timing {
        Timing {
            answer: Duration::from_millis(100),
            gap: Duration::from_millis(1),
            mode_settle: Duration::ZERO,
            version_tries: 2,
            ..Timing::default()
        }
    }

    fn radio_with(cu: &FakeCu) -> Arc<FakeRadio> {
        let radio = Arc::new(FakeRadio::default());
        radio.add("dev-1", Some("C0:FF:EE:00:00:01"), cu.clone());
        radio
    }

    fn bluetooth(radio: &Arc<FakeRadio>) -> Arc<Bluetooth> {
        Arc::new(Bluetooth::new(radio.clone(), Duration::from_millis(10)))
    }

    fn open(bluetooth: Arc<Bluetooth>, address: Option<&str>) -> Result<Cu, OpenError> {
        open_with(bluetooth, address, timing(), Duration::from_millis(5))
    }

    fn until(cu: &Cu, wanted: impl Fn(&TrackEvent) -> bool) {
        loop {
            let event = cu.connection.events.recv_timeout(WAIT).expect("an event");
            if wanted(&event) {
                return;
            }
        }
    }

    #[test]
    fn the_first_control_unit_is_found_and_answers_without_letters() {
        let fake = FakeCu::default();
        let radio = radio_with(&fake);
        let cu = open(bluetooth(&radio), None).unwrap();
        let info = cu.connection.controller.info();
        assert_eq!(info.firmware.as_deref(), Some("5337"));
        assert_eq!(
            info.device_id.as_deref(),
            Some("carrera-cu-ble:C0:FF:EE:00:00:01")
        );
        fake.pass(1);
        until(&cu, |event| {
            matches!(event, TrackEvent::Pass { lane: 0, .. })
        });
        // Requests go without the serial port's framing.
        assert!(fake.state().received.iter().all(|frame| frame[0] != b'"'));
    }

    #[test]
    fn answers_with_their_letter_are_taken_too() {
        let fake = FakeCu::new(Settings {
            ble_letters: true,
            ..Settings::default()
        });
        let radio = radio_with(&fake);
        let cu = open(bluetooth(&radio), None).unwrap();
        fake.pass(2);
        until(&cu, |event| {
            matches!(event, TrackEvent::Pass { lane: 1, .. })
        });
    }

    #[test]
    fn the_control_unit_at_the_address_given_is_taken() {
        let other = FakeCu::new(Settings {
            version: "5336".into(),
            ..Settings::default()
        });
        let wanted = FakeCu::default();
        let radio = Arc::new(FakeRadio::default());
        radio.add("dev-1", Some("C0:FF:EE:00:00:01"), other.clone());
        radio.add("dev-2", Some("C0:FF:EE:00:00:02"), wanted);
        let cu = open(bluetooth(&radio), Some("c0:ff:ee:00:00:02")).unwrap();
        assert_eq!(
            cu.connection.controller.info().firmware.as_deref(),
            Some("5337")
        );
        assert!(other.state().received.is_empty());
        let error = open(bluetooth(&radio), Some("C0:FF:EE:00:00:09")).err();
        assert!(
            matches!(
                error,
                Some(OpenError::Ble(BleError::NotFound { searched: true, .. }))
            ),
            "{error:?}"
        );
    }

    #[test]
    fn no_scan_runs_while_it_is_not_allowed() {
        let fake = FakeCu::default();
        let radio = radio_with(&fake);
        radio.peripheral("dev-1", |p| p.known = false);
        let bluetooth = bluetooth(&radio);
        bluetooth.set_scan_allowed(Arc::new(|| false));
        let error = open(bluetooth.clone(), None).err();
        assert!(
            matches!(
                error,
                Some(OpenError::Ble(BleError::NotFound {
                    searched: false,
                    ..
                }))
            ),
            "{error:?}"
        );
        assert_eq!(radio.scans.load(Ordering::SeqCst), 0);
        bluetooth.set_scan_allowed(Arc::new(|| true));
        assert!(open(bluetooth, None).is_ok());
        assert_eq!(radio.scans.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_short_break_is_bridged_and_the_mask_sent_again() {
        let fake = FakeCu::default();
        let radio = radio_with(&fake);
        let cu = open(bluetooth(&radio), None).unwrap();
        cu.controller.set_mask(0b1000_0000);
        thread::sleep(Duration::from_millis(30));
        let scans = radio.scans.load(Ordering::SeqCst);
        radio.cut("dev-1");
        fake.pass(3);
        until(&cu, |event| {
            matches!(event, TrackEvent::Pass { lane: 2, .. })
        });
        assert_eq!(radio.connects("dev-1"), 2);
        assert_eq!(
            radio.scans.load(Ordering::SeqCst),
            scans,
            "scanned to go on"
        );
        let masks = || {
            fake.state()
                .received
                .iter()
                .filter(|frame| frame.as_slice() == b":088")
                .count()
        };
        let until = Instant::now() + WAIT;
        while masks() < 2 && Instant::now() < until {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(masks(), 2);
        assert_eq!(cu.controller.ended(), None);
        assert_eq!(cu.controller.interruption(), None);
    }

    #[test]
    fn a_break_is_said_from_the_moment_it_is_noticed() {
        let fake = FakeCu::default();
        let radio = radio_with(&fake);
        let link = radio.connect("dev-1", None).unwrap();
        let mut link = BleLink::new(link, Box::new(|| Err(BleError::Connect("gone".into()))));
        let interruption = link.interruptions().unwrap();
        assert_eq!(interruption.get(), None);
        radio.cut("dev-1");
        assert_eq!(link.receive(Duration::from_millis(50)).unwrap(), None);
        assert!(!interruption.get().unwrap().events_kept);
        // It goes on until the poll loop has an answer again.
        assert!(link.send(b"?").is_err());
        assert!(interruption.get().is_some());
    }

    #[test]
    fn a_control_unit_gone_for_good_ends_the_connection() {
        let fake = FakeCu::default();
        let radio = radio_with(&fake);
        let bluetooth = Arc::new(
            Bluetooth::new(radio.clone(), Duration::from_millis(10))
                .again_within(Duration::from_millis(100)),
        );
        let cu = open(bluetooth, None).unwrap();
        radio.peripheral("dev-1", |p| p.in_range = false);
        radio.cut("dev-1");
        until_the_end(&cu.connection.events);
        assert!(cu.controller.ended().is_some());
        assert_eq!(cu.controller.interruption(), None);
    }

    #[test]
    fn the_start_lights_work_over_the_air() {
        let fake = FakeCu::new(Settings {
            step: Duration::from_millis(20),
            ..Settings::default()
        });
        let radio = radio_with(&fake);
        let cu = open(bluetooth(&radio), None).unwrap();
        until(&cu, |event| {
            matches!(event, TrackEvent::Fuel { lane: 5, .. })
        });
        cu.connection.controller.set_drive(Drive::Countdown);
        until(&cu, |event| matches!(event, TrackEvent::LightsOut { .. }));
        assert_eq!(fake.state().presses, [Key::Start, Key::Start]);
    }

    #[test]
    fn the_list_nearby_connects_to_none() {
        let fake = FakeCu::default();
        let radio = radio_with(&fake);
        let nearby = bluetooth(&radio).nearby().unwrap();
        assert_eq!(nearby.len(), 1);
        assert_eq!(nearby[0].name.as_deref(), Some(NAME));
        assert_eq!(radio.connects("dev-1"), 0);
    }
}
