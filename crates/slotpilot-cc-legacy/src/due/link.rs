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
    /// A request timed out since [`Link::take_timed_out`] was last asked.
    timed_out: bool,
}

impl<P: Read + Write> Link<P> {
    pub(crate) fn new(port: P, timeout: Duration) -> Link<P> {
        Link {
            port,
            decoder: Decoder::new(),
            timeout,
            skipped: 0,
            timed_out: false,
        }
    }

    /// Sends `command` and waits for its answer. Fails with
    /// [`ErrorKind::TimedOut`] if none arrives in time.
    ///
    /// Commands go one at a time, so whatever was received before
    /// `command` is sent answers an earlier one and is dropped. After a
    /// timeout the answer may still come: what arrives until the port has
    /// been quiet for the length of a timeout is dropped too, so it is not
    /// taken for the answer to the next command.
    pub(crate) fn request(&mut self, command: Command) -> io::Result<Response> {
        self.decoder.clear();
        self.log_skipped();
        self.port.write_all(&command.encode())?;
        self.port.flush()?;
        self.decoder.expect(command.response());
        let deadline = Instant::now() + self.timeout;
        let mut buffer = [0u8; 64];
        // Read once more after the time is up: a busy host may not have
        // let this thread run meanwhile, and an answer there by then came
        // in time.
        loop {
            let last = Instant::now() >= deadline;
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
            if last {
                break;
            }
        }
        self.timed_out = true;
        self.decoder.clear();
        self.drop_late_answers();
        Err(ErrorKind::TimedOut.into())
    }

    /// Whether a request timed out since the last call. An answer right
    /// after one may be out of step with its request, so its timing is
    /// not to be trusted.
    pub(crate) fn take_timed_out(&mut self) -> bool {
        std::mem::take(&mut self.timed_out)
    }

    /// Reads and drops what arrives until the port has been quiet for the
    /// length of a timeout, at most four timeouts long.
    fn drop_late_answers(&mut self) {
        let start = Instant::now();
        let mut heard = start;
        let mut dropped = 0;
        let mut buffer = [0u8; 64];
        while heard.elapsed() < self.timeout && start.elapsed() < 4 * self.timeout {
            match self.port.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    dropped += n;
                    heard = Instant::now();
                }
                Err(e) if is_timeout(&e) => {}
                // The next request will meet it.
                Err(_) => break,
            }
        }
        if dropped > 0 {
            tracing::debug!("Legacy Arduino Due: dropped {dropped} bytes that came too late");
        }
    }

    /// Logs bytes that fit no answer, e.g. noise after the board starts.
    fn log_skipped(&mut self) {
        let skipped = self.decoder.skipped();
        if skipped > self.skipped {
            tracing::debug!(
                "Legacy Arduino Due: skipped {} bytes that fit no answer",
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

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::thread;

    use super::*;

    /// A port whose answer is there at once, read by a host thread that
    /// first sleeps `late` and finds nothing, like one that did not get to
    /// run before its time was up.
    struct LateReader {
        late: Option<Duration>,
        answer: VecDeque<u8>,
    }

    impl Write for LateReader {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.answer.extend(b"01.5");
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for LateReader {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if let Some(late) = self.late.take() {
                thread::sleep(late);
                return Err(ErrorKind::TimedOut.into());
            }
            let n = buffer.len().min(self.answer.len());
            for (slot, byte) in buffer.iter_mut().zip(self.answer.drain(..n)) {
                *slot = byte;
            }
            Ok(n)
        }
    }

    #[test]
    fn an_answer_there_when_the_time_is_up_counts() {
        let port = LateReader {
            late: Some(Duration::from_millis(60)),
            answer: VecDeque::new(),
        };
        let mut link = Link::new(port, Duration::from_millis(30));
        assert_eq!(link.version().unwrap(), Firmware(*b"1.5"));
        assert!(!link.take_timed_out());
    }
}
