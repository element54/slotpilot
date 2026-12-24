//! How frames reach the Control Unit: the [`Transport`] the poll loop
//! talks through, and its framing on the serial port ([`SerialLink`]).
//! Bluetooth LE has its own in `ble`.

use std::io::{self, ErrorKind, Read, Write};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::InterruptionFlag;

use crate::codec::{END, SERIAL_START, UNKNOWN};

/// Carries whole frames (as [`codec`](crate::codec) builds and reads
/// them) to the Control Unit and back.
pub trait Transport: Send {
    /// Sends one request.
    fn send(&mut self, frame: &[u8]) -> io::Result<()>;
    /// The next answer, waiting up to `wait`; `None` if none came in time.
    /// Fails once the link is gone.
    fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>>;
    /// Whether the link was made anew since the last call, after a break
    /// it bridged itself; the Control Unit may have lost what it was told.
    fn renewed(&mut self) -> bool {
        false
    }
    /// Where the link says that it is bridging a break, if it does so
    /// itself; the poll loop ends it with the next answer.
    fn interruptions(&self) -> Option<Arc<InterruptionFlag>> {
        None
    }
}

/// How long a read of the serial port waits at most before the deadline
/// is checked again.
const READ_STEP: Duration = Duration::from_millis(1);

/// The framing on the serial port, over any byte stream: requests go out
/// as `"` + frame + `$`, at once (not waiting for the Control Unit to echo
/// the letter, as every host known does); answers end with `$`, or are a
/// lone `#` for a command the Control Unit does not know.
pub struct SerialLink<P> {
    port: P,
    incoming: Vec<u8>,
}

impl<P> SerialLink<P> {
    pub fn new(port: P) -> SerialLink<P> {
        SerialLink {
            port,
            incoming: Vec::new(),
        }
    }

    /// A whole answer read already, if there is one.
    fn take_frame(&mut self) -> Option<Vec<u8>> {
        let end = self
            .incoming
            .iter()
            .position(|&byte| byte == END || byte == UNKNOWN)?;
        let frame = if self.incoming[end] == UNKNOWN {
            vec![UNKNOWN]
        } else {
            self.incoming[..end].to_vec()
        };
        self.incoming.drain(..=end);
        Some(frame)
    }
}

/// Whether a read error only says that nothing came yet.
pub(crate) fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
    )
}

impl<P: Read + Write + Send> Transport for SerialLink<P> {
    fn send(&mut self, frame: &[u8]) -> io::Result<()> {
        let mut bytes = Vec::with_capacity(frame.len() + 2);
        bytes.push(SERIAL_START);
        bytes.extend_from_slice(frame);
        bytes.push(END);
        self.port.write_all(&bytes)?;
        self.port.flush()
    }

    fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        let until = Instant::now() + wait;
        loop {
            if let Some(frame) = self.take_frame() {
                return Ok(Some(frame));
            }
            if Instant::now() >= until {
                return Ok(None);
            }
            let mut chunk = [0u8; 64];
            match self.port.read(&mut chunk) {
                Ok(0) => thread::sleep(READ_STEP),
                Ok(n) => self.incoming.extend_from_slice(&chunk[..n]),
                Err(e) if is_timeout(&e) => {}
                Err(e) => return Err(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    /// A port that hands out what it holds, a few bytes per read, and
    /// keeps what is written.
    #[derive(Default)]
    struct Port {
        incoming: VecDeque<u8>,
        written: Vec<u8>,
    }

    impl Read for Port {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.incoming.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            let n = buffer.len().min(self.incoming.len()).min(3);
            for byte in buffer.iter_mut().take(n) {
                *byte = self.incoming.pop_front().expect("counted");
            }
            Ok(n)
        }
    }

    impl Write for Port {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.written.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn requests_are_framed() {
        let mut link = SerialLink::new(Port::default());
        link.send(b"?").unwrap();
        link.send(b"J60910").unwrap();
        assert_eq!(link.port.written, b"\"?$\"J60910$");
    }

    #[test]
    fn answers_are_cut_at_their_end() {
        let mut port = Port::default();
        port.incoming.extend(b"05321;$J$#?2003037?>1=$");
        let mut link = SerialLink::new(port);
        let wait = Duration::from_millis(50);
        assert_eq!(link.receive(wait).unwrap().unwrap(), b"05321;");
        assert_eq!(link.receive(wait).unwrap().unwrap(), b"J");
        assert_eq!(link.receive(wait).unwrap().unwrap(), b"#");
        assert_eq!(link.receive(wait).unwrap().unwrap(), b"?2003037?>1=");
        assert_eq!(link.receive(wait).unwrap(), None);
    }

    #[test]
    fn an_answer_cut_short_waits_for_its_end() {
        let mut port = Port::default();
        port.incoming.extend(b"?:>>>>");
        let mut link = SerialLink::new(port);
        assert_eq!(link.receive(Duration::from_millis(10)).unwrap(), None);
        link.port.incoming.extend(b">>000600800<$");
        assert_eq!(
            link.receive(Duration::from_millis(10)).unwrap().unwrap(),
            b"?:>>>>>>000600800<"
        );
    }
}
