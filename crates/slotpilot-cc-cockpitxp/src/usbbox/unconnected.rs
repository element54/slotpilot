//! A box while nothing is connected to it.

use std::io::ErrorKind;

use slotpilot_cc::{ControllerInfo, Describe, DescribeError, DescribeErrorKind, Features};

use super::{OpenError, Transport, identify_known};
use crate::shared::controller_info;

/// A USB box that is not connected: it can be asked what kind of box it is,
/// and so for its inputs and outputs. Its outputs stay as they are, and
/// nothing is set up on it.
pub struct Unconnected<O> {
    open: O,
}

impl<T, O> Unconnected<O>
where
    T: Transport,
    O: Fn() -> Result<T, OpenError>,
{
    /// The box that `open` opens
    /// ([`open_transport`](super::open_transport), e.g. with a
    /// [`Tap`](slotpilot_cc_wiring::Tap) around it).
    pub fn new(open: O) -> Unconnected<O> {
        Unconnected { open }
    }
}

impl<T, O> Describe for Unconnected<O>
where
    T: Transport,
    O: Fn() -> Result<T, OpenError>,
{
    fn can_describe(&self) -> bool {
        true
    }

    fn describe(&self) -> Result<ControllerInfo, DescribeError> {
        // Dropped at the end, the transport lets go of the box.
        let mut transport = (self.open)()?;
        let identity = identify_known(&mut transport)?;
        Ok(controller_info(
            &identity,
            Features::default(),
            Some(identity.device_id()),
        ))
    }
}

impl From<OpenError> for DescribeError {
    fn from(error: OpenError) -> DescribeError {
        let kind = match &error {
            OpenError::NotFound | OpenError::NoSuchBox(_) => DescribeErrorKind::NotFound,
            OpenError::SeveralBoxes(_) => DescribeErrorKind::Several,
            OpenError::Io(e) if e.kind() == ErrorKind::PermissionDenied => {
                DescribeErrorKind::Access
            }
            OpenError::Io(e) if e.kind() == ErrorKind::TimedOut => DescribeErrorKind::NoAnswer,
            OpenError::UnknownKind(_) => DescribeErrorKind::UnknownDevice,
            // Nothing is wired while describing, so no wiring is refused.
            OpenError::Io(_) | OpenError::Answer(_) | OpenError::Config(_) => DescribeErrorKind::Io,
        };
        kind.because(error)
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::usbbox::fake::{FakeBox, FakeBoxState};
    use crate::usbbox::protocol::Command;
    use crate::usbbox::{Timing, pick, start};
    use slotpilot_cc_wiring::WiringConfig;

    /// The boxes behind `states`, of which the one with `box_number` is
    /// asked.
    fn unconnected(
        states: &[&Arc<Mutex<FakeBoxState>>],
        box_number: Option<u8>,
    ) -> impl Describe + use<> {
        let states: Vec<_> = states.iter().map(|&state| state.clone()).collect();
        Unconnected::new(move || {
            let opened = states.iter().map(|state| Ok(FakeBox(state.clone())));
            pick(opened, box_number)
        })
    }

    fn fake(kind: u8, box_number: u8) -> Arc<Mutex<FakeBoxState>> {
        let state = FakeBox::new().1;
        {
            let mut state = state.lock().unwrap();
            state.kind = kind;
            state.box_number = box_number;
        }
        state
    }

    #[test]
    fn says_what_a_connection_says_but_without_features() {
        let state = fake(1, 3);
        let device = unconnected(&[&state], None);
        assert!(device.can_describe());
        let info = device.describe().unwrap();
        let empty = WiringConfig::new(Vec::new());
        let connected = start(FakeBox(state), empty, Timing::default()).unwrap();
        assert_eq!(
            info,
            ControllerInfo {
                features: Features::default(),
                ..connected.connection.controller.info()
            }
        );
        assert_eq!((info.inputs, info.outputs), (Some(8), Some(8)));
        assert_eq!(info.device_id.as_deref(), Some("cockpitxp-usb-box:3"));
    }

    #[test]
    fn only_asks_and_lets_go_of_the_box() {
        let state = fake(1, 1);
        unconnected(&[&state], None).describe().unwrap();
        // Dropped with its opener, so nothing else holds the box.
        assert_eq!(Arc::strong_count(&state), 1);
        let state = state.lock().unwrap();
        let asked = [Command::Version, Command::Kind, Command::BoxNumber];
        assert_eq!(state.requests, asked.map(|command| command.encode()));
        assert!(state.outputs.is_empty());
    }

    #[test]
    fn the_box_with_the_number_is_asked() {
        let (first, second) = (fake(1, 1), fake(1, 2));
        let info = unconnected(&[&first, &second], Some(2)).describe().unwrap();
        assert_eq!(info.device_id.as_deref(), Some("cockpitxp-usb-box:2"));
        let kind = |number| {
            let error = unconnected(&[&first, &second], number).describe();
            error.unwrap_err().kind
        };
        assert_eq!(kind(None), DescribeErrorKind::Several);
        assert_eq!(kind(Some(3)), DescribeErrorKind::NotFound);
    }

    #[test]
    fn says_why_it_cannot() {
        let state = fake(15, 1);
        let device = unconnected(&[&state], None);
        let kind = || device.describe().unwrap_err().kind;
        assert_eq!(kind(), DescribeErrorKind::UnknownDevice);
        state.lock().unwrap().unplugged = true;
        assert_eq!(kind(), DescribeErrorKind::NoAnswer);

        let none = unconnected(&[], None).describe().unwrap_err();
        assert_eq!(none.kind, DescribeErrorKind::NotFound);
        let denied = Unconnected::new(|| -> Result<FakeBox, OpenError> {
            Err(io::Error::from(ErrorKind::PermissionDenied).into())
        });
        assert_eq!(
            denied.describe().unwrap_err().kind,
            DescribeErrorKind::Access
        );
    }
}
