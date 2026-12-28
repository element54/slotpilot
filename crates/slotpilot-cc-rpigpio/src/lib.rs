//! Circuit Connector for the GPIO pins of the Raspberry Pi the service runs
//! on: sensors, buttons, relays and lamps wired to its 40-pin header, with
//! no controller in between.
//!
//! [`open`] takes the pins a wiring uses, through Linux' GPIO character
//! device. The kernel stamps every edge of an input in its interrupt
//! handler, so lap times do not depend on when this program gets to run.
//! The Raspberry Pi 3, 4, 5 and Zero 2 W with a 64-bit system are meant;
//! on any other machine the crate builds too, [`available`] is false and
//! opening fails with [`OpenError::NotAvailable`].
//!
//! # Pins
//!
//! Inputs and outputs go by their GPIO (BCM) number, 2 to 27 ([`PINS`]),
//! not by their position on the header. GPIO 0 and 1 belong to the EEPROM of
//! add-on boards and are not offered. An input is pulled to the level at
//! which it is inactive, so an open one reads as inactive. GPIO 2 and 3
//! have resistors on the board that pull them up, and no other pull.
//!
//! # Clock
//!
//! The kernel's edge times and [`Controller::now`](slotpilot_cc::Controller::now)
//! are both read from `CLOCK_MONOTONIC`, counted from when the connection
//! opened.
//!
//! # Outputs
//!
//! Every output has a safe level: the one at which its load (track power or
//! lamp) is off. It has it from the moment the pins are taken, gets it back
//! when the connection ends for whatever reason, also when its thread
//! panics, and [`make_safe`] does so for every connection before the
//! process ends.
//!
//! Nothing can do that for a process that is killed or a system that
//! hangs: then the outputs may keep the level they had, track power on
//! included. Raspberry Pi OS leaves an output as it is when the program
//! that set it is gone.

mod debounce;
mod device;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod header;
#[cfg(target_os = "linux")]
mod linux;

use std::ops::RangeInclusive;
use std::path::PathBuf;

use slotpilot_cc::{Describe, PinName};
use slotpilot_cc_wiring::{ConfigError, WiringConfig};

pub use device::{RpiGpio, RpiGpioController, make_safe, start};

/// The pins offered, by GPIO (BCM) number.
pub const PINS: RangeInclusive<u8> = 2..=27;

/// How the service tells the pins apart from other devices; there is only
/// one header.
pub const DEVICE_ID: &str = "rpi-gpio";

/// Pins a resistor on the board pulls up.
const PULLED_UP: [u8; 2] = [2, 3];

/// Pins that may have another job, set in the system's configuration: I2C
/// (2, 3), SPI (7 to 11) and the serial console (14, 15). The kernel does
/// not always say when they do, and taking one ends that job until the next
/// boot, so only a wiring or a person takes them.
const SECOND_JOB: [u8; 9] = [2, 3, 7, 8, 9, 10, 11, 14, 15];

/// Whether this machine is a Raspberry Pi.
pub fn available() -> bool {
    #[cfg(target_os = "linux")]
    return linux::available();
    #[cfg(not(target_os = "linux"))]
    false
}

/// Takes the pins `config` wires, and starts reading the inputs.
pub fn open(config: WiringConfig) -> Result<RpiGpio, OpenError> {
    #[cfg(target_os = "linux")]
    return start(&linux::PiHeader::find()?, config);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = config;
        Err(OpenError::NotAvailable)
    }
}

/// The header while nothing is connected to it. It has nothing to be asked:
/// its pins are always the same ([`PINS`]), so the service knows them
/// without a description.
pub struct Unconnected;

impl Describe for Unconnected {}

/// Every pin offered, as the service lists them.
fn pin_names() -> Vec<PinName> {
    PINS.map(|number| PinName {
        number,
        label: format!("GPIO{number}"),
        output_label: None,
        input: true,
        output: true,
        pull_up: true,
        pull_down: !PULLED_UP.contains(&number),
    })
    .collect()
}

/// Why the pins cannot be used.
#[derive(Debug)]
pub enum OpenError {
    /// This machine is no Raspberry Pi.
    NotAvailable,
    /// It is one, but the kernel shows no chip with the header's pins.
    NoChip,
    /// The service may not open this device file.
    Access(PathBuf),
    /// Another program or a driver uses the pin: `by` is the name it gave,
    /// maybe empty.
    InUse {
        pin: u8,
        by: String,
    },
    /// The pin is wired as an input and as an output.
    Twice(u8),
    /// The pin cannot be pulled down.
    NoPullDown(u8),
    /// The wiring names pins that are not offered.
    Config(ConfigError),
    Io(std::io::Error),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::NotAvailable => write!(f, "this machine is not a Raspberry Pi"),
            OpenError::NoChip => write!(f, "the system shows no GPIO chip with the header's pins"),
            OpenError::Access(path) => write!(f, "{}: permission denied", path.display()),
            OpenError::InUse { pin, by } if by.is_empty() => {
                write!(f, "GPIO {pin} is in use")
            }
            OpenError::InUse { pin, by } => write!(f, "GPIO {pin} is in use by \"{by}\""),
            OpenError::Twice(pin) => write!(f, "GPIO {pin} is wired as an input and an output"),
            OpenError::NoPullDown(pin) => {
                write!(f, "GPIO {pin} is pulled up on the board, not down")
            }
            OpenError::Config(error) => write!(f, "{error}"),
            OpenError::Io(error) => write!(f, "GPIO: {error}"),
        }
    }
}

impl std::error::Error for OpenError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpio_2_to_27_are_offered() {
        let pins = pin_names();
        assert_eq!(pins.len(), 26);
        assert_eq!((pins[0].number, pins[25].number), (2, 27));
        assert!(pins.iter().all(|pin| pin.input && pin.output));
        assert_eq!(pins[2].label, "GPIO4");
        let no_pull_down = pins.iter().filter(|pin| !pin.pull_down);
        assert_eq!(
            no_pull_down.map(|pin| pin.number).collect::<Vec<_>>(),
            [2, 3]
        );
    }

    #[test]
    fn opening_elsewhere_says_there_are_none() {
        if available() {
            return;
        }
        assert!(matches!(
            open(WiringConfig::new(Vec::new())),
            Err(OpenError::NotAvailable)
        ));
    }

    #[test]
    fn a_pin_in_use_is_named() {
        let by = |by: &str| OpenError::InUse {
            pin: 8,
            by: by.into(),
        };
        assert_eq!(
            by("spi0 CS0").to_string(),
            "GPIO 8 is in use by \"spi0 CS0\""
        );
        assert_eq!(by("").to_string(), "GPIO 8 is in use");
    }
}
