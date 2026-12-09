//! Talking to the controller over any byte stream: one command at a time,
//! each waiting for its answer.

use std::io::{self, ErrorKind, Read, Write};
use std::time::{Duration, Instant};

use super::protocol::{Board, Command, Decoder, EventRecord, Firmware, Response};

/// Timeouts and intervals of the connection. The host clock is used only
/// for these, never for race timing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// How long to wait for one answer.
    pub response_timeout: Duration,
    /// How long to keep asking for the board after opening. Opening the
    /// port restarts the board, and the firmware takes a few seconds
    /// before it answers.
    pub startup_timeout: Duration,
    /// Pause between polls while no events are buffered.
    pub idle_poll: Duration,
    /// How often the outputs are sent even if unchanged.
    pub output_refresh: Duration,
    /// Unanswered commands in a row after which the controller counts as
    /// disconnected.
    pub max_missed: u32,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            response_timeout: Duration::from_millis(200),
            startup_timeout: Duration::from_secs(8),
            idle_poll: Duration::from_millis(5),
            output_refresh: Duration::from_millis(100),
            max_missed: 5,
        }
    }
}

/// A byte stream to the controller plus the decoder for its answers.
pub(crate) struct Link<P> {
    port: P,
    decoder: Decoder,
    timeout: Duration,
    /// The decoder's count of skipped bytes last logged.
    skipped: usize,
}

impl<P: Read + Write> Link<P> {
    pub(crate) fn new(port: P, timeout: Duration) -> Link<P> {
        Link {
            port,
            decoder: Decoder::new(),
            timeout,
            skipped: 0,
        }
    }

    /// Sends `command` and waits for its answer. Fails with
    /// [`ErrorKind::TimedOut`] if none arrives in time.
    pub(crate) fn request(&mut self, command: Command) -> io::Result<Response> {
        self.port.write_all(&command.encode())?;
        self.port.flush()?;
        self.decoder.expect(command.response());
        if let Some(response) = self.decoder.push(&[]) {
            return Ok(response);
        }
        let deadline = Instant::now() + self.timeout;
        let mut buffer = [0u8; 64];
        while Instant::now() < deadline {
            match self.port.read(&mut buffer) {
                Ok(n) => {
                    let response = self.decoder.push(&buffer[..n]);
                    self.log_skipped();
                    if let Some(response) = response {
                        return Ok(response);
                    }
                }
                Err(e) if is_timeout(&e) => {}
                Err(e) => return Err(e),
            }
        }
        Err(ErrorKind::TimedOut.into())
    }

    /// Logs bytes that fit no answer, e.g. noise after the board starts.
    fn log_skipped(&mut self) {
        let skipped = self.decoder.skipped();
        if skipped > self.skipped {
            tracing::debug!(
                "Arduino Due controller: skipped {} bytes that fit no answer",
                skipped - self.skipped
            );
            self.skipped = skipped;
        }
    }

    pub(crate) fn board(&mut self) -> io::Result<Board> {
        match self.request(Command::Board)? {
            Response::Board(board) => Ok(board),
            other => Err(unexpected(other)),
        }
    }

    pub(crate) fn version(&mut self) -> io::Result<Firmware> {
        match self.request(Command::Version)? {
            Response::Version(firmware) => Ok(firmware),
            other => Err(unexpected(other)),
        }
    }

    pub(crate) fn next_event(&mut self) -> io::Result<EventRecord> {
        match self.request(Command::NextEvent)? {
            Response::Event(record) => Ok(record),
            other => Err(unexpected(other)),
        }
    }

    /// Sends a command that is answered by its echo only.
    pub(crate) fn command(&mut self, command: Command) -> io::Result<()> {
        self.request(command).map(|_| ())
    }
}

pub(crate) fn is_timeout(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock)
}

fn unexpected(response: Response) -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        format!("unexpected answer {response:?}"),
    )
}
