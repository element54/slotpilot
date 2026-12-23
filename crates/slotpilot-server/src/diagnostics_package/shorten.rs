//! Keeping only the newest whole lines of a log that is too large, and
//! reading no more of a file than that.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// The end of a text file.
#[derive(Debug, PartialEq, Eq)]
pub struct Tail {
    /// Whole lines, but for the last one if the file ends within a line.
    pub text: String,
    /// How many bytes before them were left out.
    pub left_out: u64,
}

/// Reads the newest whole lines of the file `path`, at most `max` bytes of
/// it, however large it is and whatever is written to it meanwhile.
pub fn read_tail(path: &Path, max: usize) -> io::Result<Tail> {
    // Looked at before it is opened: opening a named pipe would wait.
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
    }
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let start = size.saturating_sub(max as u64);
    // One byte more, to see whether a line begins at `start`.
    let from = start.saturating_sub(1);
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(size - from).read_to_end(&mut bytes)?;
    let skipped = if start == 0 { 0 } else { next_line(&bytes) };
    Ok(Tail {
        text: String::from_utf8_lossy(&bytes[skipped..]).into_owned(),
        left_out: from + skipped as u64,
    })
}

/// The newest whole lines of `text`, at most `max` bytes, and how many
/// bytes before them were left out.
pub fn keep_newest(mut text: String, max: usize) -> (String, u64) {
    if text.len() <= max {
        return (text, 0);
    }
    let from = text.len() - max - 1;
    let cut = from + next_line(&text.as_bytes()[from..]);
    // After a line break or at the end, so between characters.
    text.drain(..cut);
    (text, cut as u64)
}

/// Where the first line that begins after the first byte does; the end if
/// none does.
fn next_line(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(bytes.len(), |end| end + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tail(content: &[u8], max: usize) -> Tail {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.log");
        fs::write(&path, content).unwrap();
        read_tail(&path, max).unwrap()
    }

    #[test]
    fn a_small_file_is_read_whole() {
        for max in [8, 100] {
            assert_eq!(
                tail(b"one\ntwo\n", max),
                Tail {
                    text: "one\ntwo\n".to_owned(),
                    left_out: 0
                }
            );
        }
    }

    #[test]
    fn a_large_file_loses_its_oldest_lines() {
        // The limit falls within a line, or right between two.
        for max in [4, 5, 8] {
            let tail = tail(b"one\ntwo\nthree\nfou", max);
            assert_eq!(tail.text, "fou", "{max}");
            assert_eq!(tail.left_out, 14);
        }
        assert_eq!(tail(b"one\ntwo\n", 4).text, "two\n");
        // A line longer than the limit is never cut.
        assert_eq!(tail(b"a very long line", 4).text, "");
    }

    #[test]
    fn letters_cut_in_half_and_broken_ones_do_no_harm() {
        assert_eq!(tail("ää\nö\n".as_bytes(), 6).text, "ö\n");
        assert_eq!(tail(b"\xff\n", 6).text, "\u{fffd}\n");
    }

    #[test]
    fn only_files_are_read() {
        let folder = tempfile::tempdir().unwrap();
        assert!(read_tail(folder.path(), 10).is_err());
        let gone = read_tail(&folder.path().join("gone"), 10).unwrap_err();
        assert_eq!(gone.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_text_keeps_its_newest_lines() {
        let keep = |text: &str, max| keep_newest(text.to_owned(), max);
        assert_eq!(keep("one\ntwo\n", 8), ("one\ntwo\n".to_owned(), 0));
        assert_eq!(keep("one\ntwo\n", 7), ("two\n".to_owned(), 4));
        assert_eq!(keep("one\ntwo\n", 4), ("two\n".to_owned(), 4));
        assert_eq!(keep("ää\nää\n", 6), ("ää\n".to_owned(), 5));
        assert_eq!(keep("long", 2), (String::new(), 4));
    }
}
