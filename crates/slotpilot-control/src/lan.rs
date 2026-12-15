//! Which address phones on the local network reach the service at, as
//! the service tells its displays and the tray shows it.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

use serde::{Deserialize, Serialize};

use crate::place::url_of;

/// Where other devices reach the service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// At this address, e.g. `http://192.168.1.20:8080`.
    At(String),
    /// Nowhere: this machine has no address on a network.
    NoNetwork,
    /// Nowhere: the service listens for this machine only.
    LocalOnly,
}

/// Interfaces of virtual machines, containers and VPNs, whose addresses
/// phones do not reach.
fn is_virtual(name: &str) -> bool {
    const MARKS: [&str; 17] = [
        "docker",
        "br-",
        "veth",
        "virbr",
        "vmnet",
        "vboxnet",
        "podman",
        "lxc",
        "cni",
        "tun",
        "tap",
        "wg",
        "zt",
        "tailscale",
        "utun",
        "vethernet",
        "virtualbox",
    ];
    let name = name.to_lowercase();
    MARKS.iter().any(|mark| name.starts_with(mark)) || name.contains("vmware")
}

/// Where phones reach a service that listens on `listen`, from the
/// machine's `interfaces` (name and address); `route` is the address it
/// uses towards other networks, which usually is the one of the LAN.
pub fn choose(listen: SocketAddr, interfaces: &[(String, IpAddr)], route: Option<IpAddr>) -> Reach {
    let at = |ip| Reach::At(url_of(ip, listen.port()));
    if listen.ip().is_loopback() {
        return Reach::LocalOnly;
    }
    if !listen.ip().is_unspecified() {
        return at(listen.ip());
    }
    let mut candidates: Vec<(u8, Ipv4Addr)> = interfaces
        .iter()
        .filter_map(|(name, ip)| match ip {
            IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => {
                let rank = if is_virtual(name) {
                    4
                } else if ip.is_link_local() {
                    3
                } else if route == Some(IpAddr::V4(*ip)) {
                    0
                } else if ip.is_private() {
                    1
                } else {
                    2
                };
                Some((rank, *ip))
            }
            _ => None,
        })
        .collect();
    // Also by address, so that the choice does not jump about.
    candidates.sort();
    match candidates.first() {
        // Better none than one that does not work.
        Some((rank, ip)) if *rank < 4 => at(IpAddr::V4(*ip)),
        _ => Reach::NoNetwork,
    }
}

/// The address this machine uses towards other networks, if it has a way
/// there. Sends nothing: connecting a UDP socket only picks the route.
fn route() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // An address set aside for documentation.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

/// Where phones reach a service that listens on `listen`, as the network is
/// right now.
pub fn reach(listen: SocketAddr) -> Reach {
    let interfaces: Vec<(String, IpAddr)> = if_addrs::get_if_addrs()
        .unwrap_or_else(|error| {
            tracing::warn!("cannot list the network interfaces: {error}");
            Vec::new()
        })
        .into_iter()
        .map(|interface| (interface.name.clone(), interface.ip()))
        .collect();
    choose(listen, &interfaces, route())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(listen: &str, interfaces: &[(&str, &str)], route: Option<&str>) -> Reach {
        let interfaces: Vec<_> = interfaces
            .iter()
            .map(|(name, ip)| (name.to_string(), ip.parse().unwrap()))
            .collect();
        choose(
            listen.parse().unwrap(),
            &interfaces,
            route.map(|ip| ip.parse().unwrap()),
        )
    }

    fn at(url: &str) -> Reach {
        Reach::At(url.to_owned())
    }

    const ANY: &str = "0.0.0.0:8080";

    #[test]
    fn the_address_of_the_lan_comes_first() {
        let interfaces = [
            ("lo", "127.0.0.1"),
            ("docker0", "172.17.0.1"),
            ("enp3s0", "192.168.1.20"),
            ("enp3s0", "fe80::1"),
        ];
        assert_eq!(
            chosen(ANY, &interfaces, None),
            at("http://192.168.1.20:8080")
        );
    }

    #[test]
    fn with_several_the_one_towards_other_networks_wins() {
        let interfaces = [("eth0", "10.0.0.5"), ("wlan0", "192.168.1.20")];
        assert_eq!(
            chosen(ANY, &interfaces, Some("192.168.1.20")),
            at("http://192.168.1.20:8080")
        );
        // Through a VPN: not where phones are.
        let interfaces = [("tun0", "10.8.0.2"), ("wlan0", "192.168.1.20")];
        assert_eq!(
            chosen(ANY, &interfaces, Some("10.8.0.2")),
            at("http://192.168.1.20:8080")
        );
    }

    #[test]
    fn without_a_network_there_is_none() {
        assert_eq!(chosen(ANY, &[("lo", "127.0.0.1")], None), Reach::NoNetwork);
        assert_eq!(
            chosen(ANY, &[("virbr0", "192.168.122.1")], None),
            Reach::NoNetwork
        );
    }

    #[test]
    fn a_fixed_address_is_the_one() {
        assert_eq!(
            chosen("192.168.5.1:9000", &[("eth0", "10.0.0.5")], None),
            at("http://192.168.5.1:9000")
        );
        assert_eq!(
            chosen("127.0.0.1:9000", &[("eth0", "10.0.0.5")], None),
            Reach::LocalOnly
        );
    }
}
