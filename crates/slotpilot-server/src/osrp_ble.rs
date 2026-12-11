//! OSRP devices over Bluetooth LE: reaching one by its uid, and the search
//! for devices nearby that the track profile editor and the connector test
//! start by hand.
//!
//! The radio is opened the first time it is needed, so a service that
//! never uses Bluetooth never touches it. Scans run only on demand: when a
//! page asks, or when the service must find a device it has not reached
//! before, and never while a run is under way (`scan_allowed`). Pairing is
//! left to the operating system.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;

use serde::Serialize;
use slotpilot_cc_osrp::ble::{BleTiming, Central, Nearby, Reached, ScanAllowed, btle};
use slotpilot_cc_osrp::{BleError, BleStream, Bluetooth, Info, OpenError, Search};

/// The search for devices nearby and the connections to them, shared by
/// the service's connection, the connector test and the search a page
/// starts.
#[derive(Clone)]
pub struct OsrpBluetooth {
    inner: Arc<Inner>,
}

struct Inner {
    /// Makes the radio on first use.
    make: Box<dyn Fn() -> Arc<dyn Central> + Send + Sync>,
    bluetooth: OnceLock<Bluetooth>,
    scan_allowed: Mutex<Option<ScanAllowed>>,
    timing: BleTiming,
    search: Mutex<SearchDto>,
}

impl Default for OsrpBluetooth {
    /// The computer's own Bluetooth adapter.
    fn default() -> OsrpBluetooth {
        OsrpBluetooth::with(
            Box::new(|| Arc::new(btle::BtleCentral::new())),
            BleTiming::default(),
        )
    }
}

impl OsrpBluetooth {
    /// Over the radio `make` makes, e.g. a fake one in tests.
    pub fn with(
        make: Box<dyn Fn() -> Arc<dyn Central> + Send + Sync>,
        timing: BleTiming,
    ) -> OsrpBluetooth {
        OsrpBluetooth {
            inner: Arc::new(Inner {
                make,
                bluetooth: OnceLock::new(),
                scan_allowed: Mutex::new(None),
                timing,
                search: Mutex::new(SearchDto::default()),
            }),
        }
    }

    /// Sets what says whether a scan may run now: not while a run is under
    /// way.
    pub fn set_scan_allowed(&self, allowed: ScanAllowed) {
        if let Some(bluetooth) = self.inner.bluetooth.get() {
            bluetooth.set_scan_allowed(allowed.clone());
        }
        *lock(&self.inner.scan_allowed) = Some(allowed);
    }

    fn bluetooth(&self) -> &Bluetooth {
        self.inner.bluetooth.get_or_init(|| {
            let bluetooth = Bluetooth::new((self.inner.make)(), self.inner.timing);
            if let Some(allowed) = lock(&self.inner.scan_allowed).clone() {
                bluetooth.set_scan_allowed(allowed);
            }
            bluetooth
        })
    }

    /// Connects to the device with `uid`; with [`Search::Remembered`] only
    /// where it was reached last.
    pub fn connect(&self, uid: &str, search: Search) -> Result<BleStream, OpenError> {
        self.bluetooth()
            .connect(uid, search)
            .map_err(OpenError::Ble)
    }

    /// Starts a search for devices nearby, unless one runs; refused (with
    /// `false`) while a scan is not allowed.
    pub fn start_search(&self) -> bool {
        let allowed = lock(&self.inner.scan_allowed)
            .clone()
            .is_none_or(|allowed| allowed());
        if !allowed {
            return false;
        }
        {
            let mut search = lock(&self.inner.search);
            if search.searching {
                return true;
            }
            search.searching = true;
        }
        let this = self.clone();
        let started = thread::Builder::new()
            .name("osrp-ble-search".into())
            .spawn(move || {
                let found = this.bluetooth().nearby();
                let mut search = lock(&this.inner.search);
                search.searching = false;
                match found {
                    Ok(nearby) => {
                        search.devices = nearby.into_iter().map(BleDeviceDto::of).collect();
                        search.error = None;
                    }
                    Err(e) => {
                        tracing::warn!("cannot search for Bluetooth devices: {e}");
                        search.error = Some(e.to_string());
                    }
                }
            });
        if started.is_err() {
            lock(&self.inner.search).searching = false;
        }
        true
    }

    /// The last search and whether one runs.
    pub fn search(&self) -> SearchDto {
        lock(&self.inner.search).clone()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The search for OSRP devices over Bluetooth LE.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = BleSearch)]
pub struct SearchDto {
    /// A search runs; the devices are those of the one before.
    pub searching: bool,
    /// What the last search found, empty before the first.
    pub devices: Vec<BleDeviceDto>,
    /// Why the last search failed, e.g. no Bluetooth adapter.
    #[schema(required = true)]
    pub error: Option<String>,
}

/// A device nearby that offers the OSRP service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = BleDevice)]
pub struct BleDeviceDto {
    /// Its advertised name, e.g. `OSRP Basement`.
    #[schema(required = true)]
    pub name: Option<String>,
    /// Its uid: from its scan response, or as it answered (now or while
    /// connected to this service).
    #[schema(required = true)]
    pub uid: Option<String>,
    #[schema(required = true)]
    pub board: Option<String>,
    #[schema(required = true)]
    pub firmware: Option<String>,
    pub reached: BleReached,
    /// The system's own words when connecting failed.
    #[schema(required = true)]
    pub detail: Option<String>,
}

/// Whether connecting to a device nearby worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BleReached {
    /// Its scan response named its uid, so it was not connected to.
    Advertised,
    /// It answered.
    Answered,
    /// This service is connected to it, so it was left alone.
    InUse,
    /// It refused the encrypted connection: not paired with this computer,
    /// or its bond was cleared at the device.
    NotPaired,
    /// Connecting failed otherwise.
    Failed,
}

impl BleDeviceDto {
    fn of(nearby: Nearby) -> BleDeviceDto {
        let with = |info: Option<Info>, reached, detail| BleDeviceDto {
            name: nearby.name.clone(),
            uid: info.as_ref().map(|info| info.uid.to_ascii_uppercase()),
            board: info.as_ref().map(|info| info.board.clone()),
            firmware: info.as_ref().map(|info| info.firmware.clone()),
            reached,
            detail,
        };
        match nearby.reached {
            Reached::Advertised(uid) => BleDeviceDto {
                uid: Some(uid.to_ascii_uppercase()),
                ..with(None, BleReached::Advertised, None)
            },
            Reached::Answered(info) => with(Some(info), BleReached::Answered, None),
            Reached::InUse(info) => with(info, BleReached::InUse, None),
            Reached::Failed(e @ BleError::Subscribe(_)) => {
                with(None, BleReached::NotPaired, Some(e.to_string()))
            }
            Reached::Failed(e) => with(None, BleReached::Failed, Some(e.to_string())),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::{Duration, Instant};

    use slotpilot_cc_osrp::fake::FakeAir;

    use super::*;

    pub fn fake(air: &Arc<FakeAir>) -> OsrpBluetooth {
        let air = air.clone();
        OsrpBluetooth::with(
            Box::new(move || air.clone()),
            BleTiming {
                scan: Duration::from_millis(10),
                greet: Duration::from_secs(2),
            },
        )
    }

    fn searched(bluetooth: &OsrpBluetooth) -> SearchDto {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let search = bluetooth.search();
            if !search.searching {
                return search;
            }
            assert!(Instant::now() < until, "the search does not end");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_search_lists_the_devices_nearby_with_their_uid() {
        let air = Arc::new(FakeAir::default());
        air.add("a", Some("OSRP Basement"), 23);
        let stranger = air.add("b", Some("OSRP Garage"), 23);
        stranger.lock().unwrap().bonded = false;
        let bluetooth = fake(&air);
        assert!(bluetooth.start_search());
        let search = searched(&bluetooth);
        assert_eq!(search.error, None);
        assert_eq!(search.devices.len(), 2);
        assert_eq!(search.devices[0].uid.as_deref(), Some("F00D"));
        assert_eq!(search.devices[0].reached, BleReached::Answered);
        assert_eq!(search.devices[0].board.as_deref(), Some("fake"));
        assert_eq!(search.devices[1].name.as_deref(), Some("OSRP Garage"));
        assert_eq!(search.devices[1].reached, BleReached::NotPaired);
        assert!(search.devices[1].detail.is_some());
    }

    #[test]
    fn no_search_runs_while_a_run_is_under_way() {
        let air = Arc::new(FakeAir::default());
        let bluetooth = fake(&air);
        bluetooth.set_scan_allowed(Arc::new(|| false));
        assert!(!bluetooth.start_search());
        assert!(!bluetooth.search().searching);
        assert_eq!(air.scans.load(std::sync::atomic::Ordering::SeqCst), 0);
    }
}
