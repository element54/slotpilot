//! OSRP devices over Bluetooth LE: reaching one by its uid, and the search
//! for devices nearby that the track profile editor and the connector test
//! start by hand.
//!
//! The radio is opened the first time it is needed, so a service that
//! never uses Bluetooth never touches it. Scans run only on demand: when a
//! page asks, or when the service must find a device it has not reached
//! before, and never while a run is under way (`scan_allowed`). The search
//! connects to no device: it lists each by the uid its scan response
//! carries, or as this process reached it before. Pairing is left to the
//! operating system.

use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use serde::Serialize;
use slotpilot_cc_osrp::ble::{BleTiming, Central, Nearby, Reached, ScanAllowed, btle};
use slotpilot_cc_osrp::{BleStream, Bluetooth, OpenError, Search};
use slotpilot_core::LockExt;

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
        *self.inner.scan_allowed.lock_or_recover() = Some(allowed);
    }

    fn bluetooth(&self) -> &Bluetooth {
        self.inner.bluetooth.get_or_init(|| {
            let bluetooth = Bluetooth::new((self.inner.make)(), self.inner.timing);
            if let Some(allowed) = self.inner.scan_allowed.lock_or_recover().clone() {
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
        let allowed = self
            .inner
            .scan_allowed
            .lock_or_recover()
            .clone()
            .is_none_or(|allowed| allowed());
        if !allowed {
            return false;
        }
        {
            let mut search = self.inner.search.lock_or_recover();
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
                let mut search = this.inner.search.lock_or_recover();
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
            self.inner.search.lock_or_recover().searching = false;
        }
        true
    }

    /// The last search and whether one runs.
    pub fn search(&self) -> SearchDto {
        self.inner.search.lock_or_recover().clone()
    }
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

/// A device nearby that offers the OSRP service, as the search found it
/// without connecting to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = BleDevice)]
pub struct BleDeviceDto {
    /// Its advertised name, e.g. `OSRP Basement`, else the name it gave
    /// when this service last reached it; `null` for neither.
    #[schema(required = true)]
    pub name: Option<String>,
    /// Its uid: from its scan response, else as it answered when this
    /// service last reached it; `null` if neither, so it cannot be picked.
    #[schema(required = true)]
    pub uid: Option<String>,
    /// Its board and firmware as it answered when this service last
    /// reached it; `null` if it never did since the service started.
    #[schema(required = true)]
    pub board: Option<String>,
    #[schema(required = true)]
    pub firmware: Option<String>,
    pub reached: BleReached,
}

/// How a device nearby is known; the search connects to none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BleReached {
    /// Its scan response names its uid (as the OSRP specification asks).
    Advertised,
    /// Its scan response has no uid; it is known as it answered when this
    /// service last reached it (e.g. for a race).
    Remembered,
    /// This service is connected to it now.
    InUse,
    /// Its scan response has no uid and this service never reached it: it
    /// cannot be told apart, so it cannot be picked.
    Unidentified,
}

impl BleDeviceDto {
    fn of(nearby: Nearby) -> BleDeviceDto {
        let (uid, info, reached) = match nearby.reached {
            Reached::Advertised { uid, info } => (Some(uid), info, BleReached::Advertised),
            Reached::Remembered(info) => (None, Some(info), BleReached::Remembered),
            Reached::InUse(info) => (None, info, BleReached::InUse),
            Reached::Unidentified => (None, None, BleReached::Unidentified),
        };
        BleDeviceDto {
            name: nearby.name.or_else(|| {
                info.as_ref()
                    .map(|info| info.name.clone())
                    .filter(|name| !name.is_empty())
            }),
            uid: uid
                .or_else(|| info.as_ref().map(|info| info.uid.clone()))
                .map(|uid| uid.to_ascii_uppercase()),
            board: info.as_ref().map(|info| info.board.clone()),
            firmware: info.as_ref().map(|info| info.firmware.clone()),
            reached,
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
    fn a_search_lists_the_devices_nearby_without_connecting() {
        let air = Arc::new(FakeAir::default());
        let advertising = air.add("a", Some("OSRP Basement"), 23);
        advertising.lock().unwrap().advertises_uid = true;
        let silent = air.add("b", Some("OSRP Garage"), 23);
        silent.lock().unwrap().device.lock().unwrap().uid = "BEEF".into();
        let bluetooth = fake(&air);
        assert!(bluetooth.start_search());
        let search = searched(&bluetooth);
        assert_eq!(search.error, None);
        assert_eq!(search.devices.len(), 2);
        assert_eq!(search.devices[0].uid.as_deref(), Some("F00D"));
        assert_eq!(search.devices[0].reached, BleReached::Advertised);
        assert_eq!(search.devices[0].board, None, "never reached");
        assert_eq!(search.devices[1].name.as_deref(), Some("OSRP Garage"));
        assert_eq!(search.devices[1].uid, None);
        assert_eq!(search.devices[1].reached, BleReached::Unidentified);
        for ble in [&advertising, &silent] {
            assert_eq!(ble.lock().unwrap().subscriptions, 0);
        }
        // Once reached for a race, the device without a uid is known.
        drop(bluetooth.connect("BEEF", Search::Everywhere).unwrap());
        thread::sleep(Duration::from_millis(50));
        assert!(bluetooth.start_search());
        let search = searched(&bluetooth);
        assert_eq!(search.devices[1].uid.as_deref(), Some("BEEF"));
        assert_eq!(search.devices[1].reached, BleReached::Remembered);
        assert_eq!(search.devices[1].board.as_deref(), Some("fake"));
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
