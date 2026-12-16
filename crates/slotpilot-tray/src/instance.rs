//! One tray per user and data folder: the first holds a lock in the data
//! folder; another start hands its wish to the first over a connection on
//! this machine and ends. The folder `tray` in the data folder holds the
//! lock and where to connect, with a secret only this user can read, so
//! that nobody else on the machine can ask for anything.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FOLDER: &str = "tray";
const LOCK: &str = "lock";
const PORT: &str = "port";

/// How long a start waits for the first tray to take its wish; it may just
/// have begun.
const CONNECT_WAIT: Duration = Duration::from_secs(5);
/// How long `--quit` waits for the end: the question during a run waits for
/// an answer.
const QUIT_WAIT: Duration = Duration::from_secs(120);

/// What another start wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    /// Show that it runs: open race control.
    Open,
    /// End; the connection stays open until then.
    Quit,
}

impl Wish {
    fn word(self) -> &'static str {
        match self {
            Wish::Open => "open",
            Wish::Quit => "quit",
        }
    }
}

/// Another start that waits for the end of this tray.
#[derive(Debug)]
pub struct Waiting(TcpStream);

impl Waiting {
    /// The tray goes on.
    pub fn refuse(mut self) {
        let _ = self.0.write_all(b"no\n");
    }
}

/// The right to be the only tray, as long as it is kept.
#[derive(Debug)]
pub struct Instance {
    _lock: File,
    folder: PathBuf,
}

impl Instance {
    /// Becomes the only tray of `data_dir`; `None` if one runs already.
    pub fn claim(data_dir: &Path) -> std::io::Result<Option<Instance>> {
        let folder = data_dir.join(FOLDER);
        std::fs::create_dir_all(&folder)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(folder.join(LOCK))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Instance {
                _lock: lock,
                folder,
            })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(error)) => Err(error),
        }
    }

    /// Takes the wishes of other starts from now on; `wished` gets each, on
    /// a thread of its own, with who waits for it.
    pub fn listen(
        &self,
        wished: impl Fn(Wish, Option<Waiting>) + Send + 'static,
    ) -> std::io::Result<()> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let mut secret = [0; 16];
        getrandom::fill(&mut secret).map_err(std::io::Error::other)?;
        let secret: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = self.folder.join(PORT);
        // Anew, so that it has the rights given here.
        let _ = std::fs::remove_file(&path);
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let port = listener.local_addr()?.port();
        writeln!(options.open(path)?, "{port} {secret}")?;
        std::thread::Builder::new()
            .name("instance".to_owned())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    if let Some((wish, waiting)) = take(stream, &secret) {
                        wished(wish, waiting);
                    }
                }
            })?;
        Ok(())
    }
}

/// The wish that comes over `stream`, if it knows the secret.
fn take(mut stream: TcpStream, secret: &str) -> Option<(Wish, Option<Waiting>)> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut line = String::new();
    BufReader::new((&stream).take(256))
        .read_line(&mut line)
        .ok()?;
    let (given, word) = line.trim_end().split_once(' ')?;
    if given != secret {
        return None;
    }
    if word == Wish::Quit.word() {
        return Some((Wish::Quit, Some(Waiting(stream))));
    }
    if word == Wish::Open.word() {
        stream.write_all(b"ok\n").ok()?;
        return Some((Wish::Open, None));
    }
    None
}

/// Hands `wish` to the tray that runs for `data_dir`; `true` once it was
/// taken, for [`Wish::Quit`] once that tray has ended, `false` if it goes
/// on.
pub fn hand_over(data_dir: &Path, wish: Wish) -> std::io::Result<bool> {
    let path = data_dir.join(FOLDER).join(PORT);
    let until = Instant::now() + CONNECT_WAIT;
    let (mut stream, secret) = loop {
        // Read afresh: a tray that just began writes it anew.
        let connected = std::fs::read_to_string(&path).and_then(|text| {
            let (port, secret) = text
                .trim()
                .split_once(' ')
                .and_then(|(port, secret)| Some((port.parse::<u16>().ok()?, secret.to_owned())))
                .ok_or_else(|| std::io::Error::other("no port"))?;
            Ok((TcpStream::connect((Ipv4Addr::LOCALHOST, port))?, secret))
        });
        match connected {
            Ok(connected) => break connected,
            Err(error) if Instant::now() >= until => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    writeln!(stream, "{secret} {}", wish.word())?;
    stream.set_read_timeout(Some(match wish {
        Wish::Open => CONNECT_WAIT,
        Wish::Quit => QUIT_WAIT,
    }))?;
    let mut answer = String::new();
    let heard = BufReader::new(stream).read_line(&mut answer);
    Ok(match wish {
        Wish::Open => answer.trim_end() == "ok",
        // The connection ends with the tray, on Windows as an error.
        Wish::Quit => match heard {
            Ok(_) => answer.is_empty(),
            Err(error) => error.kind() == std::io::ErrorKind::ConnectionReset,
        },
    })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn only_one_at_a_time() {
        let data = tempfile::tempdir().unwrap();
        let first = Instance::claim(data.path()).unwrap().expect("free");
        assert!(Instance::claim(data.path()).unwrap().is_none());
        drop(first);
        // The lock belongs to the open file, not to this handle: a program
        // another test starts in this moment holds a copy of it until it
        // runs, so it may outlast the drop for a moment.
        let until = Instant::now() + Duration::from_secs(5);
        while Instance::claim(data.path()).unwrap().is_none() {
            assert!(Instant::now() < until, "still taken");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn another_start_hands_over_its_wish() {
        let data = tempfile::tempdir().unwrap();
        let first = Instance::claim(data.path()).unwrap().unwrap();
        let (sender, wishes) = channel();
        first
            .listen(move |wish, waiting| {
                let _ = sender.send((wish, waiting));
            })
            .unwrap();
        assert!(hand_over(data.path(), Wish::Open).unwrap());
        assert_eq!(wishes.recv().unwrap().0, Wish::Open);

        for goes_on in [true, false] {
            let folder = data.path().to_owned();
            let asking = std::thread::spawn(move || hand_over(&folder, Wish::Quit).unwrap());
            let (wish, waiting) = wishes.recv().unwrap();
            assert_eq!(wish, Wish::Quit);
            let waiting = waiting.unwrap();
            if goes_on {
                waiting.refuse();
            } else {
                drop(waiting);
            }
            assert_eq!(asking.join().unwrap(), !goes_on);
        }
    }

    #[test]
    fn strangers_are_not_heard() {
        let data = tempfile::tempdir().unwrap();
        let first = Instance::claim(data.path()).unwrap().unwrap();
        let (sender, wishes) = channel();
        first
            .listen(move |wish, _| {
                let _ = sender.send(wish);
            })
            .unwrap();
        let port = std::fs::read_to_string(data.path().join(FOLDER).join(PORT)).unwrap();
        let port: u16 = port.split(' ').next().unwrap().parse().unwrap();
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        writeln!(stream, "guess quit").unwrap();
        // Closed without an answer.
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        assert_eq!(answer, "");
        assert!(wishes.try_recv().is_err());
    }
}
