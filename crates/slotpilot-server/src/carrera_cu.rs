//! The Carrera Digital Control Unit as a device of the track: opening it
//! on its serial cable or over Bluetooth LE through `slotpilot-cc-carrera-cu`.
//!
//! Only opening is wired up so far: the service takes its passes, sectors
//! and start lights like any main device's, but does not yet follow its
//! start key, fuel and pit lane (see `docs/development/controllers.md`).

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use slotpilot_cc_carrera_cu::ble::{Bluetooth, Central, ScanAllowed, btle};
use slotpilot_cc_carrera_cu::{self as cu, Cu, OpenError};
use slotpilot_core::LockExt;

use crate::connector::{Failure, Opened, port_failure};
use crate::protocol::ControllerError;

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
    fn from(cu: Cu) -> Opened {
        let controller = cu.controller;
        let closed = controller.clone();
        Opened {
            connection: cu.connection,
            box_number: None,
            address: None,
            ended: Box::new(move || controller.ended().map(|ended| ended.to_string())),
            close: Box::new(move || closed.close()),
            osrp: None,
            leds: None,
        }
    }
}
