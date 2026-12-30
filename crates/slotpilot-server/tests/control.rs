//! The service as a program that starts it sees it: commands over its
//! standard input, events on its standard output, and how it ends.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime};

use slotpilot_cc_wiring::Level;
use slotpilot_control::lan::Reach;
use slotpilot_control::{Command as Order, Event, FailureReason, Log};

/// Generous, for a busy machine.
const WAIT: Duration = Duration::from_secs(30);

struct Service {
    child: Child,
    stdin: Option<ChildStdin>,
    events: Receiver<Event>,
    data: tempfile::TempDir,
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Service {
    fn start(addr: &str) -> Service {
        let data = tempfile::tempdir().unwrap();
        Service::start_with(addr, data, &[])
    }

    /// Starts it with the data folder `data`, in which `logs` is for the
    /// logs switched on later, and further arguments.
    fn start_with(addr: &str, data: tempfile::TempDir, args: &[&str]) -> Service {
        let mut child = Command::new(env!("CARGO_BIN_EXE_slotpilot-server"))
            .args([slotpilot_control::CONTROL_FLAG, "--no-browser"])
            .args(args)
            .env(slotpilot_control::LOG_DIR_VAR, data.path().join("logs"))
            .env(slotpilot_control::place::ADDR_VAR, addr)
            .env(slotpilot_control::place::DATA_DIR_VAR, data.path())
            .env(slotpilot_control::SUPERVISED_VAR, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (sender, events) = channel();
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if let Some(event) = Event::parse(&line)
                    && sender.send(event).is_err()
                {
                    // Closes the pipe, as a program that ended does.
                    break;
                }
            }
        });
        Service {
            child,
            stdin,
            events,
            data,
        }
    }

    fn event(&self) -> Event {
        self.events.recv_timeout(WAIT).expect("an event")
    }

    /// Whether the log files and the controller log are on at the start.
    fn logs(&self) -> [(bool, Option<String>); 2] {
        [Log::Server, Log::Controller].map(|log| self.log(log))
    }

    /// How it says the log `wanted` is.
    fn log(&self, wanted: Log) -> (bool, Option<String>) {
        match self.event() {
            Event::Log { log, on, error } if log == wanted => (on, error),
            other => panic!("{other:?}"),
        }
    }

    /// The address it listens on, once it does, with both logs off.
    fn listening(&self) -> SocketAddr {
        assert_eq!(self.logs(), [(false, None), (false, None)]);
        self.listens()
    }

    /// The address it listens on, once it does; it says first that phones
    /// cannot reach it, since it listens on this machine only.
    fn listens(&self) -> SocketAddr {
        assert_eq!(
            self.event(),
            Event::DisplayAddress {
                reach: Reach::LocalOnly
            }
        );
        match self.event() {
            Event::Listening { address, version } => {
                assert_eq!(version, env!("CARGO_PKG_VERSION"));
                address
            }
            other => panic!("{other:?}"),
        }
    }

    fn order(&mut self, order: Order) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{}", order.line()).unwrap();
    }

    fn ended(&mut self) -> ExitStatus {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < until, "the service goes on");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The first administrator, logged in at the service.
struct Admin {
    base: String,
    cookie: String,
}

impl Admin {
    fn new(base: String) -> Admin {
        let login = ureq::post(format!("{base}/api/setup"))
            .header("content-type", "application/json")
            .send(r#"{"name": "Anna", "password": "anna-password"}"#)
            .unwrap();
        let cookie = login.headers()["set-cookie"].to_str().unwrap();
        let cookie = cookie.split(';').next().unwrap().to_owned();
        Admin { base, cookie }
    }

    fn try_command(&self, body: &str) -> bool {
        ureq::post(format!("{}/api/commands", self.base))
            .header("content-type", "application/json")
            .header("cookie", &self.cookie)
            .send(body)
            .is_ok()
    }

    fn command(&self, body: &str) {
        assert!(self.try_command(body), "{body}");
    }

    /// Starts a run; the controller may still be connecting.
    fn start(&self) {
        until("the run starts", || {
            self.try_command(r#"{"type": "start"}"#).then_some(())
        });
    }

    fn put(&self, path: &str, body: &str) {
        ureq::put(format!("{}{path}", self.base))
            .header("content-type", "application/json")
            .header("cookie", &self.cookie)
            .send(body)
            .unwrap();
    }

    fn post(&self, path: &str) {
        ureq::post(format!("{}{path}", self.base))
            .header("cookie", &self.cookie)
            .send_empty()
            .unwrap();
    }

    fn get(&self, path: &str) -> String {
        ureq::get(format!("{}{path}", self.base))
            .header("cookie", &self.cookie)
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap()
    }
}

/// What `look` finds, looking again until it does.
fn until<T>(what: &str, look: impl Fn() -> Option<T>) -> T {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < until, "waited in vain until {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn switch(log: Log, on: bool) -> Order {
    Order::Log { log, on }
}

#[test]
fn it_tells_when_it_listens_and_stops_when_told() {
    let mut service = Service::start("127.0.0.1:0");
    assert_ne!(service.listening().port(), 0);
    assert_eq!(service.event(), Event::Busy { busy: false });
    service.order(Order::Stop);
    assert_eq!(service.event(), Event::Stopping { restart: false });
    assert_eq!(service.ended().code(), Some(0));
}

#[test]
fn it_tells_where_displays_reach_it_when_that_changes() {
    let service = Service::start("127.0.0.1:0");
    let address = service.listening();
    assert_eq!(service.event(), Event::Busy { busy: false });
    let admin = Admin::new(format!("http://{address}"));
    let path = "/api/settings/display-address";
    admin.put(path, r#"{"fixed": "http://slotpilot.local:8080"}"#);
    assert_eq!(
        service.event(),
        Event::DisplayAddress {
            reach: Reach::At("http://slotpilot.local:8080".into())
        }
    );
    admin.put(path, r#"{"fixed": null}"#);
    assert_eq!(
        service.event(),
        Event::DisplayAddress {
            reach: Reach::LocalOnly
        }
    );
}

#[test]
fn a_restart_is_left_to_the_supervisor() {
    let mut service = Service::start("127.0.0.1:0");
    service.listening();
    assert_eq!(service.event(), Event::Busy { busy: false });
    service.order(Order::Restart);
    assert_eq!(service.event(), Event::Stopping { restart: true });
    assert_eq!(
        service.ended().code(),
        Some(slotpilot_control::EXIT_RESTART)
    );
}

#[test]
fn it_tells_whether_the_service_page_stops_or_restarts_it() {
    for (path, restart, code) in [
        ("/api/service/stop", false, 0),
        (
            "/api/service/restart",
            true,
            slotpilot_control::EXIT_RESTART,
        ),
    ] {
        let mut service = Service::start("127.0.0.1:0");
        let admin = Admin::new(format!("http://{}", service.listening()));
        assert_eq!(service.event(), Event::Busy { busy: false });
        admin.post(path);
        assert_eq!(service.event(), Event::Stopping { restart }, "{path}");
        assert_eq!(service.ended().code(), Some(code), "{path}");
    }
}

#[test]
fn it_stops_gracefully_when_the_other_program_is_gone() {
    let mut service = Service::start("127.0.0.1:0");
    service.listening();
    // Both ends go, as when the other program crashes.
    service.events = channel().1;
    service.stdin = None;
    assert_eq!(service.ended().code(), Some(0));
}

#[test]
fn it_says_that_the_address_is_taken() {
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = taken.local_addr().unwrap().to_string();
    let mut service = Service::start(&addr);
    service.logs();
    match service.event() {
        Event::Failed { reason, message } => {
            assert_eq!(reason, FailureReason::AddressInUse);
            assert!(message.contains(&addr), "{message}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(service.ended().code(), Some(1));
}

#[test]
fn it_tells_when_a_run_begins_and_ends() {
    let mut service = Service::start("127.0.0.1:0");
    let base = format!("http://{}", service.listening());
    assert_eq!(service.event(), Event::Busy { busy: false });

    let admin = Admin::new(base);
    admin.command(r#"{"type": "select_kind", "kind": "practice"}"#);
    admin.start();
    assert_eq!(service.event(), Event::Busy { busy: true });
    admin.command(r#"{"type": "discard"}"#);
    assert_eq!(service.event(), Event::Busy { busy: false });

    service.order(Order::Stop);
    assert_eq!(service.ended().code(), Some(0));
}

/// The controller logs in `folder`, the oldest first, with their texts.
fn controller_logs(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.starts_with("controller-")
        })
        .collect();
    // A second one of the same second sorts before the first by name.
    files.sort_by_key(|path| path.metadata().unwrap().modified().unwrap());
    files
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            (path, text)
        })
        .collect()
}

#[test]
fn the_logs_are_switched_during_a_race_without_touching_the_connection() {
    let (device, fake) = slotpilot_cc_osrp::fake::listening();
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir(data.path().join("tracks")).unwrap();
    let track = format!(
        r##"{{"format": "slotpilot.track", "version": 2, "name": "Fake", "grid": "past_line",
            "devices": [{{"id": "relays", "name": "Relays", "main": true,
                "connection": {{"kind": "osrp_tcp", "host": "127.0.0.1", "port": {}}}}}],
            "lanes": [{{"color": "#3b82f6", "min_lap_s": 0.05,
                "sensor": {{"device": "relays", "input": 1, "active": "low"}},
                "power": {{"device": "relays", "output": 3, "on": "high"}}}}]}}"##,
        device.port()
    );
    std::fs::write(data.path().join("tracks/fake.json"), track).unwrap();
    // Without start lights, so the race runs at the start and no pass is
    // a false start.
    std::fs::create_dir(data.path().join("races")).unwrap();
    std::fs::write(
        data.path().join("races/plain.json"),
        r#"{"format": "slotpilot.race", "version": 1, "name": "Plain",
            "mode": {"kind": "laps", "laps": 10}, "finish": "each_driver",
            "pause": {"running_lap": "continue", "race_clock": "runs"}}"#,
    )
    .unwrap();
    let logs = data.path().join("logs");
    let mut service = Service::start_with("127.0.0.1:0", data, &[]);
    let admin = Admin::new(format!("http://{}", service.listening()));
    assert_eq!(service.event(), Event::Busy { busy: false });
    admin.command(r#"{"type": "select_track", "id": "fake"}"#);
    admin.start();
    assert_eq!(service.event(), Event::Busy { busy: true });
    // How often something happened in the race so far.
    let happened = |kind: &str| {
        let kind = format!(r#""kind":"{kind}""#);
        admin.get("/api/run").matches(&kind).count()
    };
    until("the race runs", || (happened("start") == 1).then_some(()));
    // A pass is written to the controller log on its way to the race, so
    // each is waited for in the race too: else the next step may begin
    // before it got there (a busy machine).
    let pass = |count: usize| {
        {
            let mut fake = fake.lock().unwrap();
            fake.set_input(1, Level::Low);
            fake.set_input(1, Level::High);
        }
        until("the pass counts", || {
            (happened("pass") == count).then_some(())
        });
    };
    let greeted = || fake.lock().unwrap().received_starting("HELLO").len();
    let asked_the_clock = || fake.lock().unwrap().received_starting("PING").len();
    let before = greeted();
    pass(1);
    assert_eq!(controller_logs(&logs), []);

    service.order(switch(Log::Controller, true));
    assert_eq!(service.log(Log::Controller), (true, None));
    pass(2);
    until("the pass is in the log", || {
        let text = &controller_logs(&logs)[0].1;
        (text.contains("[relays] pass, lane 1") && text.contains("← ")).then_some(())
    });
    service.order(switch(Log::Controller, false));
    assert_eq!(service.log(Log::Controller), (false, None));
    let first = controller_logs(&logs);
    assert_eq!(first.len(), 1);
    assert!(first[0].1.contains("[relays] connected already: "));
    assert_eq!(
        first[0].1.matches("pass, lane 1").count(),
        1,
        "{}",
        first[0].1
    );
    pass(3);
    // The device is asked for its clock all the time; twice more is
    // enough to have written a clock sample if the log were on.
    let asked = asked_the_clock();
    until("the clock is asked twice more", || {
        (asked_the_clock() >= asked + 2).then_some(())
    });
    assert_eq!(controller_logs(&logs), first);

    service.order(switch(Log::Controller, true));
    assert_eq!(service.log(Log::Controller), (true, None));
    pass(4);
    until("the second log has the pass", || {
        let files = controller_logs(&logs);
        assert_eq!(files.len(), 2);
        files
            .iter()
            .filter(|(path, _)| *path != first[0].0)
            .any(|(_, text)| text.contains("pass, lane 1"))
            .then_some(())
    });

    // The log files come and go too, and the service page knows.
    let status = || admin.get("/api/service");
    assert!(status().contains(r#""log_dir":null"#));
    service.order(switch(Log::Server, true));
    assert_eq!(service.log(Log::Server), (true, None));
    assert!(!status().contains(r#""log_dir":null"#));
    service.order(switch(Log::Server, false));
    assert_eq!(service.log(Log::Server), (false, None));
    assert!(status().contains(r#""log_dir":null"#));

    assert_eq!(greeted(), before, "connected anew");
    assert_eq!(happened("pass"), 4);
    assert_eq!(happened("pause"), 0);
    service.order(Order::Stop);
    assert_eq!(service.event(), Event::Stopping { restart: false });
    assert_eq!(service.ended().code(), Some(0));
}

#[test]
fn a_log_that_cannot_be_opened_does_not_keep_it_from_running() {
    let data = tempfile::tempdir().unwrap();
    let file = data.path().join("file");
    std::fs::write(&file, "").unwrap();
    let file = file.display().to_string();
    let args = ["--log-dir", &file, "--controller-log", &file];
    let mut service = Service::start_with("127.0.0.1:0", data, &args);
    for (on, error) in service.logs() {
        assert!(!on);
        assert!(error.unwrap().contains(&file));
    }
    service.listens();
    service.order(Order::Stop);
    assert_eq!(service.ended().code(), Some(0));
}

/// On a disk that is full the files can be opened but not written.
#[cfg(target_os = "linux")]
#[test]
fn a_log_that_cannot_be_written_any_more_is_switched_off() {
    let data = tempfile::tempdir().unwrap();
    let logs = data.path().join("logs");
    std::fs::create_dir(&logs).unwrap();
    // Also tomorrow's, in case it is midnight.
    for hours in [0, 24] {
        let day = SystemTime::now() + Duration::from_secs(hours * 60 * 60);
        let day = slotpilot_store::utc_timestamp(day);
        let file = logs.join(format!("slotpilot.{}.log", &day[..10]));
        std::os::unix::fs::symlink("/dev/full", file).unwrap();
    }
    let args = ["--log-dir", &logs.display().to_string()];
    let mut service = Service::start_with("127.0.0.1:0", data, &args);
    assert_eq!(service.logs(), [(true, None), (false, None)]);
    let failed = until("the log fails", || match service.event() {
        Event::Log { log, on, error } => Some((log, on, error)),
        _ => None,
    });
    let (Log::Server, false, Some(error)) = failed else {
        panic!("{failed:?}");
    };
    assert!(error.contains("cannot write the log files"), "{error}");
    service.order(Order::Stop);
    assert_eq!(service.ended().code(), Some(0));
}

#[test]
fn old_controller_logs_go_only_from_the_folder_of_the_other_program() {
    let data = tempfile::tempdir().unwrap();
    let [logs, own] = ["logs", "own"].map(|name| data.path().join(name));
    let old = "controller-2020-01-01T10-00-00Z.log";
    for folder in [&logs, &own] {
        std::fs::create_dir(folder).unwrap();
        let file = std::fs::File::create(folder.join(old)).unwrap();
        let written = SystemTime::now() - Duration::from_secs(31 * 24 * 60 * 60);
        file.set_modified(written).unwrap();
    }
    let args = ["--controller-log", &own.display().to_string()];
    let mut service = Service::start_with("127.0.0.1:0", data, &args);
    assert_eq!(service.logs(), [(false, None), (true, None)]);
    service.listens();
    until("the old log is gone", || {
        (!logs.join(old).exists()).then_some(())
    });
    assert!(own.join(old).exists());
    service.order(Order::Stop);
    assert_eq!(service.ended().code(), Some(0));
}

/// The start completes a restore cut off and then clears the temporary
/// files, so also those that came in with it.
#[test]
fn temporary_files_left_behind_go_once_what_was_cut_off_is_completed() {
    let data = tempfile::tempdir().unwrap();
    let old = |name: &str, content: &str| {
        let path = data.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60))
            .unwrap();
        path
    };
    let staged = ".restore-aB3dE6/photos";
    old(&format!("{staged}/7.png"), "photo");
    old(&format!("{staged}/.7.png.aB3dE6.tmp"), "");
    old(&format!("{staged}/.holiday.png.aB3dE6.tmp"), "mine");
    let gone = [
        old("photos/.8.png.aB3dE6.tmp", ""),
        old("melodies/.7.mp3.aB3dE6.tmp", ""),
        old("..restoring.json.aB3dE6.tmp", ""),
    ];
    let kept = old("melodies/notes.tmp", "mine");
    old(
        ".restoring.json",
        r#"{"staged": ".restore-aB3dE6", "old": ".restore-old-aB3dE6",
            "names": ["photos"], "staged_has": ["photos"]}"#,
    );
    let service = Service::start_with("127.0.0.1:0", data, &[]);
    service.listening();
    let photos = service.data.path().join("photos");
    let mut names: Vec<_> = std::fs::read_dir(&photos)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, [".holiday.png.aB3dE6.tmp", "7.png"]);
    for path in gone {
        assert!(!path.exists(), "{}", path.display());
    }
    assert!(kept.exists());
}
