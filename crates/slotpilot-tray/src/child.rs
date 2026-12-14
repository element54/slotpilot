//! The service as the tray's own child process: finding the program,
//! starting it with the private channel of `slotpilot-control` and hearing
//! what it says and how it ends.

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use slotpilot_control::{CONTROL_FLAG, Command as Order, Event, LOG_DIR_VAR, SUPERVISED_VAR};

use crate::logs::PerLog;

/// The file in the log folder with what the service writes to standard
/// error: the warnings its console shows, and why it crashed. Not named as the log files, which the
/// service deletes when there are too many.
pub const ERRORS_FILE: &str = "service-errors.txt";
/// A larger one is begun anew with the next start.
const MAX_ERRORS: u64 = 1024 * 1024;

/// How long after its end the service's last words may still be on the way,
/// if something it started holds its output open.
const LAST_WORDS: Duration = Duration::from_millis(500);

fn file_name() -> String {
    format!("slotpilot-server{}", std::env::consts::EXE_SUFFIX)
}

/// The service's program: in the folder `beside` (the tray's own), else in
/// the folders of `path` (the variable `PATH`).
pub fn find_server(beside: Option<&Path>, path: Option<&OsStr>) -> Option<PathBuf> {
    let name = file_name();
    let on_path = path.map(std::env::split_paths).into_iter().flatten();
    beside
        .map(Path::to_path_buf)
        .into_iter()
        .chain(on_path.filter(|folder| folder.is_absolute()))
        .map(|folder| folder.join(&name))
        .find(|file| file.is_file())
}

/// What the running service makes heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Event(Event),
    /// Its standard output closed: it ends right now.
    Silence,
}

#[derive(Debug)]
pub struct Service {
    child: Child,
    stdin: Option<ChildStdin>,
    silent: bool,
    ended: Option<(Instant, Option<i32>)>,
}

/// Where standard error goes: a file, never a pipe to the tray, so that the
/// service can still write to it when the tray is gone.
fn errors_to(log_dir: &Path) -> std::io::Result<File> {
    std::fs::create_dir_all(log_dir)?;
    let path = log_dir.join(ERRORS_FILE);
    let large = std::fs::metadata(&path).is_ok_and(|file| file.len() > MAX_ERRORS);
    if large {
        std::fs::remove_file(&path)?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

impl Service {
    /// Starts `program` with those of its `logs` that are on in `log_dir`
    /// and the variables `env` besides the tray's own; `hear` gets what it
    /// says, on a thread of its own.
    pub fn start(
        program: &Path,
        log_dir: &Path,
        logs: PerLog<bool>,
        env: &[(String, String)],
        hear: impl Fn(Heard) + Send + 'static,
    ) -> std::io::Result<Service> {
        let mut command = Command::new(program);
        command.arg(CONTROL_FLAG);
        for (on, option) in [
            (logs.server, "--log-dir"),
            (logs.controller, "--controller-log"),
        ] {
            if on {
                command.arg(option).arg(log_dir);
            }
        }
        command
            .env(LOG_DIR_VAR, log_dir)
            .env(SUPERVISED_VAR, "1")
            .envs(env.iter().cloned())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(errors_to(log_dir).map_or_else(|_| Stdio::null(), Stdio::from));
        // In a group of its own, so that Ctrl-C in a terminal or its end
        // reaches only the tray, which then ends the service in order.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        // Without a console window, also for what the service starts.
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let stdin = child.stdin.take();
        if let Some(stdout) = child.stdout.take() {
            std::thread::Builder::new()
                .name("service".to_owned())
                .spawn(move || {
                    let mut lines = BufReader::new(stdout).split(b'\n');
                    while let Some(Ok(line)) = lines.next() {
                        let line = String::from_utf8_lossy(&line);
                        match Event::parse(&line) {
                            Some(event) => hear(Heard::Event(event)),
                            None => tracing::debug!("the service says: {}", line.trim_end()),
                        }
                    }
                    hear(Heard::Silence);
                })?;
        }
        tracing::info!("started {} (process {})", program.display(), child.id());
        Ok(Service {
            child,
            stdin,
            silent: false,
            ended: None,
        })
    }

    /// Takes note that its output closed.
    pub fn fell_silent(&mut self) {
        self.silent = true;
    }

    /// Whether its end is near, so that it is worth looking often.
    pub fn is_ending(&self) -> bool {
        self.silent || self.ended.is_some()
    }

    pub fn send(&mut self, order: Order) {
        if let Some(stdin) = &mut self.stdin
            && let Err(error) = writeln!(stdin, "{}", order.line()).and_then(|()| stdin.flush())
        {
            // It is ending already.
            tracing::debug!("cannot tell the service to {}: {error}", order.line());
        }
    }

    pub fn kill(&mut self) {
        tracing::warn!("the service does not end: killing it");
        if let Err(error) = self.child.kill() {
            tracing::error!("cannot kill the service: {error}");
        }
    }

    /// The exit code (`None` if a signal ended it) once the service has
    /// ended and everything it said was heard.
    pub fn ended(&mut self, now: Instant) -> Option<Option<i32>> {
        if self.ended.is_none() {
            match self.child.try_wait() {
                Ok(Some(status)) => self.ended = Some((now, status.code())),
                Ok(None) => {}
                Err(error) => {
                    tracing::error!("cannot see whether the service runs: {error}");
                }
            }
        }
        let (at, code) = self.ended?;
        (self.silent || now.duration_since(at) >= LAST_WORDS).then_some(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_beside_the_tray_comes_first() {
        let beside = tempfile::tempdir().unwrap();
        let on_path = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([Path::new("relative"), on_path.path()]).unwrap();
        let find = || find_server(Some(beside.path()), Some(&path));
        assert_eq!(find(), None);
        // A folder of that name is no program.
        std::fs::create_dir(beside.path().join(file_name())).unwrap();
        std::fs::write(on_path.path().join(file_name()), "").unwrap();
        assert_eq!(find(), Some(on_path.path().join(file_name())));
        std::fs::remove_dir(beside.path().join(file_name())).unwrap();
        std::fs::write(beside.path().join(file_name()), "").unwrap();
        assert_eq!(find(), Some(beside.path().join(file_name())));
        assert_eq!(find_server(None, None), None);
    }

    #[cfg(unix)]
    #[test]
    fn hears_what_a_service_says_and_how_it_ends() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("service");
        std::fs::write(
            &program,
            "#!/bin/sh\n\
             echo \"$@\" >&2\n\
             echo hello\n\
             echo \"slotpilot-control: {\\\"event\\\":\\\"busy\\\",\\\"busy\\\":true}\"\n\
             read order\n\
             [ \"$order\" = restart ] && exit 75\n",
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let logs = folder.path().join("logs");
        let (sender, heard) = std::sync::mpsc::channel();
        let mut service = Service::start(&program, &logs, crate::logs::DEFAULT, &[], move |what| {
            let _ = sender.send(what);
        })
        .unwrap();
        let hear = || heard.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(hear(), Heard::Event(Event::Busy { busy: true }));
        assert_eq!(service.ended(Instant::now()), None);
        service.send(Order::Restart);
        assert_eq!(hear(), Heard::Silence);
        service.fell_silent();
        let until = Instant::now() + Duration::from_secs(10);
        let code = loop {
            if let Some(code) = service.ended(Instant::now()) {
                break code;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(code, Some(75));
        let errors = std::fs::read_to_string(logs.join(ERRORS_FILE)).unwrap();
        assert_eq!(
            errors.trim(),
            format!("--control-stdin --log-dir {}", logs.display())
        );
    }
}
