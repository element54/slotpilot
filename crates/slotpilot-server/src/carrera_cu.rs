//! The Carrera Digital Control Unit as a device of the track: opening it
//! on its serial cable or over Bluetooth LE through `slotpilot-cc-carrera-cu`.
//!
//! Only opening is wired up so far: the service takes its passes, sectors
//! and start lights like any main device's, but does not yet follow its
//! start key, fuel and pit lane (see `docs/development/controllers.md`).

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use slotpilot_cc_carrera_cu::ble::{Bluetooth, Central, ScanAllowed, btle};
use slotpilot_cc_carrera_cu::{self as cu, Cu, OpenError};
use slotpilot_core::LockExt;

use crate::connector::{Failure, Opened, port_failure};
use crate::protocol::ControllerError;

/// How a Control Unit over Bluetooth LE is told apart, before its address
/// (`slotpilot_cc_carrera_cu::ble::device_id`).
const BLE_ID: &str = "carrera-cu-ble:";

/// How long a scan for Control Units listens.
const SCAN: Duration = Duration::from_secs(5);

/// Control Units over Bluetooth LE: the radio is opened the first time
/// one is wanted, and no scan runs while a run is under way.
#[derive(Clone)]
pub struct CuBluetooth {
    inner: Arc<Inner>,
}

struct Inner {
    /// Makes the radio on first use.
    make: Box<dyn Fn() -> Arc<dyn Central> + Send + Sync>,
    bluetooth: OnceLock<Arc<Bluetooth>>,
    scan_allowed: Mutex<Option<ScanAllowed>>,
    scan: Duration,
    search: Mutex<CuSearchDto>,
}

/// The search for Control Units over Bluetooth LE, for the track profile
/// editor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = CarreraCuSearch)]
pub struct CuSearchDto {
    /// A search runs; the Control Units are those of the one before.
    pub searching: bool,
    /// What the last search found, empty before the first.
    pub devices: Vec<CuFoundDto>,
    /// Why the last search failed, e.g. no Bluetooth adapter.
    #[schema(required = true)]
    pub error: Option<String>,
}

/// A Control Unit (Carrera AppConnect) nearby, as the search found it
/// without connecting to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = CarreraCuFound)]
pub struct CuFoundDto {
    /// Its advertised name, e.g. `Control_Unit`; `null` for none.
    #[schema(required = true)]
    pub name: Option<String>,
    /// What a track profile names it by: its Bluetooth address, else (on
    /// macOS) the system's id of it.
    pub address: String,
}

impl Default for CuBluetooth {
    /// The computer's own Bluetooth adapter.
    fn default() -> CuBluetooth {
        CuBluetooth::with(Box::new(|| Arc::new(btle::BtleCentral::new())), SCAN)
    }
}

impl CuBluetooth {
    /// Over the radio `make` makes, e.g. a fake one in tests.
    pub fn with(make: Box<dyn Fn() -> Arc<dyn Central> + Send + Sync>, scan: Duration) -> Self {
        CuBluetooth {
            inner: Arc::new(Inner {
                make,
                bluetooth: OnceLock::new(),
                scan_allowed: Mutex::new(None),
                scan,
                search: Mutex::new(CuSearchDto::default()),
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

    fn bluetooth(&self) -> Arc<Bluetooth> {
        self.inner
            .bluetooth
            .get_or_init(|| {
                let bluetooth = Bluetooth::new((self.inner.make)(), self.inner.scan);
                if let Some(allowed) = self.inner.scan_allowed.lock_or_recover().clone() {
                    bluetooth.set_scan_allowed(allowed);
                }
                Arc::new(bluetooth)
            })
            .clone()
    }

    /// Starts a search for Control Units nearby, unless one runs; refused
    /// (with `false`) while a scan is not allowed.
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
        let started = std::thread::Builder::new()
            .name("carrera-cu-search".into())
            .spawn(move || {
                let found = this.bluetooth().nearby();
                let mut search = this.inner.search.lock_or_recover();
                search.searching = false;
                match found {
                    Ok(nearby) => {
                        search.devices = nearby
                            .into_iter()
                            .map(|found| CuFoundDto {
                                address: found.address_or_id().to_owned(),
                                name: found.name,
                            })
                            .collect();
                        search.error = None;
                    }
                    Err(e) => {
                        tracing::warn!("cannot search for Control Units: {e}");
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
    pub fn search(&self) -> CuSearchDto {
        self.inner.search.lock_or_recover().clone()
    }

    /// Connects to the Control Unit at `address`, else the first one found.
    pub fn open(&self, address: Option<&str>) -> Result<Cu, Failure> {
        cu::ble::open(self.bluetooth(), address, cu::Timing::default()).map_err(Failure::from)
    }
}

impl From<OpenError> for Failure {
    fn from(error: OpenError) -> Failure {
        use cu::ble::BleError;
        let code = match &error {
            OpenError::Port(e) => port_failure(e),
            OpenError::Ble(e) => match e {
                BleError::Unavailable(_) => ControllerError::BluetoothUnavailable,
                BleError::Subscribe(_) | BleError::Connect(_) => ControllerError::Unreachable,
                BleError::NotFound { .. } => ControllerError::NotInRange,
            },
            OpenError::Io(_) => ControllerError::Io,
            OpenError::NoAnswer => ControllerError::NoAnswer,
        };
        Failure {
            error: code,
            detail: Some(error.to_string()),
        }
    }
}

impl From<Cu> for Opened {
    /// Over Bluetooth LE with the address it was reached at.
    fn from(cu: Cu) -> Opened {
        let controller = cu.controller;
        let closed = controller.clone();
        let address = cu
            .connection
            .controller
            .info()
            .device_id
            .and_then(|id| id.strip_prefix(BLE_ID).map(str::to_owned));
        Opened {
            connection: cu.connection,
            box_number: None,
            address,
            cu: Some(controller.clone()),
            ended: Box::new(move || controller.ended().map(|ended| ended.to_string())),
            close: Box::new(move || closed.close()),
            osrp: None,
            leds: None,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use slotpilot_cc_carrera_cu::fake::FakeRadio;

    /// Control Units over the fake `radio`, scanning briefly.
    pub fn fake(radio: &Arc<FakeRadio>) -> CuBluetooth {
        let radio = radio.clone();
        CuBluetooth::with(Box::new(move || radio.clone()), Duration::from_millis(10))
    }
}
