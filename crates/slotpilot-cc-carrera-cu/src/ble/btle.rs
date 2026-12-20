//! The real Bluetooth LE radio through `btleplug`: BlueZ over D-Bus on
//! Linux and the Raspberry Pi, WinRT on Windows, CoreBluetooth on macOS.
//!
//! `btleplug` is asynchronous; this crate is not. A runtime of its own on
//! one thread (`carrera-cu-ble`) runs every Bluetooth call, and the
//! methods here wait for their result. The adapter is opened on first use,
//! so a service that never uses a Control Unit over Bluetooth never
//! touches it.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::io::{self, ErrorKind};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use btleplug::api::{
    Central as _, CentralEvent, CentralState, CharPropFlags, Characteristic, Manager as _,
    Peripheral as _, RetrievePeripheralsOptions, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures_util::StreamExt;
use slotpilot_core::LockExt;
use tokio::runtime::Runtime;

use super::{BleError, Central, FROM_CU, Found, Link, NAME, SERVICE, TO_CU};

/// How long connecting to a peripheral may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// How long finding its services or subscribing may take.
const SETUP_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a write may take.
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);
/// How long disconnecting may take.
const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// The runtime every Bluetooth call runs on; made once, never dropped.
fn runtime() -> Result<&'static Runtime, BleError> {
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("carrera-cu-ble")
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| BleError::Unavailable(e.clone()))
}

/// Runs `work` on the Bluetooth runtime and waits for it.
fn block<F>(work: F) -> Result<F::Output, BleError>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let (done, result) = mpsc::sync_channel(1);
    runtime()?.spawn(async move {
        let _ = done.send(work.await);
    });
    result
        .recv()
        .map_err(|_| BleError::Unavailable("the Bluetooth runtime stopped".into()))
}

/// Runs `work` with a time limit.
async fn within<T>(
    limit: Duration,
    work: impl Future<Output = btleplug::Result<T>>,
) -> btleplug::Result<T> {
    tokio::time::timeout(limit, work)
        .await
        .unwrap_or(Err(btleplug::Error::TimedOut(limit)))
}

/// `step`, but no later than `until` if given.
fn limit(step: Duration, until: Option<Instant>) -> Duration {
    until.map_or(step, |until| {
        step.min(until.saturating_duration_since(Instant::now()))
    })
}

fn unavailable(e: btleplug::Error) -> BleError {
    BleError::Unavailable(e.to_string())
}

/// The computer's first Bluetooth adapter.
#[derive(Default)]
pub struct BtleCentral {
    adapter: Mutex<Option<Adapter>>,
    /// The peripherals seen, by their id as text.
    peripherals: Mutex<BTreeMap<String, Peripheral>>,
}

impl BtleCentral {
    pub fn new() -> BtleCentral {
        BtleCentral::default()
    }

    /// The adapter, opened on first use; fails while there is none or it
    /// is switched off.
    fn adapter(&self) -> Result<Adapter, BleError> {
        let mut adapter = self.adapter.lock_or_recover();
        if adapter.is_none() {
            let opened = block(async {
                let manager = Manager::new().await?;
                let adapters = manager.adapters().await?;
                Ok::<_, btleplug::Error>(adapters.into_iter().next())
            })?
            .map_err(unavailable)?
            .ok_or_else(|| BleError::Unavailable("no Bluetooth adapter found".into()))?;
            *adapter = Some(opened);
        }
        let adapter = adapter.clone().expect("opened above");
        let state = block({
            let adapter = adapter.clone();
            async move { adapter.adapter_state().await }
        })?
        .map_err(unavailable)?;
        if state == CentralState::PoweredOff {
            return Err(BleError::Unavailable("Bluetooth is switched off".into()));
        }
        Ok(adapter)
    }
}

/// The Control Units among `all`, by their name or the service they
/// advertise; with `seen`, only those.
async fn control_units(
    all: Vec<Peripheral>,
    seen: Option<&BTreeSet<String>>,
) -> Vec<(Peripheral, Found)> {
    let mut found = Vec::new();
    for peripheral in all {
        let id = peripheral.id().to_string();
        if seen.is_some_and(|seen| !seen.contains(&id)) {
            continue;
        }
        let Ok(Some(properties)) = peripheral.properties().await else {
            continue;
        };
        let name = properties.local_name.or(properties.advertisement_name);
        if name.as_deref() != Some(NAME) && !properties.services.contains(&SERVICE) {
            continue;
        }
        // macOS gives no addresses, only zeros.
        let address = properties.address.to_string();
        let address = (address != "00:00:00:00:00:00").then_some(address);
        found.push((peripheral, Found { id, address, name }));
    }
    found
}

impl Central for BtleCentral {
    fn peripherals(&self, scan: Option<Duration>) -> Result<Vec<Found>, BleError> {
        let adapter = self.adapter()?;
        let found = block(async move {
            let Some(scan) = scan else {
                let mut all = adapter.peripherals().await?;
                let known = adapter
                    .retrieve_peripherals(RetrievePeripheralsOptions {
                        identifiers: None,
                        services: Some(vec![SERVICE]),
                    })
                    .await
                    .unwrap_or_default();
                for peripheral in known {
                    if !all.iter().any(|p| p.id() == peripheral.id()) {
                        all.push(peripheral);
                    }
                }
                return Ok(control_units(all, None).await);
            };
            let mut events = adapter.events().await?;
            // AppConnect may not advertise its service, so no filter.
            adapter.start_scan(ScanFilter::default()).await?;
            let mut seen = BTreeSet::new();
            let listening = async {
                while let Some(event) = events.next().await {
                    if let CentralEvent::DeviceDiscovered(id)
                    | CentralEvent::DeviceUpdated(id)
                    | CentralEvent::ServicesAdvertisement { id, .. }
                    | CentralEvent::RssiUpdate { id, .. } = event
                    {
                        seen.insert(id.to_string());
                    }
                }
            };
            let _ = tokio::time::timeout(scan, listening).await;
            let _ = adapter.stop_scan().await;
            let all = adapter.peripherals().await?;
            Ok::<_, btleplug::Error>(control_units(all, Some(&seen)).await)
        })?
        .map_err(unavailable)?;
        tracing::debug!(
            "Control Unit: Bluetooth peripherals: {:?}",
            found.iter().map(|(_, f)| f).collect::<Vec<_>>()
        );
        let mut peripherals = self.peripherals.lock_or_recover();
        for (peripheral, f) in &found {
            peripherals.insert(f.id.clone(), peripheral.clone());
        }
        Ok(found.into_iter().map(|(_, f)| f).collect())
    }

    fn connect(&self, id: &str, until: Option<Instant>) -> Result<Box<dyn Link>, BleError> {
        self.adapter()?;
        let peripheral = self
            .peripherals
            .lock_or_recover()
            .get(id)
            .cloned()
            .ok_or_else(|| BleError::Connect(format!("peripheral {id} is not known")))?;
        let connecting = peripheral.clone();
        let characteristics = block(async move {
            if !connecting.is_connected().await.unwrap_or(false) {
                within(limit(CONNECT_TIMEOUT, until), connecting.connect()).await?;
            }
            within(limit(SETUP_TIMEOUT, until), connecting.discover_services()).await?;
            Ok::<_, btleplug::Error>(connecting.characteristics())
        })?
        .map_err(|e| BleError::Connect(e.to_string()))?;
        let find = |uuid| {
            characteristics
                .iter()
                .find(|c| c.uuid == uuid && c.service_uuid == SERVICE)
                .cloned()
        };
        let (Some(to_cu), Some(from_cu)) = (find(TO_CU), find(FROM_CU)) else {
            disconnect(&peripheral);
            return Err(BleError::Connect(
                "the device lacks the AppConnect characteristics".into(),
            ));
        };
        let mut link = BtleLink {
            peripheral,
            write_type: if to_cu
                .properties
                .contains(CharPropFlags::WRITE_WITHOUT_RESPONSE)
            {
                WriteType::WithoutResponse
            } else {
                WriteType::WithResponse
            },
            to_cu,
            incoming: None,
            stop: None,
        };
        link.subscribe(from_cu, until)?;
        Ok(Box::new(link))
    }
}

/// A connected Control Unit's AppConnect service.
struct BtleLink {
    peripheral: Peripheral,
    to_cu: Characteristic,
    write_type: WriteType,
    /// The notifications; ends when the link is gone.
    incoming: Option<Receiver<Vec<u8>>>,
    /// Ends the task that forwards the notifications.
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

impl BtleLink {
    fn subscribe(
        &mut self,
        from_cu: Characteristic,
        until: Option<Instant>,
    ) -> Result<(), BleError> {
        let peripheral = self.peripheral.clone();
        let (sender, receiver) = mpsc::channel();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let notifications = block({
            let peripheral = peripheral.clone();
            async move {
                // Listen before subscribing, so nothing is missed.
                let notifications = peripheral.notifications().await?;
                within(limit(SETUP_TIMEOUT, until), peripheral.subscribe(&from_cu)).await?;
                Ok::<_, btleplug::Error>(notifications)
            }
        })?
        .map_err(|e| BleError::Subscribe(e.to_string()))?;
        let id = peripheral.id();
        runtime()?.spawn(async move {
            let mut notifications = notifications;
            let mut stopped = stopped;
            let mut check = tokio::time::interval(Duration::from_millis(500));
            loop {
                tokio::select! {
                    notification = notifications.next() => match notification {
                        Some(n) if n.uuid == FROM_CU => {
                            if sender.send(n.value).is_err() {
                                break;
                            }
                        }
                        Some(_) => {}
                        None => break,
                    },
                    _ = check.tick() => {
                        if !peripheral.is_connected().await.unwrap_or(false) {
                            tracing::debug!("Control Unit: Bluetooth link to {id} is gone");
                            break;
                        }
                    }
                    _ = &mut stopped => break,
                }
            }
        });
        self.incoming = Some(receiver);
        self.stop = Some(stop);
        Ok(())
    }
}

impl Link for BtleLink {
    fn write(&mut self, frame: &[u8]) -> io::Result<()> {
        let peripheral = self.peripheral.clone();
        let to_cu = self.to_cu.clone();
        let write_type = self.write_type;
        let frame = frame.to_vec();
        block(async move {
            within(WRITE_TIMEOUT, peripheral.write(&to_cu, &frame, write_type)).await
        })
        .map_err(io::Error::other)?
        .map_err(|e| match e {
            btleplug::Error::NotConnected => io::Error::new(ErrorKind::NotConnected, e),
            btleplug::Error::TimedOut(_) => io::Error::new(ErrorKind::TimedOut, e),
            e => io::Error::other(e),
        })
    }

    fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        let Some(incoming) = self.incoming.as_ref() else {
            std::thread::sleep(wait);
            return Ok(None);
        };
        match incoming.recv_timeout(wait) {
            Ok(notification) => Ok(Some(notification)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::new(
                ErrorKind::ConnectionReset,
                "the Bluetooth link is gone",
            )),
        }
    }
}

impl Drop for BtleLink {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        disconnect(&self.peripheral);
    }
}

/// Disconnects and waits for it a moment, so connecting again right after
/// is not undone by it.
fn disconnect(peripheral: &Peripheral) {
    let peripheral = peripheral.clone();
    let _ = block(async move { within(DISCONNECT_TIMEOUT, peripheral.disconnect()).await });
}
