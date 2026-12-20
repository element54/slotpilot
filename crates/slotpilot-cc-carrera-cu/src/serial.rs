//! The Control Unit on its serial cable: the socket for the PC unit, a
//! USB to TTL serial adapter at 19200 baud, 8N1.
//!
//! The socket carries 5 V logic: an RS-232 adapter, or a plug turned the
//! wrong way, can destroy the Control Unit (see the handbook). The port
//! opens with DTR raised, as Linux and most serial libraries do anyway;
//! the Control Unit is not known to use either line.

use std::io::{Read, Write};

use serialport::SerialPort;
use slotpilot_cc_wiring::serial;

use crate::codec::BAUD_RATE;
use crate::link::SerialLink;
use crate::poll::{Cu, OpenError, Options, Timing, start};

/// How the service tells the Control Unit on the serial port `path` apart
/// from others: `carrera-cu:<path>`.
pub fn device_id(path: &str) -> String {
    format!("carrera-cu:{path}")
}

/// Opens the serial port `path` (e.g. `/dev/ttyUSB0` or `COM3`) with the
/// Control Unit's settings, e.g. to wrap it in a
/// [`Tap`](slotpilot_cc_wiring::Tap) before handing it to [`start_at`].
pub fn open_port(path: &str) -> Result<Box<dyn SerialPort>, OpenError> {
    serial::open(path, BAUD_RATE, true).map_err(OpenError::Port)
}

/// Opens the Control Unit on the serial port `path`.
pub fn open(path: &str, timing: Timing) -> Result<Cu, OpenError> {
    start_at(path, open_port(path)?, timing)
}

/// Talks to the Control Unit over `port`, the byte stream of the serial
/// port `path`, so that it is told apart by its port ([`device_id`]).
pub fn start_at<P>(path: &str, port: P, timing: Timing) -> Result<Cu, OpenError>
where
    P: Read + Write + Send + 'static,
{
    start(
        SerialLink::new(port),
        Options {
            timing,
            device_id: Some(device_id(path)),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_port_fails_cleanly() {
        let error = open("/dev/no-such-control-unit", Timing::default()).err();
        assert!(matches!(error, Some(OpenError::Port(_))), "{error:?}");
        assert_eq!(device_id("/dev/ttyUSB0"), "carrera-cu:/dev/ttyUSB0");
    }
}
