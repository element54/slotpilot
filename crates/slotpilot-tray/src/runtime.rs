//! Runs the tray: feeds the state machine with clicks, what the service
//! says and the time, and carries out what it wants.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use slotpilot_control::lan::{self, Reach};
use slotpilot_control::place::base_url;
use slotpilot_control::{Command as Order, Event, Log};

use crate::autostart::{Autostart, AutostartError};
use crate::child::{Heard, Service};
use crate::desktop::{Desktop, Message, Question};
use crate::instance::{Waiting, Wish};
use crate::logs::{Logs, PerLog};
use crate::machine::{Effect, Input, Machine, Notice, Problem, Request, State};
use crate::menu::{self, Item, Menu, View};
use crate::probe;
use crate::text::Texts;

/// How often the network address and autostart are looked at again: both
/// change without the tray hearing of it.
const LOOK_AGAIN: Duration = Duration::from_secs(10);
/// How often the service is looked at, in case its end was not heard.
const LOOK_AT_CHILD: Duration = Duration::from_secs(2);
/// The same while it is ending.
const LOOK_AT_ENDING_CHILD: Duration = Duration::from_millis(20);
/// How long the desktop may take to offer a place for the icon; at login
/// the tray may start before the panel.
const ICON_GRACE: Duration = Duration::from_secs(15);

/// What the runtime hears.
#[derive(Debug)]
pub enum Msg {
    Clicked(Item),
    /// What the `n`th service started says.
    Heard(u64, Heard),
    Input(Input),
    /// Another start of the tray.
    Wished(Wish, Option<Waiting>),
    /// Whether the desktop has a place for the icon.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Icon(bool),
}

/// What does not change while the tray runs.
pub struct Config {
    /// Where the service is set to listen.
    pub listen: SocketAddr,
    pub data_dir: PathBuf,
    /// The service's program, if it was found.
    pub server: Option<PathBuf>,
    /// Further arguments for the service (tests keep it from opening a
    /// browser with `--no-browser`).
    pub args: Vec<String>,
    /// Further environment variables for the service.
    pub env: Vec<(String, String)>,
    pub texts: &'static Texts,
}

/// The folder of the log files, the tray's and the service's.
pub fn log_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

pub struct Runtime<D> {
    config: Config,
    desktop: D,
    autostart: Option<Autostart>,
    logs: Logs,
    machine: Machine,
    service: Option<Service>,
    /// How many services were started.
    started: u64,
    sender: Sender<Msg>,
    messages: Receiver<Msg>,
    /// Other starts that wait for the end.
    waiting: Vec<Waiting>,
    reach: Reach,
    /// Where the service started last said phones reach it, if it did.
    told_reach: Option<Reach>,
    autostart_on: bool,
    look_again_at: Instant,
    hidden_at: Option<Instant>,
    shown: Option<Menu>,
    over: bool,
}

/// Where phones reach the service: where its own service said they do
/// (the address administrators fixed, or the one it worked out), else
/// worked out here from where it listens with `work_out`: for a service of
/// another start, or should its own not have said it. `listen` is where the
/// service is set to listen.
fn phone_reach(
    told: Option<&Reach>,
    state: &State,
    listen: SocketAddr,
    work_out: impl FnOnce(SocketAddr) -> Reach,
) -> Reach {
    match (told, state) {
        (Some(told), State::Starting | State::Running { .. }) => told.clone(),
        (_, State::Running { address, .. }) => work_out(*address),
        _ => work_out(listen),
    }
}

impl<D: Desktop> Runtime<D> {
    /// `sender` sends to `messages`.
    pub fn new(
        config: Config,
        desktop: D,
        autostart: Option<Autostart>,
        sender: Sender<Msg>,
        messages: Receiver<Msg>,
    ) -> Runtime<D> {
        let now = Instant::now();
        let (machine, effects) = Machine::new(now);
        let mut runtime = Runtime {
            reach: Reach::NoNetwork,
            told_reach: None,
            logs: Logs::load(&config.data_dir),
            config,
            desktop,
            autostart,
            machine,
            service: None,
            started: 0,
            sender,
            messages,
            waiting: Vec::new(),
            autostart_on: false,
            look_again_at: now,
            hidden_at: None,
            shown: None,
            over: false,
        };
        runtime.carry_out(effects);
        runtime
    }

    /// Runs until the tray ends; its service has ended then.
    pub fn run(mut self) {
        while !self.over {
            self.look_around();
            self.show();
            match self.messages.recv_timeout(self.patience()) {
                Ok(message) => self.hear(message),
                Err(RecvTimeoutError::Timeout) => {}
                // Never: the runtime holds a sender itself.
                Err(RecvTimeoutError::Disconnected) => self.give(Input::MustQuit),
            }
            self.look_at_child();
            self.give(Input::Tick);
            if self.hidden_at.is_some_and(|at| at <= Instant::now()) {
                self.hidden_at = None;
                tracing::warn!("the desktop has no place for the tray icon");
                self.give(Input::Hidden(true));
            }
        }
        self.desktop.finish();
        tracing::info!("ended");
    }

    /// How long to wait for the next message.
    fn patience(&self) -> Duration {
        let now = Instant::now();
        let child = self.service.as_ref().map(|service| {
            now + if service.is_ending() {
                LOOK_AT_ENDING_CHILD
            } else {
                LOOK_AT_CHILD
            }
        });
        [self.machine.wake_at(), self.hidden_at, child]
            .into_iter()
            .flatten()
            .fold(self.look_again_at, Instant::min)
            .saturating_duration_since(now)
    }

    fn hear(&mut self, message: Msg) {
        match message {
            Msg::Clicked(item) => self.clicked(item),
            Msg::Heard(which, heard) if which == self.started => match heard {
                Heard::Event(Event::Log { log, on, error }) => self.told_of_log(log, on, error),
                Heard::Event(Event::DisplayAddress { reach }) => {
                    tracing::info!("the service: phones reach it at {reach:?}");
                    self.told_reach = Some(reach);
                    self.look_again_at = Instant::now();
                }
                Heard::Event(event) => {
                    tracing::info!("the service: {event:?}");
                    // Listening now: phones reach it there.
                    self.look_again_at = Instant::now();
                    self.give(Input::Service(event));
                }
                Heard::Silence => {
                    if let Some(service) = &mut self.service {
                        service.fell_silent();
                    }
                }
            },
            Msg::Heard(..) => {}
            Msg::Input(input) => {
                if let Input::Answered {
                    request: Request::Quit,
                    yes: false,
                } = input
                {
                    for waiting in self.waiting.drain(..) {
                        waiting.refuse();
                    }
                }
                self.give(input);
            }
            Msg::Wished(Wish::Open, _) => self.give(Input::Asked(Request::Open)),
            Msg::Wished(Wish::Quit, waiting) => {
                self.waiting.extend(waiting);
                self.give(Input::Asked(Request::Quit));
            }
            Msg::Icon(true) => {
                self.hidden_at = None;
                self.give(Input::Hidden(false));
            }
            Msg::Icon(false) => self.hidden_at = Some(Instant::now() + ICON_GRACE),
        }
    }

    fn clicked(&mut self, item: Item) {
        match item {
            Item::Status => {}
            Item::Open => self.give(Input::Asked(Request::Open)),
            Item::Lan => {
                if let Reach::At(address) = &self.reach {
                    // The page that sets up a display shows the QR code of
                    // its link, with the address it was opened at.
                    let url = format!("{address}/view");
                    self.desktop.open_url(url);
                }
            }
            Item::Logs => self.open_folder(log_dir(&self.config.data_dir)),
            Item::Data => self.open_folder(self.config.data_dir.clone()),
            Item::Log(log) => self.switch_log(log),
            Item::Autostart => self.switch_autostart(),
            Item::Restart => {
                let request = menu::restart_or_start(self.machine.state());
                self.give(Input::Asked(request));
            }
            Item::Quit => self.give(Input::Asked(Request::Quit)),
        }
    }

    fn open_folder(&mut self, folder: PathBuf) {
        if let Err(error) = std::fs::create_dir_all(&folder) {
            tracing::warn!("cannot create {}: {error}", folder.display());
        }
        self.desktop.open_folder(folder);
    }

    fn switch_autostart(&mut self) {
        let Some(autostart) = &self.autostart else {
            return;
        };
        if let Err(error) = autostart.set(!autostart.is_on()) {
            tracing::error!("cannot change autostart: {error:?}");
            let text = match error {
                AutostartError::MoveFirst => self.config.texts.autostart_moved_app.to_owned(),
                AutostartError::Failed(error) => error,
            };
            self.desktop.tell(Message {
                title: self.config.texts.autostart_failed.to_owned(),
                text,
            });
        }
        // The system's menu may have ticked the entry by itself: show it
        // again in any case.
        self.shown = None;
        self.look_again_at = Instant::now();
    }

    /// The other way than the entry shows it: at once if the service
    /// runs, else from its next start.
    fn switch_log(&mut self, log: Log) {
        let entry = self.logs.entry(log, self.machine.state());
        if entry.enabled {
            let on = !entry.on;
            tracing::info!("the log {log:?} is to be on: {on}");
            if let Err(error) = self.logs.choose(log, on) {
                tracing::error!("cannot keep the choice of logs: {error}");
                self.desktop.tell(Message {
                    title: self.config.texts.logs_not_kept.to_owned(),
                    text: error.to_string(),
                });
            }
            if let Some(service) = &mut self.service {
                service.send(Order::Log { log, on });
            }
        }
        // As with autostart; the service's answer shows it anew.
        self.shown = None;
    }

    fn told_of_log(&mut self, log: Log, on: bool, error: Option<String>) {
        tracing::info!("the service: the log {log:?} is on: {on}");
        self.logs.told(log, on);
        if let Some(error) = error {
            let texts = self.config.texts;
            let title = match log {
                Log::Server => texts.server_log_failed,
                Log::Controller => texts.controller_log_failed,
            };
            self.desktop.tell(Message {
                title: title.to_owned(),
                text: format!("{error}\n{}", texts.log_failed_hint),
            });
        }
    }

    fn give(&mut self, input: Input) {
        if self.over {
            return;
        }
        let before = self.machine.state().clone();
        let effects = self.machine.handle(input, Instant::now());
        if self.machine.state() != &before {
            tracing::info!("now {:?}", self.machine.state());
        }
        self.carry_out(effects);
    }

    fn carry_out(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Probe => {
                    let (listen, sender) = (self.config.listen, self.sender.clone());
                    std::thread::spawn(move || {
                        let found = probe::service_at(listen).is_some();
                        let _ = sender.send(Msg::Input(Input::Probed(found)));
                    });
                }
                Effect::Spawn => self.spawn(),
                Effect::Send(order) => {
                    if let Some(service) = &mut self.service {
                        service.send(order);
                    }
                }
                Effect::Kill => {
                    if let Some(service) = &mut self.service {
                        service.kill();
                    }
                }
                Effect::Confirm(request) => self.confirm(request),
                Effect::Declined(request) => {
                    // Another start that asked to quit is not kept waiting
                    // for a question it was not asked.
                    if request == Request::Quit {
                        for waiting in self.waiting.drain(..) {
                            waiting.refuse();
                        }
                    }
                }
                Effect::Notify(notice) => {
                    let message = self.message(notice);
                    self.desktop.tell(message);
                }
                Effect::OpenRaceControl => {
                    // Where it really listens, e.g. at a port the system
                    // chose.
                    let address = match self.machine.state() {
                        State::Running { address, .. } => *address,
                        _ => self.config.listen,
                    };
                    self.desktop.open_url(format!("{}/", base_url(address)));
                }
                Effect::Exit => self.over = true,
            }
        }
    }

    fn spawn(&mut self) {
        let Some(program) = &self.config.server else {
            return self.give(Input::SpawnFailed(Problem::ServerMissing));
        };
        self.started += 1;
        self.logs.forget_told();
        self.told_reach = None;
        let (which, sender) = (self.started, self.sender.clone());
        let service = Service::start(
            program,
            &log_dir(&self.config.data_dir),
            self.logs.chosen(),
            &self.config.args,
            &self.config.env,
            move |heard| {
                let _ = sender.send(Msg::Heard(which, heard));
            },
        );
        match service {
            Ok(service) => self.service = Some(service),
            Err(error) => {
                let message = format!("{}: {error}", program.display());
                tracing::error!("cannot start the service: {message}");
                self.give(Input::SpawnFailed(Problem::CannotStart(message)));
            }
        }
    }

    fn look_at_child(&mut self) {
        // What it said before its end comes first.
        while let Ok(message) = self.messages.try_recv() {
            self.hear(message);
        }
        if let Some(service) = &mut self.service
            && let Some(code) = service.ended(Instant::now())
        {
            tracing::info!("the service ended with {code:?}");
            self.service = None;
            self.give(Input::Exited(code));
        }
    }

    fn confirm(&mut self, request: Request) {
        let texts = self.config.texts;
        let (title, yes) = match request {
            Request::Restart => (texts.confirm_restart, texts.restart),
            _ => (texts.confirm_quit, texts.quit),
        };
        let question = Question {
            title: title.to_owned(),
            text: texts.confirm_busy.to_owned(),
            yes: yes.to_owned(),
            no: texts.cancel.to_owned(),
        };
        let sender = self.sender.clone();
        let answer = move |yes| {
            let _ = sender.send(Msg::Input(Input::Answered { request, yes }));
        };
        self.desktop.ask(question, Box::new(answer));
    }

    fn message(&self, notice: Notice) -> Message {
        let texts = self.config.texts;
        let (title, text) = match notice {
            Notice::Hidden => (texts.hidden.to_owned(), texts.hidden_hint.to_owned()),
            Notice::Restarted => (texts.crashed.to_owned(), texts.crashed_restarted.to_owned()),
            Notice::StoppedUncleanly(why) => (
                texts.stopped_uncleanly.to_owned(),
                format!("{why}\n{}", texts.see_logs),
            ),
            Notice::Problem(problem) => {
                let title = menu::problem_text(&problem, self.config.listen, texts);
                let text = match problem {
                    Problem::AddressInUse => texts.address_in_use_hint.to_owned(),
                    Problem::ServerMissing => texts.server_missing_hint.to_owned(),
                    Problem::CannotStart(why) | Problem::Crashed(why) => {
                        format!("{why}\n{}", texts.see_logs)
                    }
                };
                (title, text)
            }
        };
        Message { title, text }
    }

    /// Looks again at what changes unheard, when it is time.
    fn look_around(&mut self) {
        let now = Instant::now();
        if self.look_again_at > now {
            return;
        }
        self.look_again_at = now + LOOK_AGAIN;
        self.reach = phone_reach(
            self.told_reach.as_ref(),
            self.machine.state(),
            self.config.listen,
            lan::reach,
        );
        self.autostart_on = self.autostart.as_ref().is_some_and(Autostart::is_on);
    }

    fn show(&mut self) {
        let menu = menu::menu(
            &View {
                state: self.machine.state(),
                listen: self.config.listen,
                reach: &self.reach,
                logs: PerLog {
                    server: self.logs.entry(Log::Server, self.machine.state()),
                    controller: self.logs.entry(Log::Controller, self.machine.state()),
                },
                autostart: self.autostart.is_some().then_some(self.autostart_on),
            },
            self.config.texts,
        );
        if self.shown.as_ref() != Some(&menu) {
            self.desktop.show(menu.clone());
            self.shown = Some(menu);
        }
    }
}

#[cfg(test)]
mod tests {
    //! The tray with the real service, where it was built (as with
    //! `cargo test --workspace`), on a free port with a data folder of its
    //! own, and a desktop that only notes what it is told.

    use std::sync::mpsc::channel;

    use super::*;
    use crate::text::ENGLISH;

    #[derive(Debug)]
    enum Seen {
        Status(String),
        /// The entries of the logs, enabled and checked.
        Logs([(bool, bool); 2]),
        /// The entry with the address for phones.
        Lan(String),
        Asked(Question, Answer),
        Told(Message),
        Url(String),
    }

    struct Answer(Box<dyn FnOnce(bool) + Send>);

    impl std::fmt::Debug for Answer {
        fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("Answer")
        }
    }

    struct Notes(Sender<Seen>);

    impl Desktop for Notes {
        fn show(&mut self, menu: Menu) {
            let status = menu.groups[0][0].label.clone();
            let _ = self.0.send(Seen::Status(status));
            let logs = [Log::Server, Log::Controller].map(|log| {
                let entry = menu.entries().find(|entry| entry.item == Item::Log(log));
                let entry = entry.expect("an entry for each log");
                (entry.enabled, entry.checked == Some(true))
            });
            let _ = self.0.send(Seen::Logs(logs));
            let lan = menu.entries().find(|entry| entry.item == Item::Lan);
            let _ = self
                .0
                .send(Seen::Lan(lan.expect("an entry for phones").label.clone()));
        }
        fn ask(&mut self, question: Question, answer: Box<dyn FnOnce(bool) + Send>) {
            let _ = self.0.send(Seen::Asked(question, Answer(answer)));
        }
        fn tell(&mut self, message: Message) {
            let _ = self.0.send(Seen::Told(message));
        }
        fn open_url(&mut self, url: String) {
            let _ = self.0.send(Seen::Url(url));
        }
        fn open_folder(&mut self, _: PathBuf) {}
    }

    struct Tray {
        sender: Sender<Msg>,
        seen: Receiver<Seen>,
        thread: std::thread::JoinHandle<()>,
        data: tempfile::TempDir,
    }

    impl Tray {
        fn start(server: Option<PathBuf>, listen: &str) -> Tray {
            Tray::start_in(tempfile::tempdir().unwrap(), server, listen)
        }

        fn start_in(data: tempfile::TempDir, server: Option<PathBuf>, listen: &str) -> Tray {
            let config = Config {
                listen: listen.parse().unwrap(),
                data_dir: data.path().to_owned(),
                server,
                args: vec!["--no-browser".into()],
                env: vec![
                    ("SLOTPILOT_ADDR".into(), listen.into()),
                    (
                        "SLOTPILOT_DATA_DIR".into(),
                        data.path().display().to_string(),
                    ),
                ],
                texts: &ENGLISH,
            };
            let (relay, messages) = channel();
            let (notes, seen) = channel();
            // The service says at its start that no run is under way, at any
            // moment after the test may have said that one is: left out.
            // Everything goes this way, so it stays in order.
            let (sender, said) = channel();
            let own = sender.clone();
            std::thread::spawn(move || {
                for message in said {
                    let idle = matches!(
                        message,
                        Msg::Heard(_, Heard::Event(Event::Busy { busy: false }))
                    );
                    if !idle && relay.send(message).is_err() {
                        break;
                    }
                }
            });
            let thread = std::thread::spawn(move || {
                Runtime::new(config, Notes(notes), None, own, messages).run();
            });
            Tray {
                sender,
                seen,
                thread,
                data,
            }
        }

        /// The next thing seen that `wanted` takes.
        fn see<T>(&self, wanted: impl Fn(Seen) -> Option<T>) -> T {
            loop {
                let seen = self
                    .seen
                    .recv_timeout(Duration::from_secs(30))
                    .expect("more to see");
                if let Some(seen) = wanted(seen) {
                    return seen;
                }
            }
        }

        /// Waits until the entry for phones says `wanted`.
        fn lan(&self, wanted: &str) {
            self.see(|seen| matches!(seen, Seen::Lan(lan) if lan == wanted).then_some(()));
        }

        fn status(&self, wanted: &str) {
            self.see(|seen| matches!(seen, Seen::Status(status) if status == wanted).then_some(()));
        }

        /// Waits until the entries of the logs look like this.
        fn logs(&self, wanted: [(bool, bool); 2]) {
            self.see(|seen| matches!(seen, Seen::Logs(logs) if logs == wanted).then_some(()));
        }

        /// The files of the service's logs, by the beginning of their
        /// names.
        fn files(&self, name: &str) -> Vec<PathBuf> {
            files_in(&log_dir(self.data.path()), name)
        }

        /// Ends it; its data folder.
        fn quit(self) -> tempfile::TempDir {
            self.sender.send(Msg::Input(Input::MustQuit)).unwrap();
            self.thread.join().unwrap();
            self.data
        }

        fn url(&self) -> String {
            self.see(|seen| match seen {
                Seen::Url(url) => Some(url),
                _ => None,
            })
        }

        fn told(&self) -> Message {
            self.see(|seen| match seen {
                Seen::Told(message) => Some(message),
                _ => None,
            })
        }

        fn click(&self, item: Item) {
            self.sender.send(Msg::Clicked(item)).unwrap();
        }
    }

    fn files_in(folder: &Path, name: &str) -> Vec<PathBuf> {
        std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let file = path.file_name().unwrap().to_string_lossy();
                file.starts_with(name)
            })
            .collect()
    }

    /// The service's program, if it was built. Test programs are some
    /// folders below it.
    fn server() -> Option<PathBuf> {
        let exe = std::env::current_exe().unwrap();
        let found = exe
            .ancestors()
            .skip(1)
            .take(6)
            .find_map(|folder: &Path| crate::child::find_server(Some(folder), None));
        if found.is_none() {
            eprintln!("skipped: slotpilot-server is not built");
        }
        found
    }

    #[test]
    fn it_runs_restarts_and_ends_the_service() {
        let Some(server) = server() else { return };
        let tray = Tray::start(Some(server), "127.0.0.1:0");
        tray.status(ENGLISH.running);
        tray.click(Item::Open);
        let first = tray.url();
        assert!(first.starts_with("http://127.0.0.1:"), "{first}");
        tray.click(Item::Restart);
        tray.status(ENGLISH.restarting);
        tray.status(ENGLISH.running);
        tray.click(Item::Quit);
        tray.thread.join().unwrap();
        let port = first.trim_end_matches('/').rsplit(':').next().unwrap();
        assert!(std::net::TcpStream::connect(format!("127.0.0.1:{port}")).is_err());
    }

    #[test]
    fn phones_get_the_address_the_service_tells() {
        let Some(server) = server() else { return };
        let tray = Tray::start(Some(server), "127.0.0.1:0");
        tray.status(ENGLISH.running);
        tray.lan(ENGLISH.lan_local_only);
        // As the service says when administrators fix an address.
        let fixed = Reach::At("http://slotpilot.local:8080".into());
        let event = Event::DisplayAddress { reach: fixed };
        tray.sender
            .send(Msg::Heard(1, Heard::Event(event)))
            .unwrap();
        tray.lan(
            &ENGLISH
                .lan
                .replace("{address}", "http://slotpilot.local:8080"),
        );
        tray.click(Item::Lan);
        assert_eq!(tray.url(), "http://slotpilot.local:8080/view");
        tray.quit();
    }

    #[test]
    fn without_word_from_its_service_it_works_the_address_out_itself() {
        let running: State = State::Running {
            address: "0.0.0.0:8080".parse().unwrap(),
            busy: false,
        };
        let listen: SocketAddr = "0.0.0.0:9000".parse().unwrap();
        let fixed = Reach::At("http://slotpilot.local:8080".into());
        let own = |at: SocketAddr| Reach::At(format!("http://192.168.1.20:{}", at.port()));
        // Its service said nothing.
        assert_eq!(
            phone_reach(None, &running, listen, own),
            Reach::At("http://192.168.1.20:8080".into())
        );
        assert_eq!(phone_reach(Some(&fixed), &running, listen, own), fixed);
        assert_eq!(
            phone_reach(Some(&fixed), &State::Starting, listen, own),
            fixed
        );
        // Another start's service, or none: what this tray works out.
        for state in [State::External, State::Stopped] {
            assert_eq!(
                phone_reach(Some(&fixed), &state, listen, own),
                Reach::At("http://192.168.1.20:9000".into()),
                "{state:?}"
            );
        }
    }

    #[test]
    fn it_switches_the_logs_while_the_service_runs_and_keeps_the_choice() {
        let Some(server) = server() else { return };
        let tray = Tray::start(Some(server.clone()), "127.0.0.1:0");
        tray.status(ENGLISH.running);
        tray.logs([(true, true), (true, false)]);
        assert_eq!(tray.files("slotpilot.").len(), 1);
        assert_eq!(tray.files("controller-").len(), 0);

        tray.click(Item::Log(Log::Controller));
        tray.logs([(true, true), (true, true)]);
        assert_eq!(tray.files("controller-").len(), 1);
        tray.click(Item::Log(Log::Server));
        tray.logs([(true, false), (true, true)]);

        // The next tray and its service go on like that.
        let data = tray.quit();
        for file in files_in(&log_dir(data.path()), "slotpilot.") {
            std::fs::remove_file(file).unwrap();
        }
        let tray = Tray::start_in(data, Some(server), "127.0.0.1:0");
        tray.status(ENGLISH.running);
        tray.logs([(true, false), (true, true)]);
        assert_eq!(tray.files("slotpilot.").len(), 0);
        assert_eq!(tray.files("controller-").len(), 2);
        tray.quit();
    }

    #[test]
    fn it_says_when_a_log_cannot_be_written() {
        let Some(server) = server() else { return };
        let data = tempfile::tempdir().unwrap();
        // No folder can be made there.
        std::fs::write(log_dir(data.path()), "").unwrap();
        let tray = Tray::start_in(data, Some(server), "127.0.0.1:0");
        assert_eq!(tray.told().title, ENGLISH.server_log_failed);
        tray.status(ENGLISH.running);
        tray.logs([(true, false), (true, false)]);
        tray.click(Item::Log(Log::Controller));
        assert_eq!(tray.told().title, ENGLISH.controller_log_failed);
        // It still shows as off, so a click tries again.
        std::fs::remove_file(log_dir(tray.data.path())).unwrap();
        tray.click(Item::Log(Log::Controller));
        tray.logs([(true, false), (true, true)]);
        tray.quit();
    }

    #[test]
    fn without_a_service_the_choice_is_for_the_next_start() {
        let tray = Tray::start(None, "127.0.0.1:0");
        assert_eq!(tray.told().title, ENGLISH.server_missing);
        tray.click(Item::Log(Log::Controller));
        tray.logs([(true, true), (true, true)]);
        tray.click(Item::Log(Log::Controller));
        tray.logs([(true, true), (true, false)]);
        tray.click(Item::Log(Log::Server));
        tray.logs([(true, false), (true, false)]);
        let data = tray.quit();
        assert!(!Logs::load(data.path()).chosen().server);
    }

    #[test]
    fn during_a_run_it_asks_before_it_quits() {
        let Some(server) = server() else { return };
        let tray = Tray::start(Some(server), "127.0.0.1:0");
        tray.status(ENGLISH.running);
        // The service says so itself in its own tests.
        tray.sender
            .send(Msg::Heard(1, Heard::Event(Event::Busy { busy: true })))
            .unwrap();
        tray.status(ENGLISH.running_busy);
        let asked = |tray: &Tray| {
            tray.see(|seen| match seen {
                Seen::Asked(question, answer) => Some((question, answer)),
                _ => None,
            })
        };
        tray.click(Item::Quit);
        let (question, answer) = asked(&tray);
        assert_eq!(question.title, ENGLISH.confirm_quit);
        (answer.0)(false);
        tray.click(Item::Open);
        tray.url();
        tray.click(Item::Quit);
        (asked(&tray).1.0)(true);
        tray.thread.join().unwrap();
    }

    #[test]
    fn it_says_when_the_address_is_taken() {
        let Some(server) = server() else { return };
        let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = other.local_addr().unwrap();
        // Says nothing that a SlotPilot would.
        std::thread::spawn(move || for _ in other.incoming().flatten() {});
        let tray = Tray::start(Some(server), &addr.to_string());
        let message = tray.told();
        assert!(message.title.contains(&addr.to_string()), "{message:?}");
        tray.click(Item::Quit);
        tray.thread.join().unwrap();
    }

    #[test]
    fn without_the_server_it_says_so_and_can_be_ended() {
        let tray = Tray::start(None, "127.0.0.1:0");
        assert_eq!(tray.told().title, ENGLISH.server_missing);
        tray.sender.send(Msg::Input(Input::MustQuit)).unwrap();
        tray.thread.join().unwrap();
    }
}
