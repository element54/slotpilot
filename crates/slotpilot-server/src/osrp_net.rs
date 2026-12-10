//! OSRP devices on the local network: reaching one at an address or by its
//! uid, found by mDNS. The search starts the first time it is needed and
//! then keeps running, so a device found once is reached at once.

use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use slotpilot_cc_osrp::{self as osrp, Discovery, Found, OpenError};
use slotpilot_store::OsrpTarget;

/// How long to wait for a device's announcement when it is not known yet.
const FIND_WAIT: Duration = Duration::from_secs(3);

/// The search for devices, shared by the service's connection, the
/// connector test and the list of devices found.
#[derive(Clone, Default)]
pub struct OsrpNetwork {
    discovery: Arc<Mutex<Option<Arc<Discovery>>>>,
}

impl OsrpNetwork {
    /// The search, started on first use.
    fn discovery(&self) -> Result<Arc<Discovery>, String> {
        let mut discovery = self
            .discovery
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(discovery) = discovery.as_ref() {
            return Ok(discovery.clone());
        }
        let started = Arc::new(Discovery::start().map_err(|e| e.to_string())?);
        tracing::info!("looking for OSRP devices on the network");
        *discovery = Some(started.clone());
        Ok(started)
    }

    /// The devices found so far; starts looking if nobody did.
    pub fn devices(&self) -> Result<Vec<Found>, String> {
        Ok(self.discovery()?.devices())
    }

    /// Connects to the device `target` names; the uid to expect with it,
    /// if it was asked for by one.
    pub fn connect(&self, target: &OsrpTarget) -> Result<Connected, OpenError> {
        match target {
            OsrpTarget::Address { host, port } => Ok(Connected {
                stream: osrp::connect_host(host, *port)?,
                uid: None,
            }),
            OsrpTarget::Uid(uid) => {
                let discovery = self
                    .discovery()
                    .map_err(|e| OpenError::Connect(std::io::Error::other(e)))?;
                let found = discovery
                    .find(uid, FIND_WAIT)
                    .ok_or_else(|| OpenError::NotFound(uid.clone()))?;
                Ok(Connected {
                    stream: osrp::connect(&found.socket_addrs())?,
                    uid: Some(uid.clone()),
                })
            }
        }
    }
}

/// A TCP connection to a device.
pub struct Connected {
    pub stream: TcpStream,
    /// The uid the device must have.
    pub uid: Option<String>,
}

impl Connected {
    /// The address connected to, for showing.
    pub fn address(&self) -> Option<String> {
        self.stream
            .peer_addr()
            .ok()
            .map(|address| address.to_string())
    }
}

/// How a target reads, e.g. in logs.
pub fn describe(target: &OsrpTarget) -> String {
    match target {
        OsrpTarget::Address { host, port } => format!("{host}:{port}"),
        OsrpTarget::Uid(uid) => format!("uid {uid}"),
    }
}
