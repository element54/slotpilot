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

/// Answers in time, each after a port found empty, that a link in doubt
/// waits for before its answers count as in step again.
const DOUBT: u32 = 3;

/// A byte stream to the controller plus the decoder for its answers.
pub(crate) struct Link<P> {
    port: P,
    decoder: Decoder,
    timeout: Duration,
    /// The decoder's count of skipped bytes last logged.
    skipped: usize,
    /// Answers still to come in time before the link is out of doubt; set
    /// after an answer was late or missing, when answers to earlier
    /// requests may still arrive.
    doubt: u32,
    /// Whether the last answer came in time to a request sent while the
    /// link was out of doubt.
    in_step: bool,
}

impl<P: Read + Write> Link<P> {
    pub(crate) fn new(port: P, timeout: Duration) -> Link<P> {
        Link {
            port,
            decoder: Decoder::new(),
            timeout,
            skipped: 0,
            doubt: 0,
            in_step: true,
        }
    }

    /// Sends `command` and waits for its answer. Fails with
    /// [`ErrorKind::TimedOut`] if none arrives in time.
    ///
    /// Commands go one at a time, so whatever was received before
    /// `command` is sent answers an earlier one and is dropped: what the
    /// decoder holds, and while the link is in doubt also what the port
    /// has received. After a timeout the answer may still come: what
    /// arrives until the port has been quiet for the length of a timeout
    /// is taken as the late answer, or else dropped, so it is not taken
    /// for the answer to the next command.
    pub(crate) fn request(&mut self, command: Command) -> io::Result<Response> {
        let trusted = self.doubt == 0;
        self.decoder.clear();
        if !trusted && self.drain() > 0 {
            self.doubt = DOUBT;
        }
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
                        self.in_step = trusted;
                        self.doubt = self.doubt.saturating_sub(1);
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
        self.doubt = DOUBT;
        self.in_step = false;
        match self.late_answer() {
            Some(response) => Ok(response),
            None => Err(ErrorKind::TimedOut.into()),
        }
    }

    /// Whether the last answer came in time and in step with its request,
    /// so that its timing can be trusted: not one that came late, nor one
    /// soon after, which an answer to an earlier request may have stood
    /// for.
    pub(crate) fn in_step(&self) -> bool {
        self.in_step
    }

    /// The answer that comes after its time is up, as long as the port has
    /// not been quiet for the length of a timeout, at most four timeouts
    /// long; what comes until then and is no answer is dropped.
    fn late_answer(&mut self) -> Option<Response> {
        let start = Instant::now();
        let mut heard = start;
        let mut buffer = [0u8; 64];
        while heard.elapsed() < self.timeout && start.elapsed() < 4 * self.timeout {
            match self.port.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    heard = Instant::now();
                    if let Some(response) = self.decoder.push(&buffer[..n]) {
                        tracing::debug!("Cockpit-XP Arduino Due: an answer came late");
                        return Some(response);
                    }
                }
                Err(e) if is_timeout(&e) => {}
                // The next request will meet it.
                Err(_) => break,
            }
        }
        self.decoder.clear();
        self.log_skipped();
        None
    }

    /// Reads and drops what the port has received, until a read finds
    /// nothing; returns how many bytes that was.
    fn drain(&mut self) -> usize {
        let start = Instant::now();
        let mut dropped = 0;
        let mut buffer = [0u8; 64];
        while start.elapsed() < self.timeout {
            match self.port.read(&mut buffer) {
                Ok(n) if n > 0 => dropped += n,
                // The request will meet an error.
                _ => break,
            }
        }
        if dropped > 0 {
            tracing::debug!("Cockpit-XP Arduino Due: dropped {dropped} bytes that came too late");
        }
        dropped
    }

    /// Logs bytes that fit no answer, e.g. noise after the board starts.
    fn log_skipped(&mut self) {
        let skipped = self.decoder.skipped();
        if skipped > self.skipped {
            tracing::debug!(
                "Cockpit-XP Arduino Due: skipped {} bytes that fit no answer",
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
    use crate::due::protocol::record_bytes;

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

    /// A port that answers each poll with a record of its number as the
    /// controller time; an answer comes as late as `delays` says, and every
    /// byte after it no sooner, like a stalled USB link.
    #[derive(Default)]
    struct Stalling {
        delays: VecDeque<Duration>,
        polls: u32,
        sending: VecDeque<(Instant, u8)>,
    }

    impl Write for Stalling {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            assert_eq!(bytes, b"t");
            self.polls += 1;
            let record = EventRecord {
                sequence: 0,
                lost: 0,
                polled_at: self.polls,
                happened_at: self.polls,
                inputs: 0,
            };
            let delay = self.delays.pop_front().unwrap_or_default();
            let after = self.sending.back().map(|(at, _)| *at);
            let at = after.map_or(Instant::now() + delay, |after| {
                after.max(Instant::now() + delay)
            });
            self.sending
                .extend(record_bytes(&record).into_iter().map(|byte| (at, byte)));
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for Stalling {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let mut n = 0;
            while n < buffer.len()
                && let Some(&(at, byte)) = self.sending.front()
                && at <= Instant::now()
            {
                buffer[n] = byte;
                self.sending.pop_front();
                n += 1;
            }
            if n == 0 {
                thread::sleep(Duration::from_millis(1));
                return Err(ErrorKind::TimedOut.into());
            }
            Ok(n)
        }
    }

    #[test]
    fn a_late_answer_is_taken_but_is_no_clock_sample() {
        let port = Stalling {
            delays: [Duration::from_millis(45)].into(),
            ..Stalling::default()
        };
        let mut link = Link::new(port, Duration::from_millis(30));
        assert_eq!(link.next_event().unwrap().polled_at, 1);
        assert!(!link.in_step());
    }

    #[test]
    fn an_answer_later_still_puts_no_answer_out_of_step() {
        let port = Stalling {
            delays: [Duration::from_millis(250)].into(),
            ..Stalling::default()
        };
        let mut link = Link::new(port, Duration::from_millis(30));
        assert!(link.next_event().is_err_and(|e| is_timeout(&e)));
        // The first answer comes after the late ones are given up on.
        thread::sleep(Duration::from_millis(300));
        for poll in 2..10 {
            assert_eq!(link.next_event().unwrap().polled_at, poll);
        }
        assert!(link.in_step());
    }

    #[test]
    fn answers_in_time_are_clock_samples() {
        let mut link = Link::new(Stalling::default(), Duration::from_millis(30));
        assert_eq!(link.next_event().unwrap().polled_at, 1);
        assert!(link.in_step());
    }

    #[test]
    fn an_answer_there_when_the_time_is_up_counts() {
        let port = LateReader {
            late: Some(Duration::from_millis(60)),
            answer: VecDeque::new(),
        };
        let mut link = Link::new(port, Duration::from_millis(30));
        assert_eq!(link.version().unwrap(), Firmware(*b"1.5"));
        assert!(link.in_step());
    }
}
