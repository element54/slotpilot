//! Which OSRP device is on a serial port. A track profile names such a
//! device by its port alone, so the service keeps which one it saw on each
//! port ([`PortDevice`]) and compares that with what is plugged in now:
//! ports are reused, `/dev/ttyACM0` most of all.

use slotpilot_cc_wiring::serial::{self, PortName};
use slotpilot_core::device_id::normalize_uid;
use slotpilot_store::{PortDevice, UsbIdentity};

use crate::connector::plain_port;

/// The serial ports of the machine now, read without opening any.
pub struct PluggedIn {
    ports: Vec<PortName>,
    /// The links to them (`/dev/serial/by-id/…`), each with its port.
    links: Vec<(String, String)>,
}

/// What is known of the OSRP device on a serial port.
#[derive(Debug, PartialEq, Eq)]
pub enum OnPort {
    /// The own id of the device last seen there.
    Seen(String),
    /// A USB device other than those seen there is plugged in now.
    Another,
    /// No device was seen there yet.
    Unknown,
}

impl PluggedIn {
    pub fn now() -> PluggedIn {
        PluggedIn {
            ports: serial::ports(),
            links: serial::by_id_links(),
        }
    }

    /// The port's own name, with links to it resolved while it is there.
    fn own_name(&self, port: &str) -> String {
        let plain = plain_port(port.trim());
        if let Some((_, target)) = self.links.iter().find(|(link, _)| *link == plain) {
            return target.clone();
        }
        if !plain.starts_with('/') {
            return plain;
        }
        std::fs::canonicalize(&plain)
            .ok()
            .and_then(|path| path.to_str().map(str::to_owned))
            .unwrap_or(plain)
    }

    /// The USB device on the port with its own name `name` now.
    fn usb(&self, name: &str) -> Option<UsbIdentity> {
        let port = self.ports.iter().find(|p| plain_port(&p.name) == name)?;
        port.device.as_ref().map(|device| UsbIdentity {
            vid: device.vid,
            pid: device.pid,
            serial_number: device.serial_number.clone(),
        })
    }

    /// What to keep of the device `device_id` just seen on `port`.
    pub fn seen(&self, port: &str, device_id: &str) -> PortDevice {
        let own = self.own_name(port);
        let usb = self.usb(&own);
        let mut names = vec![own];
        let links = self.links.iter().filter(|(_, target)| *target == names[0]);
        let others: Vec<String> = std::iter::once(plain_port(port.trim()))
            .chain(links.map(|(link, _)| link.clone()))
            .collect();
        for name in others {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        PortDevice {
            device_id: device_id.to_owned(),
            names,
            usb,
        }
    }

    /// The OSRP device on `port`, of those in `seen` (the latest first).
    /// While a USB device is plugged in there, only one that fits it: the
    /// device whose uid is its serial number (as some boards have it; for
    /// ids `is_known` holds for), one seen on this port with the same USB
    /// identity, or the only one seen on any port with that serial number.
    /// Else the latest seen on the port.
    pub fn device_on(
        &self,
        port: &str,
        seen: &[PortDevice],
        is_known: impl Fn(&str) -> bool,
    ) -> OnPort {
        let own = self.own_name(port);
        let asked = plain_port(port.trim());
        let usb = self.usb(&own);
        let serial_number = usb.as_ref().and_then(|usb| usb.serial_number.as_deref());
        if let Some(uid) = serial_number
            .and_then(|serial| normalize_uid(&serial.replace([':', '-'], "")))
            .filter(|uid| is_known(uid))
        {
            return OnPort::Seen(uid);
        }
        let mut here = seen
            .iter()
            .filter(|old| old.names.iter().any(|name| *name == own || *name == asked))
            .peekable();
        let any_here = here.peek().is_some();
        let fits = |old: &PortDevice| match (&usb, &old.usb) {
            (Some(now), Some(then)) => now == then,
            _ => true,
        };
        if let Some(found) = here.find(|old| fits(old)) {
            return OnPort::Seen(found.device_id.clone());
        }
        if serial_number.is_some() {
            let mut elsewhere = seen.iter().filter(|old| old.usb == usb);
            if let Some(found) = elsewhere.next()
                && elsewhere.all(|other| other.device_id == found.device_id)
            {
                return OnPort::Seen(found.device_id.clone());
            }
        }
        if any_here {
            OnPort::Another
        } else {
            OnPort::Unknown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACM0: &str = "/dev/ttyTEST0";
    const ACM1: &str = "/dev/ttyTEST1";
    const LINK_A: &str = "/dev/serial/by-id/usb-Test_A-if00";

    /// The ports `ports`, each with the serial number of the USB device on
    /// it (`None`: it has none); the board with serial number `A` has a
    /// link.
    fn plugged_in(ports: &[(&str, Option<&str>)]) -> PluggedIn {
        PluggedIn {
            ports: ports
                .iter()
                .map(|(name, serial)| PortName {
                    name: (*name).into(),
                    usb: true,
                    device: Some(serial::UsbDevice {
                        vid: 0x303A,
                        pid: 0x1001,
                        manufacturer: None,
                        product: None,
                        serial_number: serial.map(str::to_owned),
                    }),
                })
                .collect(),
            links: ports
                .iter()
                .filter(|(_, serial)| *serial == Some("A"))
                .map(|(name, _)| (LINK_A.into(), (*name).into()))
                .collect(),
        }
    }

    fn on(now: &PluggedIn, port: &str, seen: &[PortDevice]) -> OnPort {
        now.device_on(port, seen, |_| false)
    }

    fn device(id: &str) -> OnPort {
        OnPort::Seen(id.into())
    }

    #[test]
    fn a_port_and_its_link_are_the_same_also_once_unplugged() {
        let now = plugged_in(&[(ACM0, Some("A"))]);
        let away = plugged_in(&[]);
        for port in [ACM0, LINK_A] {
            let seen = [now.seen(port, "F00D")];
            for asked in [ACM0, LINK_A] {
                assert_eq!(on(&now, asked, &seen), device("F00D"), "{port} {asked}");
                assert_eq!(on(&away, asked, &seen), device("F00D"), "{port} {asked}");
            }
            assert_eq!(on(&now, ACM1, &seen), OnPort::Unknown);
        }
    }

    #[test]
    fn a_com_port_is_the_same_in_any_spelling() {
        let now = plugged_in(&[("COM3", Some("A"))]);
        let seen = [now.seen("com3", "F00D")];
        assert_eq!(seen[0].names[0], "COM3");
        assert!(seen[0].usb.is_some());
        assert_eq!(on(&now, r"\\.\COM3", &seen), device("F00D"));
    }

    #[test]
    fn a_port_used_by_another_device_since_gives_the_one_plugged_in() {
        let with_a = plugged_in(&[(ACM0, Some("A"))]);
        let with_b = plugged_in(&[(ACM0, Some("B"))]);
        let seen = [with_b.seen(ACM0, "BEEF"), with_a.seen(ACM0, "F00D")];
        assert_eq!(on(&with_b, ACM0, &seen), device("BEEF"));
        assert_eq!(on(&with_a, ACM0, &seen), device("F00D"));
        // Nothing plugged in: the latest, but the link still names A.
        let away = plugged_in(&[]);
        assert_eq!(on(&away, ACM0, &seen), device("BEEF"));
        assert_eq!(on(&away, LINK_A, &seen), device("F00D"));
        // A board never seen is none of them.
        let with_c = plugged_in(&[(ACM0, Some("C"))]);
        assert_eq!(on(&with_c, ACM0, &seen), OnPort::Another);
    }

    #[test]
    fn a_device_plugged_in_elsewhere_is_found_by_its_usb_serial_number() {
        let seen = [plugged_in(&[(ACM0, Some("A"))]).seen(ACM0, "F00D")];
        let moved = plugged_in(&[(ACM1, Some("A"))]);
        assert_eq!(on(&moved, ACM1, &seen), device("F00D"));
        // Not without a serial number, nor when several devices share it.
        let seen_plain = [plugged_in(&[(ACM0, None)]).seen(ACM0, "F00D")];
        assert_eq!(
            on(&plugged_in(&[(ACM1, None)]), ACM1, &seen_plain),
            OnPort::Unknown
        );
        let both = plugged_in(&[(ACM0, Some("0001")), ("/dev/ttyTEST2", Some("0001"))]);
        let shared = [both.seen(ACM0, "F00D"), both.seen("/dev/ttyTEST2", "BEEF")];
        let third = plugged_in(&[(ACM1, Some("0001"))]);
        assert_eq!(on(&third, ACM1, &shared), OnPort::Unknown);
    }

    #[test]
    fn a_usb_serial_number_that_is_a_known_uid_names_the_device() {
        let now = plugged_in(&[(ACM0, Some("7c:1f:0a:93:d2:e4"))]);
        let known = |id: &str| id == "7C1F0A93D2E4";
        assert_eq!(now.device_on(ACM0, &[], known), device("7C1F0A93D2E4"));
        assert_eq!(now.device_on(ACM0, &[], |_| false), OnPort::Unknown);
    }
}
