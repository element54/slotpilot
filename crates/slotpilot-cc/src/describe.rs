//! Asking a device that is not connected yet what it is.

use crate::ControllerInfo;

/// A device that is not connected: where to find it, and nothing about its
/// wiring. It can say which inputs and outputs it has before a track
/// profile is wired to it, so that the profile's editor offers its real
/// pins.
///
/// A connector implements it for a value that holds what is needed to
/// reach the device (e.g. the serial port's name). The defaults say that
/// the connector cannot do this, so `impl Describe for … {}` is enough for
/// one that cannot, and a connector without the trait stays valid.
///
/// [`Describe::describe`] keeps to this:
///
/// - It configures nothing on the device, sets no output and switches no
///   mode that outlives the call. What a device does by itself when it is
///   reached (e.g. a board that restarts when its port opens) is not in
///   the connector's hands; its documentation says so.
/// - It lets go of the port or link before it returns, also with an error,
///   so that the device can be connected right after.
/// - It answers in bounded time, a few seconds at most beyond what
///   connecting to the device takes.
/// - The device is free when it is called: the service ends or suspends
///   its own connection to it first.
pub trait Describe {
    /// Whether this connector can describe a device without connecting it.
    /// Answers at once, without looking for the device: the service asks
    /// it to know where to offer it. The default is `false`.
    fn can_describe(&self) -> bool {
        false
    }

    /// Asks the device what it is and lets go of it again. The answer is
    /// the [`Controller::info`](crate::Controller::info) of a connection,
    /// except for its `features`: they depend on the wiring, which nobody
    /// has said here, so they stay at their default, none.
    ///
    /// Blocks until the device has answered or is given up. The default
    /// fails with [`DescribeErrorKind::NotSupported`].
    fn describe(&self) -> Result<ControllerInfo, DescribeError> {
        Err(DescribeErrorKind::NotSupported.into())
    }
}

/// Why a device could not be described.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescribeError {
    pub kind: DescribeErrorKind,
    /// The connector's or the system's own words, for finding the cause.
    pub detail: Option<String>,
}

/// What kept a device from being described. A connector picks the most
/// exact one: the service shows people a text for each that says what to
/// do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescribeErrorKind {
    /// The connector cannot describe a device without connecting it.
    NotSupported,
    /// The port could not be opened: it is not there or in use.
    Port,
    /// The system does not let the service use the port or device.
    Access,
    /// The device is not plugged in.
    NotFound,
    /// Several devices fit, and nothing says which one is meant.
    Several,
    /// The device's network address could not be reached.
    Unreachable,
    /// No device with the id asked for is announced on the network.
    NotAnnounced,
    /// Bluetooth is missing or switched off.
    BluetoothUnavailable,
    /// The device is not paired over Bluetooth.
    NotPaired,
    /// The device was not found over Bluetooth.
    NotInRange,
    /// The device does not answer.
    NoAnswer,
    /// What answers is no device this connector knows.
    UnknownDevice,
    /// Another device answers than the one asked for.
    WrongDevice,
    /// The device's firmware is too old for the connector.
    OldFirmware,
    /// Reading or writing failed, or the answer made no sense.
    Io,
}

impl DescribeErrorKind {
    /// This error with the connector's or the system's own words.
    pub fn because(self, detail: impl ToString) -> DescribeError {
        DescribeError {
            kind: self,
            detail: Some(detail.to_string()),
        }
    }
}

impl From<DescribeErrorKind> for DescribeError {
    fn from(kind: DescribeErrorKind) -> DescribeError {
        DescribeError { kind, detail: None }
    }
}

impl std::fmt::Display for DescribeErrorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotSupported => "the connector cannot describe a device without connecting it",
            Self::Port => "the port cannot be opened",
            Self::Access => "no access to the device",
            Self::NotFound => "the device was not found",
            Self::Several => "several devices were found",
            Self::Unreachable => "the device cannot be reached",
            Self::NotAnnounced => "the device is not announced on the network",
            Self::BluetoothUnavailable => "Bluetooth is not available",
            Self::NotPaired => "the device is not paired",
            Self::NotInRange => "the device is not in range",
            Self::NoAnswer => "the device does not answer",
            Self::UnknownDevice => "unknown device",
            Self::WrongDevice => "another device answered",
            Self::OldFirmware => "the device's firmware is too old",
            Self::Io => "talking to the device failed",
        })
    }
}

impl std::fmt::Display for DescribeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.detail {
            Some(detail) => write!(f, "{}: {detail}", self.kind),
            None => self.kind.fmt(f),
        }
    }
}

impl std::error::Error for DescribeError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connector that says nothing about describing its devices.
    struct Silent;

    impl Describe for Silent {}

    #[test]
    fn a_connector_cannot_describe_its_devices_unless_it_says_so() {
        let device: Box<dyn Describe> = Box::new(Silent);
        assert!(!device.can_describe());
        assert_eq!(
            device.describe(),
            Err(DescribeErrorKind::NotSupported.into())
        );
    }

    #[test]
    fn an_error_reads_with_the_words_of_its_cause() {
        assert_eq!(
            DescribeError::from(DescribeErrorKind::NoAnswer).to_string(),
            "the device does not answer"
        );
        assert_eq!(
            DescribeErrorKind::Port.because("COM3 is busy").to_string(),
            "the port cannot be opened: COM3 is busy"
        );
    }
}
