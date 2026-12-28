//! SlotPilot's side of the conversation with the box, without I/O: a
//! [`Host`] is given what was read and the time, and says what to send and
//! what happened.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slotpilot_cc_wiring::clock::ControllerClock;
use slotpilot_cc_wiring::tracker::{Sample, Tracker};
use slotpilot_cc_wiring::{
    ConfigError, InputEvent, Inputs, Level, Output, RefuelInputs, WiringConfig,
};
use slotpilot_core::{LockExt, Timestamp};

use crate::clock::{BoxClock, Jump};
use crate::codec::{Command, MAX_PINS, Message, Parser, encode};
use crate::connection::NAME;
use crate::outputs::{Outputs, RelayVariant, StartLight, Wanted};

/// How many different messages are logged as unknown before the rest is
/// left to the log of the raw bytes.
const MAX_LOGGED: usize = 64;

/// How the conversation is timed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// How long the box may take to answer on opening.
    pub answer: Duration,
    /// The time between two requests.
    pub ask: Duration,
    /// How long it may say nothing before the connection counts as lost.
    pub silence: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            answer: Duration::from_secs(2),
            ask: Duration::from_secs(1),
            silence: Duration::from_secs(3),
        }
    }
}

/// What is known of the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BoxInfo {
    /// At most [`MAX_PINS`], as the relays.
    pub inputs: Option<u8>,
    pub relays: Option<u8>,
    /// Its chaos button; not evaluated.
    pub chaos: u8,
    /// Its bridge feeds the track, so the relays cannot stop the cars.
    pub bridged: bool,
}

/// Something to tell that is no input change.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Notice {
    /// A message SlotPilot does not know, unabridged. A very long one
    /// comes in several pieces.
    Unknown(Vec<u8>),
    /// A command was refused; these are the last ones sent.
    Refused(Vec<u8>),
    /// Its chaos button changed; not evaluated.
    Chaos { from: u8, to: u8 },
    /// Its bridge was switched on or off.
    Bridged(bool),
}

/// What came of the bytes read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    Input(InputEvent),
    Notice(Notice),
}

/// What the wiring asks for that the box cannot do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsupported {
    /// A refuel sensor on this lane (from 0).
    RefuelSensor(usize),
    /// A chaos, start or ready button.
    Button,
    /// A start light's lamp on a relay: the box has connectors of its own
    /// for a start light ([`StartLight`]).
    Lamp,
}

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unsupported::RefuelSensor(lane) => write!(
                f,
                "the box cannot tell how long the car of lane {} stands on its refuel sensor",
                lane + 1
            ),
            Unsupported::Button => write!(f, "the box cannot read buttons on its inputs"),
            Unsupported::Lamp => write!(f, "the box's relays switch no start light lamps"),
        }
    }
}

/// `config` for the box: the levels have no meaning here and are all made
/// high. Fails if it asks for what no box can do; its pins are checked by
/// [`check`].
pub fn wiring(mut config: WiringConfig) -> Result<WiringConfig, Unsupported> {
    for (index, lane) in config.lanes.iter_mut().enumerate() {
        let refuel = match &mut lane.refuel {
            Some(RefuelInputs::Sensor(_)) => return Err(Unsupported::RefuelSensor(index)),
            Some(RefuelInputs::Zone { entry, exit }) => [Some(entry), Some(exit)],
            None => [None, None],
        };
        let trap = match &mut lane.speed_trap {
            Some(trap) => [Some(&mut trap.entry), Some(&mut trap.exit)],
            None => [None, None],
        };
        let inputs = lane
            .sensor
            .iter_mut()
            .chain(lane.timing_points.iter_mut().flatten())
            .chain(refuel.into_iter().flatten())
            .chain(trap.into_iter().flatten());
        for input in inputs {
            input.active = Level::High;
        }
        lane.power = lane.power.map(|relay| Output {
            on: Level::High,
            ..relay
        });
    }
    if !(config.chaos_buttons.is_empty()
        && config.start_buttons.is_empty()
        && config.ready_buttons.is_empty())
    {
        return Err(Unsupported::Button);
    }
    if !config.start_lights.is_empty() || config.led_light.is_some() {
        return Err(Unsupported::Lamp);
    }
    Ok(config)
}

/// Checks the pins of `config` against what the box has; what is not known
/// counts as the most a box can have.
pub fn check(config: &WiringConfig, info: &BoxInfo) -> Result<(), ConfigError> {
    config.validate(
        info.inputs.unwrap_or(MAX_PINS),
        info.relays.unwrap_or(MAX_PINS),
    )
}

/// Where opening stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// Not everything is known yet.
    Waiting,
    /// The box is there, with what is known of it.
    Answered(BoxInfo),
    /// Nothing that a box would say came in time.
    NoAnswer,
}

/// The conversation with one box.
#[derive(Debug)]
pub struct Host {
    timing: Timing,
    began: Instant,
    parser: Parser,
    clock: Arc<Mutex<BoxClock>>,
    tracker: Tracker,
    /// Set once the box is open: nothing is switched and no pass counts
    /// before.
    outputs: Option<Outputs>,
    info: BoxInfo,
    status_known: bool,
    /// When the last known message came, if one did.
    heard: Option<Instant>,
    /// When the next request is due.
    ask_at: Instant,
    /// How many requests went out since the last known message.
    unanswered: u32,
    /// The messages logged as unknown.
    logged: BTreeSet<Vec<u8>>,
    /// The last commands sent, for the notice of a refusal.
    sent: Vec<u8>,
}

impl Host {
    /// A conversation that begins at `at`, for a track wired as `config`
    /// ([`wiring`]).
    pub fn new(config: &WiringConfig, timing: Timing, at: Instant) -> Host {
        let mut tracker = Tracker::new(config, ControllerClock::new(Duration::from_millis(1)));
        // The first sample only sets the state.
        tracker.sample(&idle(Timestamp::from_millis(0)));
        Host {
            timing,
            began: at,
            parser: Parser::new(),
            clock: Arc::new(Mutex::new(BoxClock::new(at))),
            tracker,
            outputs: None,
            info: BoxInfo::default(),
            status_known: false,
            heard: None,
            ask_at: at,
            unanswered: 0,
            logged: BTreeSet::new(),
            sent: Vec::new(),
        }
    }

    /// The clock of the connection, shared with whoever asks for the time.
    pub fn clock(&self) -> Arc<Mutex<BoxClock>> {
        self.clock.clone()
    }

    /// What is known of the box so far.
    pub fn info(&self) -> BoxInfo {
        self.info
    }

    /// The relays on as sent: relay `n` is bit `n - 1`.
    pub fn relays_on(&self) -> u16 {
        self.outputs.as_ref().map_or(0, Outputs::relays_on)
    }

    /// Where opening stands at `at`.
    pub fn opening(&self, at: Instant) -> Opening {
        let told = self.info.inputs.is_some() && self.info.relays.is_some();
        if told {
            return Opening::Answered(self.info);
        }
        if at.saturating_duration_since(self.began) < self.timing.answer {
            return Opening::Waiting;
        }
        match self.heard {
            Some(_) => Opening::Answered(self.info),
            None => Opening::NoAnswer,
        }
    }

    /// The box is open: from now on its outputs are switched, all relays
    /// off at first, and its passes count.
    pub fn opened(&mut self, relays: RelayVariant, start_light: StartLight) {
        let count = self.info.relays.unwrap_or(MAX_PINS);
        self.outputs = Some(Outputs::new(relays, start_light, count));
    }

    /// What to send at `at`, in one write, for the outputs to be as
    /// `wanted`, with the request that is due; empty for nothing. Each
    /// request begins a round of the outputs ([`Outputs::next_round`]).
    pub fn to_send(&mut self, wanted: Wanted, at: Instant) -> Vec<u8> {
        let ask = at >= self.ask_at;
        let mut commands = Vec::new();
        if let Some(outputs) = &mut self.outputs {
            if ask {
                outputs.next_round();
            }
            commands = outputs.update(wanted);
        }
        if ask {
            commands.push(Command::Info);
            self.ask_at = at + self.timing.ask;
            self.unanswered = self.unanswered.saturating_add(1);
            // Keeps the tracker's clock near enough to tell its wraps.
            let now = self.clock.lock_or_recover().now(at);
            self.tracker.sample(&idle(now));
        }
        let bytes = encode(&commands);
        if !bytes.is_empty() {
            self.sent.clone_from(&bytes);
        }
        bytes
    }

    /// How many requests were left unanswered, once nothing known came for
    /// too long at `at`. A single one may just have gone out, after this
    /// computer stood still for a while.
    pub fn lost(&self, at: Instant) -> Option<u32> {
        let since = self.heard.unwrap_or(self.began);
        let silent = at.saturating_duration_since(since) >= self.timing.silence;
        (silent && self.unanswered > 1).then_some(self.unanswered)
    }

    /// Takes in `bytes` read at `at`.
    pub fn receive(&mut self, bytes: &[u8], at: Instant) -> Vec<Report> {
        let mut reports = Vec::new();
        for message in self.parser.push(bytes) {
            if !matches!(message, Message::Unknown(_)) {
                self.heard = Some(at);
                self.unanswered = 0;
            }
            self.take(message, at, &mut reports);
        }
        reports
    }

    fn take(&mut self, message: Message, at: Instant, reports: &mut Vec<Report>) {
        match message {
            Message::Ok => {}
            Message::Inputs(count) => self.info.inputs = Some(count.min(MAX_PINS)),
            Message::Status(status) => {
                self.info.relays = Some(status.relays.min(MAX_PINS));
                self.chaos(status.chaos, reports);
                self.bridge(status.bridge != 0, reports);
                self.status_known = true;
            }
            Message::Alive { at: raw } => {
                self.stamp(raw, at);
            }
            Message::Pass { input, at: raw } => {
                let time = self.stamp(raw, at);
                if self.outputs.is_some() {
                    self.pass(input, time, at, reports);
                } else {
                    tracing::debug!("{NAME}: a pass on input {input} before it was open");
                }
            }
            Message::Refused => {
                if let Some(outputs) = &mut self.outputs {
                    outputs.refused();
                }
                if self.first(b"ERR") {
                    tracing::warn!(
                        "{NAME}: it refused a command, the last ones sent were \"{}\"",
                        self.sent.escape_ascii()
                    );
                }
                reports.push(Report::Notice(Notice::Refused(self.sent.clone())));
            }
            Message::Unknown(text) => {
                if self.first(&text) {
                    tracing::warn!("{NAME}: unknown message \"{}\"", text.escape_ascii());
                }
                reports.push(Report::Notice(Notice::Unknown(text)));
            }
        }
    }

    /// Whether `text` is to be logged: once each, and only so many, as
    /// noise is always new.
    fn first(&mut self, text: &[u8]) -> bool {
        if self.logged.len() >= MAX_LOGGED || self.logged.contains(text) {
            return false;
        }
        self.logged.insert(text.to_vec());
        if self.logged.len() == MAX_LOGGED {
            tracing::warn!("{NAME}: many unknown messages, no more of them are logged");
        }
        true
    }

    fn chaos(&mut self, chaos: u8, reports: &mut Vec<Report>) {
        let from = std::mem::replace(&mut self.info.chaos, chaos);
        if !self.status_known || from == chaos {
            return;
        }
        tracing::info!(
            "{NAME}: what it says of its chaos button changed from {from} to {chaos}; \
             SlotPilot does not evaluate it"
        );
        reports.push(Report::Notice(Notice::Chaos { from, to: chaos }));
    }

    fn bridge(&mut self, bridged: bool, reports: &mut Vec<Report>) {
        if std::mem::replace(&mut self.info.bridged, bridged) == bridged {
            return;
        }
        if bridged {
            tracing::warn!("{NAME}: its bridge is on, the track power cannot be switched off");
        } else {
            tracing::info!("{NAME}: its bridge is off, the relays switch the track power");
        }
        reports.push(Report::Notice(Notice::Bridged(bridged)));
    }

    /// The time of the stamp `raw`, which came at `at`.
    fn stamp(&mut self, raw: u32, at: Instant) -> Timestamp {
        let (time, jump) = self.clock.lock_or_recover().stamp(raw, at);
        match jump {
            Jump::None => {}
            Jump::Ahead => tracing::warn!("{NAME}: its clock jumped ahead to {raw} ms"),
            Jump::Back => {
                tracing::warn!("{NAME}: its clock went back to {raw} ms, it may have restarted");
                if let Some(outputs) = &mut self.outputs {
                    outputs.forget();
                }
            }
        }
        time
    }

    /// A car passed `input` at `time`: for the tracker the sensor is active
    /// and free again at once.
    fn pass(&mut self, input: u8, time: Timestamp, at: Instant, reports: &mut Vec<Report>) {
        let now = self.clock.lock_or_recover().now(at);
        for inputs in [1 << (input - 1), 0] {
            let events = self.tracker.sample(&Sample {
                polled_at: ticks(now),
                happened_at: ticks(time),
                inputs,
                event: true,
                lost: 0,
            });
            reports.extend(events.into_iter().map(Report::Input));
        }
    }
}

/// `time` as the tracker's clock counts, which extends it again past its
/// wraps.
fn ticks(time: Timestamp) -> u32 {
    time.as_millis() as u32
}

/// No sensor active at `now`, nothing happened.
fn idle(now: Timestamp) -> Sample {
    const NONE: Inputs = 0;
    Sample {
        polled_at: ticks(now),
        happened_at: ticks(now),
        inputs: NONE,
        event: false,
        lost: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slotpilot_cc::{Lights, TrackEvent};
    use slotpilot_cc_wiring::{
        ChaosButton, Input, LaneConfig, SpeedTrapInputs, StartLightOutputs, track_event,
    };

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn input(number: u8) -> Input {
        Input {
            number,
            active: Level::Low,
        }
    }

    fn relay(number: u8, on: Level) -> Option<Output> {
        Some(Output { number, on })
    }

    /// One lane on input and relay 1 with a timing point (2), a speed trap
    /// (3, 4) and a refuel zone (5, 6); another on input and relay 8.
    fn config() -> WiringConfig {
        let mut first = LaneConfig::new(input(1), relay(1, Level::Low));
        first.timing_points = vec![Some(input(2))];
        first.speed_trap = Some(SpeedTrapInputs {
            entry: input(3),
            exit: input(4),
        });
        first.refuel = Some(RefuelInputs::Zone {
            entry: input(5),
            exit: input(6),
        });
        WiringConfig::new(vec![
            first,
            LaneConfig::new(input(8), relay(8, Level::High)),
        ])
    }

    const ANSWER: &[u8] = b"IN=8;BR=8C0X0;OK;";

    /// A conversation with an open box and when it began.
    fn open() -> (Host, Instant, WiringConfig) {
        let origin = Instant::now();
        let config = wiring(config()).unwrap();
        let mut host = Host::new(&config, Timing::default(), origin);
        assert_eq!(host.to_send(Wanted::default(), origin), b"GI;");
        assert_eq!(host.receive(ANSWER, origin), vec![]);
        assert!(matches!(host.opening(origin), Opening::Answered(_)));
        host.opened(RelayVariant::Standard, StartLight::None);
        host.to_send(Wanted::default(), origin);
        (host, origin, config)
    }

    fn track_events(reports: Vec<Report>, config: &WiringConfig) -> Vec<TrackEvent> {
        reports
            .into_iter()
            .filter_map(|report| match report {
                Report::Input(event) => track_event(event, config),
                Report::Notice(_) => None,
            })
            .collect()
    }

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    #[test]
    fn opening_waits_until_the_box_said_what_it_has() {
        let origin = Instant::now();
        let mut host = Host::new(&WiringConfig::new(vec![]), Timing::default(), origin);
        assert_eq!(host.opening(origin), Opening::Waiting);
        host.receive(b"IN=6;", origin);
        assert_eq!(host.opening(origin), Opening::Waiting);
        host.receive(b"BR=4C0X2;", origin);
        assert_eq!(
            host.opening(origin),
            Opening::Answered(BoxInfo {
                inputs: Some(6),
                relays: Some(4),
                chaos: 0,
                bridged: true,
            })
        );
    }

    #[test]
    fn opening_gives_up_after_its_time() {
        let origin = Instant::now();
        let mut host = Host::new(&WiringConfig::new(vec![]), Timing::default(), origin);
        assert_eq!(host.to_send(Wanted::default(), origin), b"GI;");
        assert_eq!(host.to_send(Wanted::default(), origin + ms(999)), b"");
        assert_eq!(host.to_send(Wanted::default(), origin + ms(1_000)), b"GI;");
        // Noise is no answer.
        host.receive(b"\xff\x13;", origin + ms(1_500));
        assert_eq!(host.opening(origin + ms(1_999)), Opening::Waiting);
        assert_eq!(host.opening(origin + ms(2_000)), Opening::NoAnswer);
        // What a box has may stay unknown.
        host.receive(b"H:00000001;", origin + ms(1_500));
        assert_eq!(host.opening(origin + ms(1_999)), Opening::Waiting);
        assert_eq!(
            host.opening(origin + ms(2_000)),
            Opening::Answered(BoxInfo::default())
        );
    }

    #[test]
    fn nothing_is_switched_and_no_pass_counts_before_it_is_open() {
        let origin = Instant::now();
        let config = wiring(config()).unwrap();
        let mut host = Host::new(&config, Timing::default(), origin);
        let all = Wanted {
            relays: 0xFF,
            lights: Some(Lights::f1(3, false, false)),
        };
        assert_eq!(host.to_send(all, origin), b"GI;");
        assert_eq!(host.receive(b"S100000100;", origin), vec![]);
        host.receive(ANSWER, origin);
        host.opened(RelayVariant::Classic, StartLight::None);
        assert_eq!(host.to_send(Wanted::default(), origin), b"B0;");
        assert_eq!(host.relays_on(), 0);
    }

    #[test]
    fn the_box_is_asked_once_a_second() {
        let (mut host, origin, _) = open();
        let none = Wanted::default();
        assert_eq!(host.to_send(none, origin + ms(999)), b"");
        assert_eq!(host.to_send(none, origin + ms(1_000)), b"GI;");
        assert_eq!(host.to_send(none, origin + ms(1_500)), b"");
        // After a while without, not all at once.
        assert_eq!(host.to_send(none, origin + ms(9_000)), b"GI;");
        assert_eq!(host.to_send(none, origin + ms(9_500)), b"");
        assert_eq!(host.to_send(none, origin + ms(10_000)), b"GI;");
    }

    #[test]
    fn silence_ends_the_connection() {
        let (mut host, origin, _) = open();
        for second in 1..=3 {
            assert_eq!(host.lost(origin + ms(second * 1_000 - 1)), None);
            host.to_send(Wanted::default(), origin + ms(second * 1_000));
        }
        assert_eq!(host.lost(origin + ms(2_999)), None);
        assert_eq!(host.lost(origin + ms(3_000)), Some(3));
        // Noise does not count, any known message does.
        host.receive(b"\xff;", origin + ms(3_000));
        assert_eq!(host.lost(origin + ms(3_000)), Some(3));
        host.receive(b"H00000100;", origin + ms(3_000));
        assert_eq!(host.lost(origin + ms(5_999)), None);
    }

    #[test]
    fn a_computer_that_stood_still_gives_the_box_time_to_answer() {
        let (mut host, origin, _) = open();
        assert_eq!(host.lost(origin + ms(60_000)), None);
        host.to_send(Wanted::default(), origin + ms(60_000));
        assert_eq!(host.lost(origin + ms(60_001)), None);
        host.receive(ANSWER, origin + ms(60_020));
        assert_eq!(host.lost(origin + ms(60_020)), None);
    }

    #[test]
    fn each_input_reports_what_it_is_wired_for() {
        let (mut host, origin, config) = open();
        // The stamp 0x10000 comes one second into the connection.
        let mut pass = |input: u8, after: u32| {
            let message = format!("S{input}{:08X};", 0x1_0000 + after);
            let arrived = origin + ms(1_000 + u64::from(after));
            track_events(host.receive(message.as_bytes(), arrived), &config)
        };
        assert_eq!(
            pass(1, 0),
            [
                TrackEvent::Pass {
                    lane: 0,
                    at: at(1_000)
                },
                TrackEvent::Leave {
                    lane: 0,
                    at: at(1_000)
                }
            ]
        );
        assert_eq!(
            pass(2, 300),
            [TrackEvent::Sector {
                lane: 0,
                sector: 1,
                at: at(1_300)
            }]
        );
        assert_eq!(pass(3, 400), []);
        assert_eq!(
            pass(4, 450),
            [TrackEvent::SpeedTrap {
                lane: 0,
                entered: at(1_400),
                at: at(1_450)
            }]
        );
        assert_eq!(
            pass(5, 500),
            [TrackEvent::RefuelEnter {
                lane: 0,
                at: at(1_500)
            }]
        );
        assert_eq!(
            pass(6, 2_500),
            [TrackEvent::RefuelExit {
                lane: 0,
                at: at(3_500)
            }]
        );
        // Not wired.
        assert_eq!(pass(7, 2_600), []);
        assert_eq!(
            pass(8, 2_700),
            [
                TrackEvent::Pass {
                    lane: 1,
                    at: at(3_700)
                },
                TrackEvent::Leave {
                    lane: 1,
                    at: at(3_700)
                }
            ]
        );
    }

    #[test]
    fn a_sensor_with_several_roles_reports_each() {
        let mut config = config();
        // Start/finish of lane 1 ends its refuel zone and is lane 2's too.
        config.lanes[0].refuel = Some(RefuelInputs::Zone {
            entry: input(5),
            exit: input(1),
        });
        config.lanes[1].sensor = Some(input(1));
        let config = wiring(config).unwrap();
        let origin = Instant::now();
        let mut host = Host::new(&config, Timing::default(), origin);
        host.receive(ANSWER, origin);
        host.opened(RelayVariant::Standard, StartLight::None);
        let events = track_events(host.receive(b"S5000003E8;", origin + ms(1_000)), &config);
        assert!(matches!(
            events[..],
            [TrackEvent::RefuelEnter { lane: 0, .. }]
        ));
        let events = track_events(host.receive(b"S100000BB8;", origin + ms(3_000)), &config);
        assert!(
            matches!(
                events[..],
                [
                    TrackEvent::RefuelExit { lane: 0, .. },
                    TrackEvent::Pass { lane: 0, .. },
                    TrackEvent::Pass { lane: 1, .. },
                    TrackEvent::Leave { lane: 0, .. },
                    TrackEvent::Leave { lane: 1, .. },
                ]
            ),
            "{events:?}"
        );
    }

    #[test]
    fn the_same_sensor_reports_every_pass() {
        let (mut host, origin, config) = open();
        let events = track_events(
            host.receive(b"S100000100;S100000105;", origin + ms(100)),
            &config,
        );
        assert_eq!(
            events,
            [100, 100, 105, 105]
                .iter()
                .enumerate()
                .map(|(index, &millis)| {
                    let (lane, at) = (0, at(millis));
                    if index % 2 == 0 {
                        TrackEvent::Pass { lane, at }
                    } else {
                        TrackEvent::Leave { lane, at }
                    }
                })
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn laps_go_on_across_a_wrap_of_the_boxs_clock() {
        let (mut host, origin, config) = open();
        host.receive(b"H:FFFFFC18;", origin + ms(1_000));
        let events = track_events(host.receive(b"S1000003E8;", origin + ms(3_000)), &config);
        assert_eq!(events[0].at(), at(3_000));
    }

    #[test]
    fn times_go_on_past_the_trackers_own_wrap() {
        let (mut host, origin, config) = open();
        // Sixty days, with a call a day as a stand-in for the many between.
        let day = 86_400_000;
        for days in 1..=60 {
            host.to_send(Wanted::default(), origin + ms(days * day));
        }
        let events = track_events(
            host.receive(b"S100000001;", origin + ms(60 * day + 5)),
            &config,
        );
        assert_eq!(events[0].at(), at(60 * day + 5));
    }

    #[test]
    fn a_box_that_restarted_is_told_its_outputs_again() {
        let (mut host, origin, config) = open();
        let on = Wanted {
            relays: 0b1000_0001,
            lights: None,
        };
        assert_eq!(host.to_send(on, origin), b"B11;B81;");
        host.receive(b"H:000F4240;", origin + ms(100));
        assert_eq!(host.to_send(on, origin + ms(200)), b"");
        let events = track_events(host.receive(b"S100000200;", origin + ms(900)), &config);
        assert_eq!(events[0].at(), at(900));
        assert_eq!(
            host.to_send(on, origin + ms(901)),
            b"B20;B30;B40;B50;B60;B70;B11;B81;"
        );
    }

    #[test]
    fn a_relay_the_box_would_not_switch_off_is_told_again() {
        let (mut host, origin, _) = open();
        let relays = |relays| Wanted {
            relays,
            lights: None,
        };
        host.to_send(relays(1), origin + ms(100));
        host.receive(b"OK;", origin + ms(110));
        assert_eq!(host.to_send(relays(0), origin + ms(200)), b"B10;");
        host.receive(b"ERR;", origin + ms(210));
        // Again and again, but not at once.
        assert_eq!(host.to_send(relays(0), origin + ms(220)), b"");
        let again = b"B10;B20;B30;B40;B50;B60;B70;B80;GI;";
        for second in 1..=3 {
            let at = origin + ms(second * 1_000);
            assert_eq!(host.to_send(relays(0), at), again);
            host.receive(b"ERR;", at + ms(10));
            assert_eq!(host.to_send(relays(0), at + ms(20)), b"");
        }
        assert_eq!(host.to_send(relays(0), origin + ms(4_000)), again);
        host.receive(ANSWER, origin + ms(4_010));
        assert_eq!(host.to_send(relays(0), origin + ms(5_000)), b"GI;");
    }

    #[test]
    fn a_refusal_that_comes_after_the_next_request_counts_too() {
        let (mut host, origin, _) = open();
        let on = Wanted {
            relays: 1,
            lights: None,
        };
        assert_eq!(host.to_send(on, origin + ms(999)), b"B11;");
        assert_eq!(host.to_send(on, origin + ms(1_000)), b"GI;");
        host.receive(b"ERR;", origin + ms(1_005));
        assert_eq!(
            host.to_send(on, origin + ms(2_000)),
            b"B20;B30;B40;B50;B60;B70;B80;B11;GI;"
        );
    }

    #[test]
    fn what_the_box_says_of_itself_is_reported_when_it_changes() {
        let (mut host, origin, _) = open();
        let mut said = |text: &[u8]| host.receive(text, origin);
        assert_eq!(said(b"BR=8C0X0;"), []);
        assert_eq!(
            said(b"BR=8C1X0;"),
            [Report::Notice(Notice::Chaos { from: 0, to: 1 })]
        );
        assert_eq!(said(b"BR=8C1X0;"), []);
        assert_eq!(said(b"BR=8C1X3;"), [Report::Notice(Notice::Bridged(true))]);
        assert_eq!(said(b"BR=8C1X1;"), []);
        assert_eq!(said(b"BR=8C1X0;"), [Report::Notice(Notice::Bridged(false))]);
        // The relays were switched off last.
        let sent = b"B10;B20;B30;B40;B50;B60;B70;B80;".to_vec();
        assert_eq!(said(b"ERR;"), [Report::Notice(Notice::Refused(sent))]);
        // Unknown ones each time, though logged once.
        for _ in 0..2 {
            assert_eq!(
                said(b"what?;ever;"),
                [
                    Report::Notice(Notice::Unknown(b"what?".to_vec())),
                    Report::Notice(Notice::Unknown(b"ever".to_vec())),
                ]
            );
        }
    }

    #[test]
    fn noise_does_not_fill_the_log() {
        let (mut host, origin, _) = open();
        for n in 0..10 * MAX_LOGGED {
            host.receive(format!("noise {n};").as_bytes(), origin);
        }
        assert_eq!(host.logged.len(), MAX_LOGGED);
    }

    #[test]
    fn a_wiring_the_box_cannot_do_is_refused() {
        assert_eq!(wiring(config()).err(), None);
        let mut refuel = config();
        refuel.lanes[1].refuel = Some(RefuelInputs::Sensor(input(7)));
        assert_eq!(wiring(refuel).err(), Some(Unsupported::RefuelSensor(1)));
        let mut chaos = config();
        chaos.chaos_buttons = vec![ChaosButton {
            input: input(7),
            lane: None,
            switch: false,
        }];
        assert_eq!(wiring(chaos).err(), Some(Unsupported::Button));
        let mut lamp = config();
        lamp.start_lights = vec![StartLightOutputs::default()];
        assert_eq!(wiring(lamp).err(), Some(Unsupported::Lamp));
    }

    #[test]
    fn levels_have_no_meaning() {
        // Two lanes on one relay, which the profile gives two levels.
        let mut shared = config();
        shared.lanes[1].power = relay(1, Level::High);
        let shared = wiring(shared).unwrap();
        assert_eq!(check(&shared, &BoxInfo::default()), Ok(()));
        assert!(shared.inputs().all(|input| input.active == Level::High));
        assert_eq!(shared.output_mask(&[true, true], Lights::default()), 1);
    }

    #[test]
    fn the_pins_are_checked_against_the_box() {
        let config = wiring(config()).unwrap();
        let small = |inputs, relays| BoxInfo {
            inputs: Some(inputs),
            relays: Some(relays),
            ..BoxInfo::default()
        };
        assert_eq!(check(&config, &small(8, 8)), Ok(()));
        assert_eq!(
            check(&config, &small(6, 8)),
            Err(ConfigError::NoSuchInput(8))
        );
        assert_eq!(
            check(&config, &small(8, 6)),
            Err(ConfigError::NoSuchOutput(8))
        );
        assert_eq!(check(&config, &BoxInfo::default()), Ok(()));
    }
}
