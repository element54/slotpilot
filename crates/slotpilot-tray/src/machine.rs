//! What the tray does when: a state machine without I/O. The runtime
//! (`runtime.rs`) feeds it what happens and carries out the [`Effect`]s.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use slotpilot_control::{Command, EXIT_RESTART, Event, FailureReason};

/// How long the service may take to end before it is killed: longer than it
/// gives itself, so that it switches relays and pins off first.
pub const KILL_AFTER: Duration = Duration::from_secs(20);

/// How often it is looked whether a service runs that the tray did not
/// start, while its own does not.
const PROBE_EVERY: Duration = Duration::from_secs(5);

/// A service that crashed is started again unless it already crashed within
/// this time before.
const CRASH_PAUSE: Duration = Duration::from_secs(10 * 60);

/// Why there is no service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Another program listens on the address.
    AddressInUse,
    /// There is no `slotpilot-server` to start.
    ServerMissing,
    /// It could not be started, or ended before it listened; with what is
    /// known about it.
    CannotStart(String),
    /// It ended on its own while it ran.
    Crashed(String),
}

/// What happens once the service has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    /// What its exit code says: a stop asked for elsewhere (the service
    /// page, a signal), or a service too old to say a restart.
    AsItSays,
    Restart,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Looking whether a service runs already; `problem` if its own just
    /// failed for a reason another service may explain.
    Checking {
        problem: Option<Problem>,
    },
    /// A service runs that the tray did not start.
    External,
    Starting,
    Running {
        address: SocketAddr,
        busy: bool,
    },
    Stopping {
        then: Then,
        kill_at: Option<Instant>,
    },
    Stopped,
    Failed(Problem),
}

/// What the user wants, from the menu or another start of the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Show race control in the browser, starting the service if needed.
    Open,
    Start,
    Restart,
    Quit,
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Whether a service answers at the address, asked by [`Effect::Probe`].
    Probed(bool),
    /// [`Effect::Spawn`] failed.
    SpawnFailed(Problem),
    Service(Event),
    /// The service ended, with its exit code if it has one.
    Exited(Option<i32>),
    Asked(Request),
    /// The answer to [`Effect::Confirm`].
    Answered {
        request: Request,
        yes: bool,
    },
    /// The system wants the tray to end (a signal, a logout): no questions.
    MustQuit,
    /// Whether the desktop has no place for the tray icon.
    Hidden(bool),
    /// Time passed.
    Tick,
}

/// What the user is told besides the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Problem(Problem),
    /// It crashed and was started again.
    Restarted,
    /// It said it stops but did not end cleanly (hung and was killed, or
    /// failed on its way out); with what is known about it. It stays
    /// stopped.
    StoppedUncleanly(String),
    /// There is no place for the tray icon.
    Hidden,
}

/// What is to be done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Look whether a service answers, then [`Input::Probed`].
    Probe,
    /// Start the service.
    Spawn,
    Send(Command),
    Kill,
    /// Ask whether a run may be interrupted, then [`Input::Answered`].
    Confirm(Request),
    /// The request is not asked, since another question is open: nothing
    /// is done for it.
    Declined(Request),
    Notify(Notice),
    OpenRaceControl,
    /// End the tray; its service has ended.
    Exit,
}

#[derive(Debug)]
pub struct Machine {
    state: State,
    /// What the service said about why it ends.
    failure: Option<(FailureReason, String)>,
    /// The question open; another is not asked meanwhile.
    asking: Option<Request>,
    /// Race control opens as soon as the service listens.
    open_when_ready: bool,
    /// The desktop has no place for the tray icon.
    hidden: bool,
    last_crash: Option<Instant>,
    probe_at: Instant,
}

impl Machine {
    /// Starts by looking for a service that runs already.
    pub fn new(now: Instant) -> (Machine, Vec<Effect>) {
        let machine = Machine {
            state: State::Checking { problem: None },
            failure: None,
            asking: None,
            open_when_ready: false,
            hidden: false,
            last_crash: None,
            probe_at: now,
        };
        (machine, vec![Effect::Probe])
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// When the next [`Input::Tick`] has something to do, if ever.
    pub fn wake_at(&self) -> Option<Instant> {
        match &self.state {
            State::Stopping { kill_at, .. } => *kill_at,
            State::External | State::Stopped | State::Failed(_) => Some(self.probe_at),
            _ => None,
        }
    }

    pub fn handle(&mut self, input: Input, now: Instant) -> Vec<Effect> {
        let mut effects = match input {
            Input::Probed(found) => self.probed(found, now),
            Input::SpawnFailed(problem) => self.fail(problem, now),
            Input::Service(event) => self.service(event, now),
            Input::Exited(code) => self.exited(code, now),
            Input::Asked(request) => self.asked(request, now),
            Input::Answered { request, yes } => {
                self.asking = None;
                if yes {
                    self.carry_out(request, now)
                } else {
                    Vec::new()
                }
            }
            Input::MustQuit => self.carry_out(Request::Quit, now),
            Input::Hidden(hidden) => {
                let told = hidden
                    && !self.hidden
                    && matches!(
                        self.state,
                        State::Running { .. } | State::Starting | State::Checking { .. }
                    );
                self.hidden = hidden;
                if told {
                    vec![Effect::Notify(Notice::Hidden)]
                } else {
                    Vec::new()
                }
            }
            Input::Tick => self.tick(now),
        };
        // Without an icon and a service of its own nobody could ever use or
        // end the tray: starting it again begins afresh.
        if self.hidden
            && matches!(
                self.state,
                State::Stopped | State::Failed(_) | State::External
            )
            && !effects.contains(&Effect::Exit)
        {
            effects.push(Effect::Exit);
        }
        effects
    }

    fn probed(&mut self, found: bool, now: Instant) -> Vec<Effect> {
        match std::mem::replace(&mut self.state, State::Stopped) {
            State::Checking { problem } => {
                if found {
                    self.become_external(now)
                } else if let Some(problem) = problem {
                    self.fail(problem, now)
                } else {
                    self.start()
                }
            }
            State::External if !found => {
                self.probe_at = now + PROBE_EVERY;
                Vec::new()
            }
            State::Stopped | State::Failed(_) if found => self.become_external(now),
            other => {
                self.state = other;
                Vec::new()
            }
        }
    }

    fn become_external(&mut self, now: Instant) -> Vec<Effect> {
        self.state = State::External;
        self.probe_at = now + PROBE_EVERY;
        self.opening()
    }

    /// Opens race control if that was asked for before it was possible.
    fn opening(&mut self) -> Vec<Effect> {
        if std::mem::take(&mut self.open_when_ready) {
            vec![Effect::OpenRaceControl]
        } else {
            Vec::new()
        }
    }

    fn start(&mut self) -> Vec<Effect> {
        self.failure = None;
        self.state = State::Starting;
        vec![Effect::Spawn]
    }

    fn fail(&mut self, problem: Problem, now: Instant) -> Vec<Effect> {
        if let State::Stopping {
            then: Then::Quit, ..
        } = self.state
        {
            return vec![Effect::Exit];
        }
        self.open_when_ready = false;
        self.state = State::Failed(problem.clone());
        self.probe_at = now + PROBE_EVERY;
        vec![Effect::Notify(Notice::Problem(problem))]
    }

    fn service(&mut self, event: Event, now: Instant) -> Vec<Effect> {
        match (event, &mut self.state) {
            (Event::Listening { address, .. }, State::Starting) => {
                self.state = State::Running {
                    address,
                    busy: false,
                };
                self.opening()
            }
            (Event::Busy { busy }, State::Running { busy: was, .. }) => {
                *was = busy;
                Vec::new()
            }
            (Event::Stopping { restart }, State::Starting | State::Running { .. }) => {
                // Also a service that stops by itself may hang on its way;
                // one that restarts comes up again even then.
                self.state = State::Stopping {
                    then: if restart {
                        Then::Restart
                    } else {
                        Then::AsItSays
                    },
                    kill_at: Some(now + KILL_AFTER),
                };
                // Its own time limit, which makes the outputs safe before
                // the kill, begins only once told so: the same again
                // changes nothing else, as its first request counts.
                vec![Effect::Send(if restart {
                    Command::Restart
                } else {
                    Command::Stop
                })]
            }
            (Event::Failed { reason, message }, _) => {
                self.failure = Some((reason, message));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn exited(&mut self, code: Option<i32>, now: Instant) -> Vec<Effect> {
        let was_starting = self.state == State::Starting;
        let said_it_stops = matches!(
            self.state,
            State::Stopping {
                then: Then::AsItSays,
                ..
            }
        );
        match self.state {
            State::Stopping {
                then: Then::Quit, ..
            } => return vec![Effect::Exit],
            State::Stopping {
                then: Then::Restart,
                ..
            } => return self.start(),
            _ => {}
        }
        match code {
            Some(EXIT_RESTART) => return self.start(),
            Some(0) => {
                self.state = State::Stopped;
                self.probe_at = now + PROBE_EVERY;
                return Vec::new();
            }
            _ => {}
        }
        let ended = match code {
            Some(code) => format!("slotpilot-server: exit code {code}"),
            None => "slotpilot-server: killed".to_owned(),
        };
        let (reason, message) = self.failure.take().unwrap_or((FailureReason::Other, ended));
        if said_it_stops {
            // Asked to stop (or a service too old to tell a restart
            // apart): no crash, and not started against that wish.
            self.state = State::Stopped;
            self.probe_at = now + PROBE_EVERY;
            return vec![Effect::Notify(Notice::StoppedUncleanly(message))];
        }
        if was_starting {
            let problem = match reason {
                FailureReason::AddressInUse => Problem::AddressInUse,
                FailureReason::Other => Problem::CannotStart(message),
            };
            if problem == Problem::AddressInUse {
                // Perhaps by a service that did not answer yet before.
                self.state = State::Checking {
                    problem: Some(problem),
                };
                return vec![Effect::Probe];
            }
            return self.fail(problem, now);
        }
        let again = self
            .last_crash
            .is_none_or(|last| now.duration_since(last) >= CRASH_PAUSE);
        self.last_crash = Some(now);
        if again {
            let mut effects = vec![Effect::Notify(Notice::Restarted)];
            effects.extend(self.start());
            effects
        } else {
            self.fail(Problem::Crashed(message), now)
        }
    }

    /// Does what was asked, after a question while a run would be
    /// interrupted.
    fn asked(&mut self, request: Request, now: Instant) -> Vec<Effect> {
        let interrupts = matches!(request, Request::Restart | Request::Quit)
            && matches!(self.state, State::Running { busy: true, .. });
        if !interrupts {
            return self.carry_out(request, now);
        }
        match self.asking {
            Some(open) if open == request => Vec::new(),
            Some(_) => vec![Effect::Declined(request)],
            None => {
                self.asking = Some(request);
                vec![Effect::Confirm(request)]
            }
        }
    }

    fn carry_out(&mut self, request: Request, now: Instant) -> Vec<Effect> {
        match (request, &mut self.state) {
            (Request::Open, State::Running { .. } | State::External) => {
                vec![Effect::OpenRaceControl]
            }
            (Request::Open, State::Stopped | State::Failed(_)) => {
                self.open_when_ready = true;
                self.check()
            }
            (Request::Open, _) => {
                self.open_when_ready = true;
                Vec::new()
            }
            (Request::Start, State::Stopped | State::Failed(_)) => self.check(),
            (Request::Restart, State::Running { .. }) => {
                self.state = State::Stopping {
                    then: Then::Restart,
                    kill_at: Some(now + KILL_AFTER),
                };
                vec![Effect::Send(Command::Restart)]
            }
            (
                Request::Quit,
                State::Checking { .. } | State::External | State::Stopped | State::Failed(_),
            ) => vec![Effect::Exit],
            (Request::Quit, State::Starting | State::Running { .. }) => {
                self.state = State::Stopping {
                    then: Then::Quit,
                    kill_at: Some(now + KILL_AFTER),
                };
                vec![Effect::Send(Command::Stop)]
            }
            (Request::Quit, State::Stopping { then, kill_at }) => {
                *then = Then::Quit;
                kill_at.get_or_insert(now + KILL_AFTER);
                // Told already if the tray asked for the end, but it does
                // no harm; also begins the service's own time limit.
                vec![Effect::Send(Command::Stop)]
            }
            (Request::Start | Request::Restart, _) => Vec::new(),
        }
    }

    fn check(&mut self) -> Vec<Effect> {
        self.state = State::Checking { problem: None };
        vec![Effect::Probe]
    }

    fn tick(&mut self, now: Instant) -> Vec<Effect> {
        if let State::Stopping { kill_at, .. } = &mut self.state
            && kill_at.is_some_and(|at| at <= now)
        {
            *kill_at = None;
            return vec![Effect::Kill];
        }
        if matches!(
            self.state,
            State::External | State::Stopped | State::Failed(_)
        ) && self.probe_at <= now
        {
            self.probe_at = now + PROBE_EVERY;
            return vec![Effect::Probe];
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        machine: Machine,
        now: Instant,
    }

    impl Fixture {
        /// Just started, nothing answered yet.
        fn new() -> Fixture {
            let now = Instant::now();
            let (machine, effects) = Machine::new(now);
            assert_eq!(effects, [Effect::Probe]);
            Fixture { machine, now }
        }

        fn running() -> Fixture {
            let mut f = Fixture::new();
            assert_eq!(f.give(Input::Probed(false)), [Effect::Spawn]);
            assert_eq!(f.give(listening()), []);
            assert_eq!(f.give(busy(false)), []);
            f
        }

        fn give(&mut self, input: Input) -> Vec<Effect> {
            self.machine.handle(input, self.now)
        }

        fn ask(&mut self, request: Request) -> Vec<Effect> {
            self.give(Input::Asked(request))
        }

        fn after(&mut self, seconds: u64) -> Vec<Effect> {
            self.now += Duration::from_secs(seconds);
            self.give(Input::Tick)
        }
    }

    fn listening() -> Input {
        Input::Service(Event::Listening {
            address: "0.0.0.0:8080".parse().unwrap(),
            version: "0.1.0".into(),
        })
    }

    fn stopping(restart: bool) -> Input {
        Input::Service(Event::Stopping { restart })
    }

    fn busy(busy: bool) -> Input {
        Input::Service(Event::Busy { busy })
    }

    fn failed(reason: FailureReason) -> Input {
        Input::Service(Event::Failed {
            reason,
            message: "why".into(),
        })
    }

    #[test]
    fn it_starts_the_service_if_none_runs() {
        let f = Fixture::running();
        assert!(matches!(
            f.machine.state(),
            State::Running { busy: false, .. }
        ));
    }

    #[test]
    fn a_service_of_someone_else_is_left_alone() {
        let mut f = Fixture::new();
        assert_eq!(f.give(Input::Probed(true)), []);
        assert_eq!(f.machine.state(), &State::External);
        assert_eq!(f.ask(Request::Open), [Effect::OpenRaceControl]);
        assert_eq!(f.ask(Request::Restart), []);
        assert_eq!(f.ask(Request::Start), []);
        assert_eq!(f.ask(Request::Quit), [Effect::Exit]);
    }

    #[test]
    fn it_notices_when_the_other_service_ends_and_comes_back() {
        let mut f = Fixture::new();
        f.give(Input::Probed(true));
        assert_eq!(f.after(4), []);
        assert_eq!(f.after(1), [Effect::Probe]);
        assert_eq!(f.give(Input::Probed(false)), []);
        assert_eq!(f.machine.state(), &State::Stopped);
        assert_eq!(f.after(5), [Effect::Probe]);
        f.give(Input::Probed(true));
        assert_eq!(f.machine.state(), &State::External);
    }

    #[test]
    fn outside_a_run_quit_and_restart_act_at_once() {
        let mut f = Fixture::running();
        assert_eq!(f.ask(Request::Restart), [Effect::Send(Command::Restart)]);
        assert_eq!(f.give(stopping(true)), []);
        assert_eq!(f.give(Input::Exited(Some(75))), [Effect::Spawn]);
        f.give(listening());
        assert_eq!(f.ask(Request::Quit), [Effect::Send(Command::Stop)]);
        assert_eq!(f.give(Input::Exited(Some(0))), [Effect::Exit]);
    }

    #[test]
    fn during_a_run_they_ask_first() {
        for (request, command) in [
            (Request::Restart, Command::Restart),
            (Request::Quit, Command::Stop),
        ] {
            let mut f = Fixture::running();
            f.give(busy(true));
            assert_eq!(f.ask(request), [Effect::Confirm(request)]);
            // One question at a time.
            assert_eq!(f.ask(request), []);
            let no = Input::Answered {
                request,
                yes: false,
            };
            assert_eq!(f.give(no), []);
            assert!(matches!(f.machine.state(), State::Running { .. }));
            assert_eq!(f.ask(request), [Effect::Confirm(request)]);
            let yes = Input::Answered { request, yes: true };
            assert_eq!(f.give(yes), [Effect::Send(command)]);
        }
    }

    #[test]
    fn a_wish_while_another_question_is_open_is_declined() {
        let mut f = Fixture::running();
        f.give(busy(true));
        assert_eq!(
            f.ask(Request::Restart),
            [Effect::Confirm(Request::Restart)]
        );
        // Not asked: whoever wished it hears so at once.
        assert_eq!(f.ask(Request::Quit), [Effect::Declined(Request::Quit)]);
        let no = Input::Answered {
            request: Request::Restart,
            yes: false,
        };
        assert_eq!(f.give(no), []);
        // The same question again joins the one open.
        assert_eq!(f.ask(Request::Quit), [Effect::Confirm(Request::Quit)]);
        assert_eq!(f.ask(Request::Quit), []);
    }

    #[test]
    fn the_system_is_not_kept_waiting_by_a_question() {
        let mut f = Fixture::running();
        f.give(busy(true));
        assert_eq!(f.give(Input::MustQuit), [Effect::Send(Command::Stop)]);
        assert_eq!(f.give(Input::Exited(Some(0))), [Effect::Exit]);
    }

    #[test]
    fn a_service_that_does_not_end_is_killed() {
        let mut f = Fixture::running();
        f.ask(Request::Quit);
        assert_eq!(f.machine.wake_at(), Some(f.now + KILL_AFTER));
        assert_eq!(f.after(19), []);
        assert_eq!(f.after(1), [Effect::Kill]);
        assert_eq!(f.after(1), []);
        assert_eq!(f.give(Input::Exited(None)), [Effect::Exit]);
    }

    #[test]
    fn a_service_that_says_it_stops_and_hangs_is_killed() {
        let mut f = Fixture::running();
        // Told to stop too, so that its own time limit begins, which makes
        // the outputs safe before the tray kills it.
        assert_eq!(f.give(stopping(false)), [Effect::Send(Command::Stop)]);
        assert_eq!(f.machine.wake_at(), Some(f.now + KILL_AFTER));
        assert_eq!(f.after(19), []);
        assert_eq!(f.after(1), [Effect::Kill]);
        assert_eq!(f.machine.wake_at(), None);
        // It said it stops: stopped, not started again, but told.
        let why = "slotpilot-server: killed".to_owned();
        assert_eq!(
            f.give(Input::Exited(None)),
            [Effect::Notify(Notice::StoppedUncleanly(why))]
        );
        assert_eq!(f.machine.state(), &State::Stopped);
        assert_eq!(f.ask(Request::Start), [Effect::Probe]);
    }

    #[test]
    fn a_restart_from_the_service_page_that_hangs_comes_up_again() {
        let mut f = Fixture::running();
        assert_eq!(f.give(stopping(true)), [Effect::Send(Command::Restart)]);
        assert_eq!(f.machine.wake_at(), Some(f.now + KILL_AFTER));
        assert_eq!(f.after(20), [Effect::Kill]);
        assert_eq!(f.give(Input::Exited(None)), [Effect::Spawn]);
        assert_eq!(f.machine.state(), &State::Starting);
    }

    #[test]
    fn a_restart_that_fails_on_its_way_out_comes_up_again() {
        let mut f = Fixture::running();
        f.give(stopping(true));
        f.give(failed(FailureReason::Other));
        assert_eq!(f.give(Input::Exited(Some(1))), [Effect::Spawn]);
        // No crash: the next one is still started again.
        f.give(listening());
        assert_eq!(
            f.give(Input::Exited(Some(101))),
            [Effect::Notify(Notice::Restarted), Effect::Spawn]
        );
    }

    #[test]
    fn quit_during_a_restart_from_the_service_page_quits() {
        let mut f = Fixture::running();
        f.give(stopping(true));
        assert_eq!(f.ask(Request::Quit), [Effect::Send(Command::Stop)]);
        assert_eq!(f.after(20), [Effect::Kill]);
        assert_eq!(f.give(Input::Exited(None)), [Effect::Exit]);
    }

    #[test]
    fn a_service_that_says_it_stops_and_then_fails_stays_stopped() {
        let mut f = Fixture::running();
        f.give(stopping(false));
        f.give(failed(FailureReason::Other));
        assert_eq!(
            f.give(Input::Exited(Some(1))),
            [Effect::Notify(Notice::StoppedUncleanly("why".into()))]
        );
        assert_eq!(f.machine.state(), &State::Stopped);
        // Its crash does not count against the next one.
        f.ask(Request::Start);
        f.give(Input::Probed(false));
        f.give(listening());
        assert_eq!(
            f.give(Input::Exited(Some(101))),
            [Effect::Notify(Notice::Restarted), Effect::Spawn]
        );
    }

    #[test]
    fn quit_during_a_restart_quits() {
        let mut f = Fixture::running();
        f.ask(Request::Restart);
        f.ask(Request::Quit);
        assert_eq!(f.give(Input::Exited(Some(75))), [Effect::Exit]);
    }

    #[test]
    fn the_service_page_restarts_and_stops_it() {
        let mut f = Fixture::running();
        f.give(stopping(true));
        assert_eq!(f.give(Input::Exited(Some(75))), [Effect::Spawn]);
        f.give(listening());
        // A service too old to say a restart: its exit code does.
        f.give(stopping(false));
        assert_eq!(f.give(Input::Exited(Some(75))), [Effect::Spawn]);
        f.give(listening());
        f.give(stopping(false));
        assert_eq!(f.give(Input::Exited(Some(0))), []);
        assert_eq!(f.machine.state(), &State::Stopped);
        // The menu starts it again, unless another runs by now.
        assert_eq!(f.ask(Request::Start), [Effect::Probe]);
        assert_eq!(f.give(Input::Probed(false)), [Effect::Spawn]);
    }

    #[test]
    fn a_crash_restarts_it_once_then_it_stays_down() {
        let mut f = Fixture::running();
        assert_eq!(
            f.give(Input::Exited(Some(101))),
            [Effect::Notify(Notice::Restarted), Effect::Spawn]
        );
        f.give(listening());
        let problem = Problem::Crashed("slotpilot-server: killed".into());
        assert_eq!(
            f.give(Input::Exited(None)),
            [Effect::Notify(Notice::Problem(problem.clone()))]
        );
        assert_eq!(f.machine.state(), &State::Failed(problem));
        f.ask(Request::Start);
        f.give(Input::Probed(false));
        f.give(listening());
        // Long after the last crash it gets another chance.
        f.after(601);
        assert_eq!(
            f.give(Input::Exited(None)),
            [Effect::Notify(Notice::Restarted), Effect::Spawn]
        );
    }

    #[test]
    fn a_service_that_does_not_start_is_not_tried_again() {
        let mut f = Fixture::new();
        f.give(Input::Probed(false));
        f.give(failed(FailureReason::Other));
        let problem = Problem::CannotStart("why".into());
        assert_eq!(
            f.give(Input::Exited(Some(1))),
            [Effect::Notify(Notice::Problem(problem))]
        );
    }

    #[test]
    fn a_taken_address_may_be_another_service() {
        let mut f = Fixture::new();
        f.give(Input::Probed(false));
        f.give(failed(FailureReason::AddressInUse));
        assert_eq!(f.give(Input::Exited(Some(1))), [Effect::Probe]);
        assert_eq!(
            f.give(Input::Probed(false)),
            [Effect::Notify(Notice::Problem(Problem::AddressInUse))]
        );
        f.ask(Request::Start);
        f.give(Input::Probed(false));
        f.give(failed(FailureReason::AddressInUse));
        f.give(Input::Exited(Some(1)));
        assert_eq!(f.give(Input::Probed(true)), []);
        assert_eq!(f.machine.state(), &State::External);
    }

    #[test]
    fn a_missing_server_is_a_problem() {
        let mut f = Fixture::new();
        f.give(Input::Probed(false));
        let missing = Input::SpawnFailed(Problem::ServerMissing);
        assert_eq!(
            f.give(missing),
            [Effect::Notify(Notice::Problem(Problem::ServerMissing))]
        );
        assert_eq!(f.ask(Request::Quit), [Effect::Exit]);
    }

    #[test]
    fn another_start_opens_race_control() {
        let mut f = Fixture::new();
        assert_eq!(f.ask(Request::Open), []);
        f.give(Input::Probed(false));
        assert_eq!(f.give(listening()), [Effect::OpenRaceControl]);
        assert_eq!(f.ask(Request::Open), [Effect::OpenRaceControl]);
        // Also after the service was stopped.
        f.give(Input::Exited(Some(0)));
        assert_eq!(f.ask(Request::Open), [Effect::Probe]);
        f.give(Input::Probed(false));
        assert_eq!(f.give(listening()), [Effect::OpenRaceControl]);
    }

    #[test]
    fn without_an_icon_it_says_so_and_ends_with_the_service() {
        let mut f = Fixture::running();
        assert_eq!(
            f.give(Input::Hidden(true)),
            [Effect::Notify(Notice::Hidden)]
        );
        assert_eq!(f.give(Input::Hidden(true)), []);
        f.give(stopping(false));
        assert_eq!(f.give(Input::Exited(Some(0))), [Effect::Exit]);

        // An icon that came back: the menu can start the service again.
        let mut f = Fixture::running();
        f.give(Input::Hidden(true));
        f.give(Input::Hidden(false));
        assert_eq!(f.give(Input::Exited(Some(0))), []);

        let mut f = Fixture::new();
        f.give(Input::Probed(true));
        assert_eq!(f.give(Input::Hidden(true)), [Effect::Exit]);
    }
}
