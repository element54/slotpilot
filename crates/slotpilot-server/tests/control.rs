//! The service as a program that starts it sees it: commands over its
//! standard input, events on its standard output, and how it ends.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use slotpilot_control::{Command as Order, Event, FailureReason};

/// Generous, for a busy machine.
const WAIT: Duration = Duration::from_secs(30);

struct Service {
    child: Child,
    stdin: Option<ChildStdin>,
    events: Receiver<Event>,
    _data: tempfile::TempDir,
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
        let mut child = Command::new(env!("CARGO_BIN_EXE_slotpilot-server"))
            .args([slotpilot_control::CONTROL_FLAG, "--no-browser"])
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
            _data: data,
        }
    }

    fn event(&self) -> Event {
        self.events.recv_timeout(WAIT).expect("an event")
    }

    /// The address it listens on, once it does.
    fn listening(&self) -> SocketAddr {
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

#[test]
fn it_tells_when_it_listens_and_stops_when_told() {
    let mut service = Service::start("127.0.0.1:0");
    assert_ne!(service.listening().port(), 0);
    assert_eq!(service.event(), Event::Busy { busy: false });
    service.order(Order::Stop);
    assert_eq!(service.event(), Event::Stopping);
    assert_eq!(service.ended().code(), Some(0));
}

#[test]
fn a_restart_is_left_to_the_supervisor() {
    let mut service = Service::start("127.0.0.1:0");
    service.listening();
    service.order(Order::Restart);
    assert_eq!(
        service.ended().code(),
        Some(slotpilot_control::EXIT_RESTART)
    );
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

    let post = |path: &str, cookie: &str, body: &str| {
        ureq::post(format!("{base}{path}"))
            .header("content-type", "application/json")
            .header("cookie", cookie)
            .send(body)
            .unwrap()
    };
    let login = post(
        "/api/setup",
        "",
        r#"{"name": "Anna", "password": "anna-password"}"#,
    );
    let cookie = login.headers()["set-cookie"].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap().to_owned();
    let command = |body: &str| post("/api/commands", &cookie, body);

    command(r#"{"type": "select_kind", "kind": "practice"}"#);
    // The simulator may still be connecting.
    let until = Instant::now() + WAIT;
    while ureq::post(format!("{base}/api/commands"))
        .header("content-type", "application/json")
        .header("cookie", &cookie)
        .send(r#"{"type": "start"}"#)
        .is_err()
    {
        assert!(Instant::now() < until, "practice does not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(service.event(), Event::Busy { busy: true });
    command(r#"{"type": "discard"}"#);
    assert_eq!(service.event(), Event::Busy { busy: false });

    service.order(Order::Stop);
    assert_eq!(service.ended().code(), Some(0));
}
