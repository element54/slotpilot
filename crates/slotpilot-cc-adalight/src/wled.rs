//! Moving a WLED controller to another speed. WLED takes single command
//! bytes on its serial port while it is not in the middle of a frame
//! (WLED's documentation, "Changing Baud Rate", and its `wled_serial.cpp`):
//! 0xB0 to 0xB7 change the speed until it restarts, and `v` is answered
//! with its version. It says nothing when it has the speed already.
//!
//! Which speed WLED has when the port opens is not known: 115200 after a
//! restart (unless set otherwise in its settings), the speed of the last
//! connection if it kept running. So it is told at 115200 first and asked
//! for its version at the speed wanted; without an answer it is told at
//! every speed it knows, again and again for a few seconds, since it may
//! just be starting. What it hears at a speed not its own is noise to it.

use std::io::{self, ErrorKind};
use std::thread;
use std::time::Instant;

use crate::{Port, Timing, send_all};

/// The speeds WLED can be moved to, each with its command, fastest first.
/// In this order a WLED moved once only hears slower noise after it, which
/// holds no command that would move it again.
pub const SPEEDS: [(u32, u8); 8] = [
    (1_500_000, 0xB7),
    (1_000_000, 0xB6),
    (921_600, 0xB5),
    (576_000, 0xB4),
    (500_000, 0xB3),
    (460_800, 0xB2),
    (230_400, 0xB1),
    (115_200, 0xB0),
];

/// WLED's own speed after a restart.
pub const START_SPEED: u32 = 115_200;

/// The command that moves WLED to `baud`, if there is one.
pub fn command(baud: u32) -> Option<u8> {
    SPEEDS
        .iter()
        .find(|(speed, _)| *speed == baud)
        .map(|(_, command)| *command)
}

/// Moves the WLED on `port` to `baud`, whatever speed it has, and leaves
/// the port at `baud`. `leds` is how many LEDs a frame has that a broken
/// connection may have left unfinished. Returns the version WLED
/// answers; `None` if it says nothing, as one without a pin to answer
/// with does: whether it changed is then not known.
pub(crate) fn switch(
    port: &mut impl Port,
    baud: u32,
    leds: usize,
    timing: &Timing,
) -> io::Result<Option<String>> {
    let Some(command) = command(baud) else {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!("WLED cannot be switched to {baud} baud"),
        ));
    };
    let until = Instant::now() + timing.wled_answer;
    // Dark LEDs to whom a frame is unfinished, nothing to a WLED that
    // waits for one; after it the next byte counts as a command.
    let rest = vec![0; 3 * leds + 1];
    let tell = |port: &mut _, speed: u32, command: u8| -> io::Result<()> {
        Port::set_baud(port, speed)?;
        let mut bytes = rest.clone();
        bytes.push(command);
        send_all(port, &bytes, timing)
    };
    let mut speeds: &[(u32, u8)] = &[(START_SPEED, 0)];
    loop {
        for (speed, _) in speeds {
            tell(port, *speed, command)?;
            // It takes the byte and changes before it is spoken to again.
            thread::sleep(timing.wled_settle);
        }
        tell(port, baud, b'v')?;
        if let Some(version) = answer(port, timing)? {
            return Ok(Some(version));
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        speeds = &SPEEDS;
    }
}

/// The version in WLED's answer (`WLED 0.15.0` and a line end), waited for
/// a short while.
fn answer(port: &mut impl Port, timing: &Timing) -> io::Result<Option<String>> {
    let until = Instant::now() + timing.wled_version;
    let mut heard = Vec::new();
    let mut buffer = [0; 256];
    while Instant::now() < until {
        match port.read(&mut buffer) {
            Ok(n) => {
                heard.extend_from_slice(&buffer[..n]);
                if let Some(version) = version_in(&heard) {
                    return Ok(Some(version));
                }
                if n == 0 {
                    thread::sleep(timing.poll);
                }
            }
            Err(e) if crate::passes(&e) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

/// The first whole `WLED <version>` line in `heard`, which may begin with
/// anything.
fn version_in(heard: &[u8]) -> Option<String> {
    const NAME: &[u8] = b"WLED ";
    let start = heard.windows(NAME.len()).position(|part| part == NAME)?;
    let line = &heard[start..];
    let end = line
        .iter()
        .position(|byte| *byte == b'\r' || *byte == b'\n')?;
    let version = std::str::from_utf8(&line[NAME.len()..end]).ok()?;
    let plain = (1..=32).contains(&version.len()) && version.bytes().all(|b| b.is_ascii_graphic());
    plain.then(|| version.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Board, FakePort};

    fn quick() -> Timing {
        Timing::quick()
    }

    #[test]
    fn the_commands_are_those_wled_documents() {
        let documented = [
            (0xB0, 115_200),
            (0xB1, 230_400),
            (0xB2, 460_800),
            (0xB3, 500_000),
            (0xB4, 576_000),
            (0xB5, 921_600),
            (0xB6, 1_000_000),
            (0xB7, 1_500_000),
        ];
        assert_eq!(SPEEDS.len(), documented.len());
        for (byte, baud) in documented {
            assert_eq!(command(baud), Some(byte));
        }
        assert_eq!(command(2_000_000), None);
        assert_eq!(command(250_000), None);
    }

    #[test]
    fn moves_wled_from_any_speed_to_any_other() {
        for (from, _) in SPEEDS {
            for (to, _) in SPEEDS {
                let (mut port, state) = FakePort::new(Board::wled(from));
                let version = switch(&mut port, to, 10, &quick()).unwrap();
                assert_eq!(version.as_deref(), Some("0.15.0"), "{from} to {to}");
                let state = state.lock().unwrap();
                assert_eq!((state.board.baud, state.baud), (to, to), "{from} to {to}");
            }
        }
    }

    #[test]
    fn a_wled_just_started_is_moved_at_the_first_try() {
        let (mut port, state) = FakePort::new(Board::wled(115_200));
        switch(&mut port, 921_600, 10, &quick()).unwrap();
        assert_eq!(state.lock().unwrap().speeds, [115_200, 921_600]);
    }

    #[test]
    fn an_unfinished_frame_does_not_swallow_the_command() {
        let (mut port, state) = FakePort::new(Board::wled(500_000));
        // A connection broke after the header and half an LED.
        port.set_baud(500_000).unwrap();
        std::io::Write::write_all(&mut port, &[b'A', b'd', b'a', 0, 9, 9 ^ 0x55, 1, 2]).unwrap();
        switch(&mut port, 1_000_000, 10, &quick()).unwrap();
        assert_eq!(state.lock().unwrap().board.baud, 1_000_000);
    }

    #[test]
    fn a_wled_that_cannot_answer_is_moved_all_the_same() {
        let (mut port, state) = FakePort::new(Board {
            answers: false,
            ..Board::wled(460_800)
        });
        assert_eq!(switch(&mut port, 921_600, 10, &quick()).unwrap(), None);
        let state = state.lock().unwrap();
        assert_eq!((state.board.baud, state.baud), (921_600, 921_600));
    }

    #[test]
    fn a_wled_still_starting_is_told_again() {
        let (mut port, state) = FakePort::new(Board {
            deaf_for: 3,
            ..Board::wled(115_200)
        });
        let version = switch(&mut port, 921_600, 10, &quick()).unwrap();
        assert_eq!(version.as_deref(), Some("0.15.0"));
        assert_eq!(state.lock().unwrap().board.baud, 921_600);
    }

    #[test]
    fn a_speed_wled_lacks_is_refused() {
        let (mut port, _) = FakePort::new(Board::wled(115_200));
        let error = switch(&mut port, 2_000_000, 10, &quick()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn finds_the_version_among_other_output() {
        assert_eq!(
            version_in(b"\x00\xffBaud is now 921600\r\nWLED 0.14.4\r\n").as_deref(),
            Some("0.14.4")
        );
        assert_eq!(version_in(b"WLED 0.14"), None);
        assert_eq!(version_in(b"WLED \r\n"), None);
        assert_eq!(version_in(b"Ada\n"), None);
    }
}
