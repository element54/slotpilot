//! Finding OSRP devices on the local network by mDNS (`_osrp._tcp`), so
//! that a track profile can name a device by its uid rather than by an
//! address that DHCP may change.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent};

/// The service type devices announce.
pub const SERVICE_TYPE: &str = "_osrp._tcp.local.";

/// A device found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Upper-case hex, as in a track profile.
    pub uid: String,
    pub name: Option<String>,
    pub board: Option<String>,
    pub firmware: Option<String>,
    pub proto: Option<String>,
    /// Its host name, e.g. `osrp-7c1f0a93d2e4.local.`.
    pub host: String,
    pub port: u16,
    pub addresses: Vec<IpAddr>,
}

impl Found {
    /// Where to connect, IPv4 first (an IPv6 link-local address would
    /// need its interface).
    pub fn socket_addrs(&self) -> Vec<SocketAddr> {
        let mut addresses: Vec<IpAddr> = self
            .addresses
            .iter()
            .copied()
            .filter(|ip| match ip {
                IpAddr::V4(_) => true,
                IpAddr::V6(v6) => !v6.is_unicast_link_local(),
            })
            .collect();
        addresses.sort_by_key(|ip| (ip.is_ipv6(), *ip));
        addresses
            .into_iter()
            .map(|ip| SocketAddr::new(ip, self.port))
            .collect()
    }
}

/// A resolved announcement, as mDNS gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    pub fullname: String,
    pub host: String,
    pub port: u16,
    pub addresses: Vec<IpAddr>,
    pub txt: BTreeMap<String, String>,
}

impl Announcement {
    fn of(service: &ResolvedService) -> Announcement {
        Announcement {
            fullname: service.fullname.clone(),
            host: service.host.clone(),
            port: service.port,
            addresses: service.addresses.iter().map(|ip| ip.to_ip_addr()).collect(),
            txt: service
                .txt_properties
                .iter()
                .map(|property| (property.key().to_owned(), property.val_str().to_owned()))
                .collect(),
        }
    }

    /// The device it announces: its uid from the TXT record, else from a
    /// host name `osrp-<uid>`.
    fn device(&self) -> Option<Found> {
        let from_host = || {
            let label = self.host.split('.').next()?;
            label.strip_prefix("osrp-").map(str::to_owned)
        };
        let uid = self
            .txt
            .get("uid")
            .cloned()
            .or_else(from_host)
            .filter(|uid| !uid.is_empty() && uid.chars().all(|c| c.is_ascii_hexdigit()))?
            .to_ascii_uppercase();
        let text = |key: &str| self.txt.get(key).filter(|v| !v.is_empty()).cloned();
        Some(Found {
            uid,
            name: text("name"),
            board: text("board"),
            firmware: text("fw"),
            proto: text("proto"),
            host: self.host.clone(),
            port: self.port,
            addresses: self.addresses.clone(),
        })
    }
}

/// The devices announced so far, by their service's full name.
#[derive(Debug, Default)]
pub struct Registry {
    by_name: BTreeMap<String, Found>,
}

impl Registry {
    pub fn resolved(&mut self, announcement: &Announcement) {
        match announcement.device() {
            Some(found) => {
                self.by_name.insert(announcement.fullname.clone(), found);
            }
            None => {
                self.by_name.remove(&announcement.fullname);
            }
        }
    }

    pub fn removed(&mut self, fullname: &str) {
        self.by_name.remove(fullname);
    }

    /// Every device, by uid; one announced twice counts once.
    pub fn devices(&self) -> Vec<Found> {
        let mut by_uid: BTreeMap<&str, &Found> = BTreeMap::new();
        for found in self.by_name.values() {
            by_uid.entry(&found.uid).or_insert(found);
        }
        by_uid.into_values().cloned().collect()
    }

    /// The device with `uid`, in any case.
    pub fn find(&self, uid: &str) -> Option<Found> {
        self.by_name
            .values()
            .find(|found| found.uid.eq_ignore_ascii_case(uid))
            .cloned()
    }
}

/// Browses the local network for devices as long as it lives.
pub struct Discovery {
    registry: Arc<(Mutex<Registry>, Condvar)>,
    daemon: ServiceDaemon,
}

impl Discovery {
    /// Starts browsing.
    pub fn start() -> Result<Discovery, mdns_sd::Error> {
        let daemon = ServiceDaemon::new()?;
        let events = daemon.browse(SERVICE_TYPE)?;
        let registry = Arc::new((Mutex::new(Registry::default()), Condvar::new()));
        let shared = registry.clone();
        thread::Builder::new()
            .name("osrp-mdns".into())
            .spawn(move || {
                // Ends when the daemon shuts down and closes the channel.
                while let Ok(event) = events.recv() {
                    let (registry, changed) = &*shared;
                    let mut registry = lock(registry);
                    match event {
                        ServiceEvent::ServiceResolved(service) => {
                            let announcement = Announcement::of(&service);
                            tracing::debug!("OSRP: found {announcement:?}");
                            registry.resolved(&announcement);
                        }
                        ServiceEvent::ServiceRemoved(_, fullname) => {
                            tracing::debug!("OSRP: {fullname} is gone");
                            registry.removed(&fullname);
                        }
                        _ => continue,
                    }
                    changed.notify_all();
                }
            })
            .map_err(|e| mdns_sd::Error::Msg(e.to_string()))?;
        Ok(Discovery { registry, daemon })
    }

    /// The devices found so far.
    pub fn devices(&self) -> Vec<Found> {
        lock(&self.registry.0).devices()
    }

    /// The device with `uid`, waiting up to `wait` for it to show.
    pub fn find(&self, uid: &str, wait: Duration) -> Option<Found> {
        let deadline = Instant::now() + wait;
        let (registry, changed) = &*self.registry;
        let mut registry = lock(registry);
        loop {
            if let Some(found) = registry.find(uid) {
                return Some(found);
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            registry = changed
                .wait_timeout(registry, left)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

fn lock(registry: &Mutex<Registry>) -> MutexGuard<'_, Registry> {
    registry
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use super::*;

    fn announcement(fullname: &str, uid: Option<&str>) -> Announcement {
        let mut txt = BTreeMap::from([
            ("proto".to_owned(), "1.0".to_owned()),
            ("board".to_owned(), "esp32-s3".to_owned()),
            ("fw".to_owned(), "0.1.0".to_owned()),
            ("name".to_owned(), String::new()),
        ]);
        if let Some(uid) = uid {
            txt.insert("uid".into(), uid.into());
        }
        Announcement {
            fullname: fullname.into(),
            host: "osrp-7c1f0a93d2e4.local.".into(),
            port: 7350,
            addresses: vec![
                IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1)),
                IpAddr::V6(Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 7)),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)),
            ],
            txt,
        }
    }

    #[test]
    fn a_device_is_known_by_its_uid_while_announced() {
        let mut registry = Registry::default();
        let basement = announcement("Basement._osrp._tcp.local.", Some("7c1f0a93d2e4"));
        registry.resolved(&basement);
        let found = registry.find("7C1F0A93D2E4").unwrap();
        assert_eq!(found.uid, "7C1F0A93D2E4");
        assert_eq!(found.name, None);
        assert_eq!(found.board.as_deref(), Some("esp32-s3"));
        assert_eq!(found.firmware.as_deref(), Some("0.1.0"));
        // IPv4 first; a link-local IPv6 address is left out.
        assert_eq!(
            found.socket_addrs(),
            [
                "192.168.1.20:7350".parse().unwrap(),
                "[fd00::7]:7350".parse().unwrap()
            ]
        );
        // Announced under a second name, still one device.
        registry.resolved(&announcement(
            "Other._osrp._tcp.local.",
            Some("7C1F0A93D2E4"),
        ));
        assert_eq!(registry.devices().len(), 1);
        registry.removed("Basement._osrp._tcp.local.");
        assert!(registry.find("7c1f0a93d2e4").is_some());
        registry.removed("Other._osrp._tcp.local.");
        assert_eq!(registry.find("7C1F0A93D2E4"), None);
        assert!(registry.devices().is_empty());
    }

    #[test]
    fn the_uid_comes_from_the_host_name_without_one_in_the_txt_record() {
        let mut registry = Registry::default();
        registry.resolved(&announcement("OSRP._osrp._tcp.local.", None));
        assert_eq!(registry.devices()[0].uid, "7C1F0A93D2E4");
        // Without a usable uid anywhere, it is no device.
        let mut nameless = announcement("Odd._osrp._tcp.local.", Some("not hex"));
        nameless.host = "odd.local.".into();
        registry.resolved(&nameless);
        assert_eq!(registry.devices().len(), 1);
    }

    /// Needs a network interface with multicast, so it is not run by
    /// default: `cargo test -p slotpilot-cc-osrp -- --ignored`.
    #[test]
    #[ignore]
    fn finds_a_device_announced_on_this_machine() {
        let announcer = ServiceDaemon::new().unwrap();
        let properties = [("uid", "0A1B2C3D"), ("proto", "1.0"), ("board", "test")];
        let address = if_addrs_v4();
        let service = mdns_sd::ServiceInfo::new(
            SERVICE_TYPE,
            "Test bench",
            "osrp-0a1b2c3d.local.",
            address,
            TEST_PORT,
            &properties[..],
        )
        .unwrap();
        announcer.register(service).unwrap();
        let discovery = Discovery::start().unwrap();
        let found = discovery
            .find("0a1b2c3d", Duration::from_secs(10))
            .expect("not found");
        assert_eq!(found.port, TEST_PORT);
        assert_eq!(found.board.as_deref(), Some("test"));
        let _ = announcer.shutdown();
    }

    const TEST_PORT: u16 = 47_350;

    /// An IPv4 address of this machine that is not loopback.
    fn if_addrs_v4() -> IpAddr {
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        // No packet is sent; connecting only picks the outgoing interface.
        socket.connect("192.0.2.1:9").unwrap();
        socket.local_addr().unwrap().ip()
    }
}
