//! The controller while nothing is connected to it.

use std::io::{Read, Write};

use slotpilot_cc::{ControllerInfo, Describe, DescribeError, DescribeErrorKind, Features};
use slotpilot_cc_wiring::serial;

use super::link::Link;
use super::{OpenError, Timing, device_id, identify};
use crate::shared::controller_info;

/// The controller on a serial port, not connected: it can be asked for its
/// board and firmware version, and so for its inputs and outputs.
///
/// Nothing is set up on the board for that. But it restarts when the port
/// is opened, so the answer takes a few seconds, and what its outputs do
/// meanwhile is up to the board.
pub struct Unconnected<O> {
    path: String,
    open: O,
    timing: Timing,
}

impl<P, O> Unconnected<O>
where
    P: Read + Write,
    O: Fn() -> Result<P, OpenError>,
{
    /// The controller on the serial port `path`, which `open` opens
    /// ([`open_port`](super::open_port), e.g. with a
    /// [`Tap`](slotpilot_cc_wiring::Tap) around it).
    pub fn new(path: &str, open: O) -> Unconnected<O> {
        Unconnected {
            path: path.to_owned(),
            open,
            timing: Timing::default(),
        }
    }

    /// With other timeouts.
    pub fn timed(self, timing: Timing) -> Unconnected<O> {
        Unconnected { timing, ..self }
    }
}

impl<P, O> Describe for Unconnected<O>
where
    P: Read + Write,
    O: Fn() -> Result<P, OpenError>,
{
    fn can_describe(&self) -> bool {
        true
    }

    fn describe(&self) -> Result<ControllerInfo, DescribeError> {
        // The link owns the port and drops it at the end.
        let mut link = Link::new((self.open)()?, self.timing.response_timeout);
        let identity = identify(&mut link, self.timing.startup_timeout)?;
        Ok(controller_info(
            &identity,
            Features::default(),
            Some(device_id(&self.path)),
        ))
    }
}

impl From<OpenError> for DescribeError {
    fn from(error: OpenError) -> DescribeError {
        let kind = match &error {
            OpenError::Port(e) => serial::describe_failure(e),
            OpenError::NoAnswer => DescribeErrorKind::NoAnswer,
            OpenError::UnknownBoard(_) => DescribeErrorKind::UnknownDevice,
            // Nothing is wired while describing, so no wiring is refused.
            OpenError::Io(_) | OpenError::Config(_) => DescribeErrorKind::Io,
        };
        kind.because(error)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;
    use crate::due::fake::{FakeBoard, FakeState};
    use crate::due::protocol::Command;
    use crate::due::start_at;
    use slotpilot_cc_wiring::WiringConfig;

    const PORT: &str = "/dev/ttyACM0";

    fn timing() -> Timing {
        Timing {
            response_timeout: Duration::from_millis(30),
            startup_timeout: Duration::from_millis(300),
            ..Timing::default()
        }
    }

    /// The fake board behind `state`, not connected.
    fn unconnected(state: &Arc<Mutex<FakeState>>) -> impl Describe + use<> {
        let state = state.clone();
        Unconnected::new(PORT, move || Ok(FakeBoard(state.clone()))).timed(timing())
    }

    fn fake() -> Arc<Mutex<FakeState>> {
        FakeBoard::new().1
    }

    /// The first bytes of `commands`, as the fake keeps them.
    fn letters(commands: &[Command]) -> Vec<u8> {
        commands.iter().map(|command| command.encode()[0]).collect()
    }

    #[test]
    fn says_what_a_connection_says_but_without_features() {
        let state = fake();
        let device = unconnected(&state);
        assert!(device.can_describe());
        let info = device.describe().unwrap();
        let empty = WiringConfig::new(Vec::new());
        let connected = start_at(PORT, FakeBoard(state), empty, timing()).unwrap();
        let connected = connected.connection.controller.info();
        assert_eq!(info.features, Features::default());
        assert_eq!(
            info,
            ControllerInfo {
                features: Features::default(),
                ..connected
            }
        );
        assert_eq!(
            info.device_id.as_deref(),
            Some("cockpitxp-due:/dev/ttyACM0")
        );
    }

    #[test]
    fn only_asks_and_lets_go_of_the_port() {
        let state = fake();
        // A board without outputs answers whatever the profile wires.
        state.lock().unwrap().board = [0x0E, 0x0E];
        let device = unconnected(&state);
        let info = device.describe().unwrap();
        assert_eq!((info.inputs, info.outputs), (Some(47), Some(0)));
        // Its last input is number 48; one number has no line.
        assert_eq!(info.pins.len(), 47);
        assert!(info.pins.iter().all(|pin| pin.input && !pin.output));
        {
            let state = state.lock().unwrap();
            assert_eq!(state.commands, letters(&[Command::Board, Command::Version]));
            assert!(state.outputs.is_empty());
            assert_eq!(state.chaos_logic, None);
        }
        // This test and the device's opener hold the state, no port does.
        assert_eq!(Arc::strong_count(&state), 2);
    }

    #[test]
    fn waits_for_a_board_that_restarts() {
        let state = fake();
        state.lock().unwrap().ignore_board_requests = 3;
        assert_eq!(unconnected(&state).describe().unwrap().inputs, Some(32));
    }

    #[test]
    fn a_board_that_does_not_tell_its_version_is_described_without_one() {
        let state = fake();
        state.lock().unwrap().without_version = true;
        let info = unconnected(&state).describe().unwrap();
        assert_eq!((info.firmware, info.inputs), (None, Some(32)));
    }

    #[test]
    fn says_why_it_cannot() {
        let state = fake();
        let device = unconnected(&state);
        state.lock().unwrap().board = [0x01, 0x01];
        let error = device.describe().unwrap_err();
        assert_eq!(error.kind, DescribeErrorKind::UnknownDevice);
        state.lock().unwrap().unplugged = true;
        let error = device.describe().unwrap_err();
        assert_eq!(error.kind, DescribeErrorKind::NoAnswer);
        assert_eq!(Arc::strong_count(&state), 2);

        let gone = Unconnected::new(PORT, || -> Result<FakeBoard, OpenError> {
            Err(OpenError::Port(serialport::Error::new(
                serialport::ErrorKind::NoDevice,
                "gone",
            )))
        });
        let error = gone.describe().unwrap_err();
        assert_eq!(error.kind, DescribeErrorKind::Port);
        assert_eq!(
            error.detail.as_deref(),
            Some("cannot open the serial port: gone")
        );
    }
}
