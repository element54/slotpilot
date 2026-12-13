//! Serial ports: opening one for a controller, and listing those of this
//! machine with whether each is a USB port and, for one, what its USB
//! descriptors say (read from the system, never by opening the port).

use std::time::Duration;

use serialport::{SerialPort, SerialPortType, UsbPortInfo};

/// Opens the serial port `path` at `baud`, 8N1 without flow control, with
/// reads giving up after 20 ms. With `raise_dtr` DTR goes high on opening
/// (Linux raises it on every open, Windows and macOS leave it as it was,
/// so a board behaves the same everywhere); without, DTR and RTS stay low,
/// since many boards restart when they change.
pub fn open(path: &str, baud: u32, raise_dtr: bool) -> serialport::Result<Box<dyn SerialPort>> {
    let mut port = serialport::new(path, baud)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(serialport::StopBits::One)
        .flow_control(serialport::FlowControl::None)
        .dtr_on_open(raise_dtr)
        .timeout(Duration::from_millis(20))
        .open()?;
    if !raise_dtr {
        // Not every port has the line; a board without it does not care.
        let _ = port.write_request_to_send(false);
    }
    Ok(port)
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
}
