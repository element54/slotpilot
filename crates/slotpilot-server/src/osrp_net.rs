//! OSRP devices on the local network: reaching one at an address or by its
//! uid, found by mDNS. The search starts the first time it is needed and
//! then keeps running, so a device found once is reached at once.

use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slotpilot_cc_osrp::{self as osrp, Discovery, Found, OpenError};
use slotpilot_core::LockExt;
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
        let mut discovery = self.discovery.lock_or_recover();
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
            OsrpTarget::Uid(uid) => Ok(Connected {
                stream: osrp::connect(&self.announced(uid, FIND_WAIT)?)?,
                uid: Some(uid.clone()),
            }),
        }
    }

    /// The addresses the device with `uid` announces, waiting up to `wait`
    /// for its announcement.
    fn announced(&self, uid: &str, wait: Duration) -> Result<Vec<SocketAddr>, OpenError> {
        let discovery = self
            .discovery()
            .map_err(|e| OpenError::Connect(std::io::Error::other(e)))?;
        let found = discovery
            .find(uid, wait)
            .ok_or_else(|| OpenError::NotFound(uid.to_owned()))?;
        Ok(found.socket_addrs())
    }

    /// Connects to the device `target` names again after a break, giving
    /// up at `until`: first at `last`, the address it had, which needs no
    /// lookup, then at others its name or uid leads to now.
    pub fn connect_again(
        &self,
        target: &OsrpTarget,
        last: Option<SocketAddr>,
        until: Instant,
    ) -> Result<TcpStream, OpenError> {
        let failed = match last.map(|last| osrp::connect_until(&[last], Some(until))) {
            Some(Ok(stream)) => return Ok(stream),
            Some(Err(error)) => Some(error),
            None => None,
        };
        let mut addresses = match target {
            OsrpTarget::Address { host, port } => osrp::lookup_until(host, *port, until)?,
            OsrpTarget::Uid(uid) => {
                let left = until.saturating_duration_since(Instant::now());
                self.announced(uid, FIND_WAIT.min(left))?
            }
        };
        addresses.retain(|address| Some(*address) != last);
        match failed {
            Some(error) if addresses.is_empty() => Err(error),
            _ => osrp::connect_until(&addresses, Some(until)),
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
        self.peer().map(|address| address.to_string())
    }

    /// The address connected to, to go on there after a break.
    pub fn peer(&self) -> Option<SocketAddr> {
        self.stream.peer_addr().ok()
    }
}

/// How a target reads, e.g. in logs.
pub fn describe(target: &OsrpTarget) -> String {
    match target {
        OsrpTarget::Address { host, port } => format!("{host}:{port}"),
        OsrpTarget::Uid(uid) => format!("uid {uid}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_a_break_the_last_address_comes_first_and_the_name_after_it() {
        let (address, fake) = osrp::fake::listening();
        let network = OsrpNetwork::default();
        let soon = || Instant::now() + Duration::from_secs(3);
        // The name leads nowhere, but the last address answers.
        let gone = OsrpTarget::Address {
            host: "no-such-device.invalid".into(),
            port: 9,
        };
        assert!(network.connect_again(&gone, Some(address), soon()).is_ok());
        // The device has another address now.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let old = closed.local_addr().unwrap();
        drop(closed);
        let target = OsrpTarget::Address {
            host: "127.0.0.1".into(),
            port: address.port(),
        };
        let stream = network.connect_again(&target, Some(old), soon()).unwrap();
        assert_eq!(stream.peer_addr().unwrap(), address);
        // Too late for either.
        assert!(
            network
                .connect_again(&target, Some(address), Instant::now())
                .is_err()
        );
        drop(fake);
    }
}
