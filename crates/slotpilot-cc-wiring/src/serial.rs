//! Serial ports: opening one for a controller, and listing those of this
//! machine with whether each is a USB port and, for one, what its USB
//! descriptors say (read from the system, never by opening the port),
//! plus the stable links Linux keeps to them in `/dev/serial/by-id`.

use std::path::Path;
use std::time::Duration;

use serialport::{SerialPort, SerialPortType, UsbPortInfo};
use slotpilot_cc::DescribeErrorKind;

/// Opens the serial port `path` at `baud`, 8N1 without flow control, with
/// reads giving up after 20 ms. With `raise_dtr` DTR goes high on opening
/// (Linux raises it on every open, Windows and macOS leave it as it was,
/// so a board behaves the same everywhere); without, DTR and RTS are
/// lowered, since many boards restart when they change (see
/// [`lower_lines`]).
pub fn open(path: &str, baud: u32, raise_dtr: bool) -> serialport::Result<Box<dyn SerialPort>> {
    let builder = serialport::new(path, baud)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(serialport::StopBits::One)
        .flow_control(serialport::FlowControl::None)
        .timeout(Duration::from_millis(20));
    // Without `raise_dtr` the port opens with DTR as the system leaves it:
    // `dtr_on_open(false)` would lower DTR before RTS.
    let builder = if raise_dtr {
        builder.dtr_on_open(true)
    } else {
        builder
    };
    let mut port = builder.open()?;
    if !raise_dtr {
        lower_lines(&mut port);
    }
    Ok(port)
}

/// Why a device whose port could not be opened cannot be described:
/// `Access` when the system refused the port to the service (on Linux the
/// user not in the port's group), else `Port`.
pub fn describe_failure(error: &serialport::Error) -> DescribeErrorKind {
    match error.kind() {
        serialport::ErrorKind::Io(std::io::ErrorKind::PermissionDenied) => {
            DescribeErrorKind::Access
        }
        _ => DescribeErrorKind::Port,
    }
}

/// The modem control lines of a serial port the host sets.
trait ControlLines {
    fn set_rts(&mut self, level: bool) -> serialport::Result<()>;
    fn set_dtr(&mut self, level: bool) -> serialport::Result<()>;
}

impl ControlLines for Box<dyn SerialPort> {
    fn set_rts(&mut self, level: bool) -> serialport::Result<()> {
        self.write_request_to_send(level)
    }

    fn set_dtr(&mut self, level: bool) -> serialport::Result<()> {
        self.write_data_terminal_ready(level)
    }
}

/// Lowers RTS, then DTR, as OSRP asks of a host that lowers them (section
/// 3 of the specification): an ESP32's own USB port restarts the chip
/// while only RTS is high, and Linux raises both on opening. A port
/// without a line keeps going; a board without it does not care.
fn lower_lines(port: &mut impl ControlLines) {
    let _ = port.set_rts(false);
    let _ = port.set_dtr(false);
}

/// A serial port of this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortName {
    pub name: String,
    /// It is a USB port, where a board is plugged in.
    pub usb: bool,
    /// What the USB device's descriptors say, where the system tells.
    pub device: Option<UsbDevice>,
}

/// The USB device behind a serial port, as its descriptors say. It names
/// the chip the port is on, which need not be the board's own (e.g. a
/// USB-to-UART chip), so it never tells which OSRP device answers there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbDevice {
    pub vid: u16,
    pub pid: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial_number: Option<String>,
}

impl From<&UsbPortInfo> for UsbDevice {
    fn from(info: &UsbPortInfo) -> UsbDevice {
        let text = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        UsbDevice {
            vid: info.vid,
            pid: info.pid,
            manufacturer: text(&info.manufacturer),
            product: text(&info.product),
            serial_number: text(&info.serial_number),
        }
    }
}

/// The serial ports of this machine, each once (see [`port_names`]).
pub fn ports() -> Vec<PortName> {
    let ports = serialport::available_ports().unwrap_or_else(|error| {
        tracing::warn!("cannot list the serial ports: {error}");
        Vec::new()
    });
    port_names(
        ports
            .into_iter()
            .map(|port| (port.port_name, port.port_type))
            .collect(),
    )
}

/// The ports worth offering among `ports`, each with whether it is a USB
/// port and its USB descriptors where the system gives them: by the type the system gives a port where it gives one, else by
/// the names USB serial ports have (`ttyUSB*`, `ttyACM*`, macOS's
/// `*.usb*`); built-in, PCI and Bluetooth ports are not. macOS lists every
/// port twice, as `/dev/cu.*` (for calling out, which is what a program
/// wants) and `/dev/tty.*` (for answering, which waits for the other
/// side); only the first of such a pair is kept.
pub fn port_names(ports: Vec<(String, SerialPortType)>) -> Vec<PortName> {
    let callout = |name: &str| {
        name.strip_prefix("/dev/tty.")
            .map(|rest| format!("/dev/cu.{rest}"))
    };
    let names: Vec<&str> = ports.iter().map(|(name, _)| name.as_str()).collect();
    ports
        .iter()
        .filter(|(name, _)| callout(name).is_none_or(|twin| !names.contains(&twin.as_str())))
        .map(|(name, kind)| PortName {
            name: name.clone(),
            usb: match kind {
                SerialPortType::UsbPort(_) => true,
                SerialPortType::Unknown => usb_by_name(name),
                SerialPortType::PciPort | SerialPortType::BluetoothPort => false,
            },
            device: match kind {
                SerialPortType::UsbPort(info) => Some(UsbDevice::from(info)),
                _ => None,
            },
        })
        .collect()
}

/// Where Linux keeps a stable link to each USB serial port, named after
/// the device (e.g. `usb-Raspberry_Pi_Pico_E6614103E7-if00`), which stays
/// the same when the board is plugged in again or elsewhere, unlike
/// `/dev/ttyACM0`. Other systems have no such folder.
pub const BY_ID_DIR: &str = "/dev/serial/by-id";

/// The links in [`BY_ID_DIR`], each with the port it leads to (see
/// [`links_in`]); none where the folder does not exist.
pub fn by_id_links() -> Vec<(String, String)> {
    links_in(Path::new(BY_ID_DIR))
}

/// The entries of the folder `dir`, each as its path and the path it
/// resolves to, sorted by path. Only read, never opened: an entry that
/// does not resolve (e.g. its port has just gone) is left out, as is
/// everything when the folder cannot be read.
pub fn links_in(dir: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut links: Vec<(String, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let target = std::fs::canonicalize(&path).ok()?;
            Some((path.to_str()?.to_owned(), target.to_str()?.to_owned()))
        })
        .collect();
    links.sort();
    links
}

/// `ports` with each followed by the links in `links` (a link's path with
/// the port it resolves to) that lead to it, sorted by name: the same port
/// under a name that stays when it is plugged in again, with the same USB
/// details. The order of `ports` is kept; a link to no port in it is left
/// out.
pub fn with_links(ports: Vec<PortName>, links: &[(String, String)]) -> Vec<PortName> {
    let mut sorted: Vec<&(String, String)> = links.iter().collect();
    sorted.sort();
    let mut all = Vec::with_capacity(ports.len() + links.len());
    for port in ports {
        let aliases: Vec<PortName> = sorted
            .iter()
            .filter(|(link, target)| *target == port.name && *link != port.name)
            .map(|(link, _)| PortName {
                name: link.clone(),
                ..port.clone()
            })
            .collect();
        all.push(port);
        all.extend(aliases);
    }
    all
}

/// Whether the port's name is one USB serial ports have.
fn usb_by_name(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    ["ttyUSB", "ttyACM", "cu.usb", "tty.usb"]
        .iter()
        .any(|prefix| base.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_refused_to_the_service_is_told_from_one_that_is_gone() {
        let error = |kind| describe_failure(&serialport::Error::new(kind, "no"));
        assert_eq!(
            error(serialport::ErrorKind::Io(
                std::io::ErrorKind::PermissionDenied
            )),
            DescribeErrorKind::Access
        );
        assert_eq!(
            error(serialport::ErrorKind::NoDevice),
            DescribeErrorKind::Port
        );
    }

    /// Lines that keep what was set, in order.
    #[derive(Default)]
    struct Recorded(Vec<(&'static str, bool)>);

    impl ControlLines for Recorded {
        fn set_rts(&mut self, level: bool) -> serialport::Result<()> {
            self.0.push(("rts", level));
            Ok(())
        }

        fn set_dtr(&mut self, level: bool) -> serialport::Result<()> {
            self.0.push(("dtr", level));
            Err(serialport::Error::new(
                serialport::ErrorKind::Unknown,
                "no such line",
            ))
        }
    }

    #[test]
    fn rts_is_lowered_before_dtr() {
        let mut lines = Recorded::default();
        lower_lines(&mut lines);
        assert_eq!(lines.0, [("rts", false), ("dtr", false)]);
    }

    fn usb() -> SerialPortType {
        SerialPortType::UsbPort(UsbPortInfo {
            vid: 0x2E8A,
            pid: 0x000A,
            serial_number: None,
            manufacturer: None,
            product: None,
        })
    }

    fn usb_names(ports: Vec<(&str, SerialPortType)>) -> Vec<String> {
        port_names(
            ports
                .into_iter()
                .map(|(name, kind)| (name.to_owned(), kind))
                .collect(),
        )
        .into_iter()
        .filter(|port| port.usb)
        .map(|port| port.name)
        .collect()
    }

    #[test]
    fn usb_ports_are_known_by_their_type_else_by_their_name() {
        let ports = vec![
            ("/dev/ttyS0", SerialPortType::Unknown),
            ("/dev/ttyAMA0", SerialPortType::Unknown),
            ("/dev/ttyACM0", usb()),
            ("/dev/ttyUSB0", SerialPortType::Unknown),
            ("/dev/rfcomm0", SerialPortType::BluetoothPort),
            ("/dev/ttyS4", SerialPortType::PciPort),
            ("/dev/ttyUSB9", SerialPortType::PciPort),
            ("COM1", SerialPortType::Unknown),
            ("COM5", usb()),
            ("/dev/cu.usbmodem1101", usb()),
            ("/dev/tty.usbmodem1101", usb()),
            ("/dev/cu.usbserial-10", SerialPortType::Unknown),
        ];
        assert_eq!(
            usb_names(ports),
            [
                "/dev/ttyACM0",
                "/dev/ttyUSB0",
                "COM5",
                "/dev/cu.usbmodem1101",
                "/dev/cu.usbserial-10"
            ]
        );
    }

    #[test]
    fn usb_ports_keep_what_their_descriptors_say() {
        let ports = port_names(vec![
            (
                "/dev/ttyACM0".into(),
                SerialPortType::UsbPort(UsbPortInfo {
                    vid: 0x2E8A,
                    pid: 0x0009,
                    serial_number: Some("E6614103E7".into()),
                    manufacturer: Some("Raspberry Pi".into()),
                    product: Some(" Pico 2 ".into()),
                }),
            ),
            ("/dev/ttyUSB0".into(), SerialPortType::Unknown),
            ("COM5".into(), usb()),
        ]);
        assert_eq!(
            ports[0].device,
            Some(UsbDevice {
                vid: 0x2E8A,
                pid: 0x0009,
                manufacturer: Some("Raspberry Pi".into()),
                product: Some("Pico 2".into()),
                serial_number: Some("E6614103E7".into()),
            })
        );
        // Known as USB by its name alone: nothing more is known.
        assert_eq!((ports[1].usb, &ports[1].device), (true, &None));
        assert_eq!(
            ports[2]
                .device
                .as_ref()
                .map(|device| (device.vid, device.pid)),
            Some((0x2E8A, 0x000A))
        );
    }

    #[test]
    fn macos_ports_are_offered_once_for_calling_out() {
        let names = |ports: Vec<PortName>| ports.into_iter().map(|p| p.name).collect::<Vec<_>>();
        let unknown = |list: &[&str]| {
            list.iter()
                .map(|name| (name.to_string(), SerialPortType::Unknown))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(port_names(unknown(&[
                "/dev/cu.usbmodem1101",
                "/dev/tty.usbmodem1101",
                "/dev/tty.Bluetooth-Incoming-Port",
            ]))),
            ["/dev/cu.usbmodem1101", "/dev/tty.Bluetooth-Incoming-Port"]
        );
        // Other systems' names stay as they are.
        assert_eq!(
            names(port_names(unknown(&[
                "/dev/ttyACM0",
                "/dev/ttyUSB0",
                "COM3",
                "COM12"
            ]))),
            ["/dev/ttyACM0", "/dev/ttyUSB0", "COM3", "COM12"]
        );
    }

    fn port(name: &str, usb: bool, device: Option<UsbDevice>) -> PortName {
        PortName {
            name: name.into(),
            usb,
            device,
        }
    }

    fn link(name: &str, target: &str) -> (String, String) {
        (format!("/dev/serial/by-id/{name}"), target.into())
    }

    #[test]
    fn each_port_is_followed_by_its_stable_links_with_the_same_details() {
        let pico = UsbDevice {
            vid: 0x2E8A,
            pid: 0x0009,
            manufacturer: Some("Raspberry Pi".into()),
            product: Some("Pico 2".into()),
            serial_number: Some("E6614103E7".into()),
        };
        let ports = vec![
            port("/dev/ttyACM0", true, Some(pico.clone())),
            port("/dev/ttyUSB0", true, None),
            port("/dev/ttyS0", false, None),
        ];
        let links = [
            link("usb-FTDI_FT232R_A10K-if00-port0", "/dev/ttyUSB0"),
            link("usb-Raspberry_Pi_Pico_2_E6614103E7-if00", "/dev/ttyACM0"),
            link("usb-Raspberry_Pi_Pico_2_E6614103E7-if02", "/dev/ttyACM0"),
            // A port gone since it was listed.
            link("usb-Gone_1234-if00", "/dev/ttyACM7"),
        ];
        assert_eq!(
            with_links(ports, &links),
            [
                port("/dev/ttyACM0", true, Some(pico.clone())),
                port(
                    "/dev/serial/by-id/usb-Raspberry_Pi_Pico_2_E6614103E7-if00",
                    true,
                    Some(pico.clone())
                ),
                port(
                    "/dev/serial/by-id/usb-Raspberry_Pi_Pico_2_E6614103E7-if02",
                    true,
                    Some(pico)
                ),
                port("/dev/ttyUSB0", true, None),
                port(
                    "/dev/serial/by-id/usb-FTDI_FT232R_A10K-if00-port0",
                    true,
                    None
                ),
                port("/dev/ttyS0", false, None),
            ]
        );
    }

    #[test]
    fn without_links_the_ports_stay_as_they_are() {
        let ports = vec![port("COM3", true, None), port("COM1", false, None)];
        assert_eq!(with_links(ports.clone(), &[]), ports);
    }

    #[test]
    fn links_are_read_from_a_folder_and_resolved_without_opening() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(links_in(&folder.path().join("missing")), []);
        #[cfg(unix)]
        {
            let dev = folder.path().canonicalize().unwrap();
            let by_id = dev.join("by-id");
            std::fs::create_dir(&by_id).unwrap();
            let tty = dev.join("ttyACM0");
            std::fs::write(&tty, b"").unwrap();
            // Linux's links are relative, e.g. `../../ttyACM0`.
            std::os::unix::fs::symlink("../ttyACM0", by_id.join("usb-B-if00")).unwrap();
            std::os::unix::fs::symlink(&tty, by_id.join("usb-A-if00")).unwrap();
            std::os::unix::fs::symlink(dev.join("ttyACM9"), by_id.join("usb-Gone-if00")).unwrap();
            let path = |name: &str| by_id.join(name).to_str().unwrap().to_owned();
            let tty = tty.to_str().unwrap().to_owned();
            assert_eq!(
                links_in(&by_id),
                [(path("usb-A-if00"), tty.clone()), (path("usb-B-if00"), tty),]
            );
        }
    }
}
