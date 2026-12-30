//! The event log of the run under way, kept for the log page and saved
//! with its results (the analysis of a saved one lists its race events):
//! every pass at start/finish with what became of it, race control's
//! commands, pauses (by race control, a chaos button or a lost connection)
//! with how long they lasted, the start lights, the track power, the
//! connection to the controller, best laps, lead changes, the end of the
//! time, finishes, fuel warnings and refuelling stops, each with the race
//! clock and the lap it belongs to, the commands with the name of who
//! gave them.
//!
//! What happens before a run (or heat, or qualifying run) starts, such as
//! the countdown of the start lights or a run thrown away just before, is
//! kept apart until the start and then placed before it, at a negative
//! time on its race clock.
//!
//! The session feeds it from the same calls that make the announcements
//! and apply commands and track events, so replaying a journal after a
//! crash rebuilds it; what a replay cannot rebuild, the session journals
//! as it is logged.

use std::collections::BTreeSet;
use std::time::Duration;

use slotpilot_cc::Lanes;
use slotpilot_core::Timestamp;
use slotpilot_store::{
    CommandGiver, PassStatus, RefuelPlace, ResultDevice, ResultEvent, ResultEventKind, TireKind,
};

use crate::pit_stops::PitStop;
use crate::protocol::AnnouncementDto;

/// Where the run stands when something happens.
#[derive(Debug, Clone)]
pub struct Moment {
    pub at: Timestamp,
    /// The race clock of the run (of the heat, of the qualifying run).
    pub elapsed_ms: u64,
    /// The heat of a race in heats it belongs to, by index.
    pub heat: Option<usize>,
    /// The run of a qualifying of several it belongs to, by index.
    pub run: Option<usize>,
    /// In practice, the stint under way on each track lane; empty in any
    /// other run.
    pub stints: Vec<usize>,
    /// Laps so far (in practice of the stint) of who drives on each track lane counting from 0, or
    /// drove there last while nobody does.
    pub laps: Vec<usize>,
    /// Laps so far, by standings row: the track lane, in qualifying the
    /// participant, who may drive on another lane or not at all right now.
    pub row_laps: Vec<usize>,
    /// The tank of each track lane in percent; `None` without fuel.
    pub fuel: Vec<Option<u8>>,
    /// Penalty time so far in milliseconds, by track lane.
    pub penalties: Vec<u64>,
    /// Before the start of what comes next: placed before it once it
    /// starts.
    pub pending: bool,
    /// Who gave the command that makes it happen, if one does.
    pub by: Option<CommandGiver>,
}

impl Moment {
    /// A moment before the start of what comes next.
    pub fn pending(at: Timestamp) -> Self {
        Self {
            at,
            elapsed_ms: 0,
            heat: None,
            run: None,
            stints: Vec::new(),
            laps: Vec::new(),
            row_laps: Vec::new(),
            fuel: Vec::new(),
            penalties: Vec::new(),
            pending: true,
            by: None,
        }
    }

    fn laps_of(&self, lane: usize) -> usize {
        self.laps.get(lane).copied().unwrap_or(0)
    }

    fn laps_of_row(&self, row: usize) -> usize {
        self.row_laps.get(row).copied().unwrap_or(0)
    }

    /// The lap the leader is driving.
    fn lap_under_way(&self) -> usize {
        self.laps.iter().copied().max().unwrap_or(0) + 1
    }

    fn fuel_of(&self, lane: usize) -> Option<u8> {
        self.fuel.get(lane).copied().flatten()
    }
}

/// A car standing at its refuel point.
#[derive(Debug, Clone)]
struct Stop {
    at: Timestamp,
    elapsed_ms: u64,
    fuel: u8,
    place: RefuelPlace,
}

#[derive(Debug, Clone)]
struct Entry {
    heat: Option<usize>,
    run: Option<usize>,
    /// In practice, the stint of its lane.
    stint: Option<usize>,
    /// The start it came after, by [`RunLog::starts`].
    start: usize,
    at: Timestamp,
    /// A pause not yet resumed.
    open: bool,
    /// Before the start of what comes next; its time is not known yet.
    pending: bool,
    event: ResultEvent,
}

#[derive(Debug, Clone, Default)]
pub struct RunLog {
    entries: Vec<Entry>,
    /// How many starts there were (of the run, its heats or its qualifying
    /// runs), each with a race clock of its own.
    starts: usize,
    /// By track lane.
    stops: Vec<Option<Stop>>,
    /// The track lanes whose car reached its refuel point apart from
    /// start/finish and has not left it since.
    entered: BTreeSet<usize>,
    /// The track power as last logged; `None` until first seen.
    power: Option<bool>,
    /// In practice, a lane got another driver: from then on events say
    /// their stint.
    handed_over: bool,
}

fn seconds(duration: Duration) -> f64 {
    duration.as_millis() as f64 / 1_000.0
}

fn millis_to_seconds(ms: u64) -> f64 {
    ms as f64 / 1_000.0
}

impl RunLog {
    /// Whether `event` is kept, so the session need not work out the
    /// moment for every lap.
    pub fn wants(event: &AnnouncementDto) -> bool {
        Self::kind_of(event).is_some()
    }

    fn kind_of(event: &AnnouncementDto) -> Option<ResultEventKind> {
        Some(match event {
            AnnouncementDto::ChaosCalled { .. } => ResultEventKind::Chaos,
            AnnouncementDto::ConnectionLost => ResultEventKind::ConnectionLost,
            AnnouncementDto::TimeUp => ResultEventKind::TimeUp,
            AnnouncementDto::PersonalBest { .. } => ResultEventKind::PersonalBest,
            AnnouncementDto::FastestLap { .. } => ResultEventKind::FastestLap,
            AnnouncementDto::TrackRecord { .. } => ResultEventKind::TrackRecord,
            AnnouncementDto::TopSpeed { .. } => ResultEventKind::TopSpeed,
            AnnouncementDto::LeadChange { .. } => ResultEventKind::LeadChange,
            AnnouncementDto::FinalLap { .. } => ResultEventKind::FinalLap,
            AnnouncementDto::Finished { .. } => ResultEventKind::Finished,
            AnnouncementDto::FuelLow { .. } => ResultEventKind::FuelLow,
            AnnouncementDto::FuelEmpty { .. } => ResultEventKind::FuelEmpty,
            AnnouncementDto::TiresLow { .. } => ResultEventKind::TiresLow,
            AnnouncementDto::TiresWorn { .. } => ResultEventKind::TiresWorn,
            AnnouncementDto::TiresChanged { .. } => ResultEventKind::TireChange,
            AnnouncementDto::RainComing { .. } | AnnouncementDto::RainEnding { .. } => {
                ResultEventKind::RainWarning
            }
            AnnouncementDto::RainStarted => ResultEventKind::RainStart,
            AnnouncementDto::RainStopped => ResultEventKind::RainEnd,
            AnnouncementDto::KnockoutWarning { .. } => ResultEventKind::KnockoutWarning,
            AnnouncementDto::KnockedOut { .. } => ResultEventKind::KnockedOut,
            _ => return None,
        })
    }

    fn push(&mut self, moment: &Moment, open: bool, event: ResultEvent) {
        let lane = event.lane.and_then(|lane| lane.checked_sub(1));
        self.entries.push(Entry {
            heat: moment.heat,
            run: moment.run,
            stint: lane.and_then(|lane| moment.stints.get(lane).copied()),
            start: self.starts,
            at: moment.at,
            open,
            pending: moment.pending,
            event,
        });
    }

    fn event(kind: ResultEventKind, moment: &Moment, lap: usize) -> ResultEvent {
        ResultEvent {
            run: None,
            lanes: Vec::new(),
            kind,
            at_s: millis_to_seconds(moment.elapsed_ms),
            lap: if moment.pending { 0 } else { lap },
            lane: None,
            time_s: None,
            duration_s: None,
            position: None,
            pass: None,
            place: None,
            penalty: None,
            correction: None,
            sector: None,
            speed_m_s: None,
            driver: None,
            device: None,
            by: moment.by.clone().filter(|_| kind.is_command()),
            tires: None,
        }
    }

    /// The log for the next run: only what waits for its start, and the
    /// track power as it is.
    pub fn next_run(self) -> Self {
        Self {
            entries: self
                .entries
                .into_iter()
                .filter(|entry| entry.pending)
                .collect(),
            starts: 0,
            stops: Vec::new(),
            entered: BTreeSet::new(),
            power: self.power,
            handed_over: false,
        }
    }

    /// Something started at `moment` (a run, heat or qualifying run): what
    /// waited for it is placed before it on its race clock. Stops from
    /// before are over: the lanes may have other drivers and tanks now.
    pub fn started(&mut self, moment: &Moment) {
        self.stops.clear();
        self.starts += 1;
        // Logged as it started, before this.
        for entry in self.entries.iter_mut().filter(|e| e.at >= moment.at) {
            entry.start = self.starts;
        }
        for entry in self.entries.iter_mut().filter(|entry| entry.pending) {
            let before = moment.at.since(entry.at).unwrap_or(Duration::ZERO);
            entry.pending = false;
            entry.start = self.starts;
            entry.heat = moment.heat;
            entry.run = moment.run;
            entry.event.at_s = millis_to_seconds(moment.elapsed_ms) - seconds(before);
        }
    }

    /// In practice, another driver, or nobody, has track lane `lane` now: a
    /// stop under way there is no more.
    pub fn handed_over(&mut self, lane: usize) {
        self.handed_over = true;
        self.entered.remove(&lane);
        if let Some(stop) = self.stops.get_mut(lane) {
            *stop = None;
        }
    }

    /// Forgets what waits for a start, e.g. when race control changes the
    /// choices in setup.
    pub fn drop_pending(&mut self) {
        self.entries.retain(|entry| !entry.pending);
    }

    /// Forgets the heat `heat`, which race control threw away to drive it
    /// again.
    pub fn drop_heat(&mut self, heat: usize) {
        self.entries
            .retain(|entry| entry.pending || entry.heat != Some(heat));
    }

    /// Forgets the run `run` of a qualifying of several, which race control
    /// threw away to drive it again.
    pub fn drop_run(&mut self, run: usize) {
        self.entries
            .retain(|entry| entry.pending || entry.run != Some(run));
    }

    /// `kind` happened at `moment`, on `lane` or the whole race. A lane's
    /// event belongs to the lap it drives, the others to the leader's.
    pub fn note(&mut self, kind: ResultEventKind, lane: Option<usize>, moment: &Moment) {
        self.note_device(kind, lane.into(), None, moment);
    }

    /// `kind` happened at `moment`, on `lanes` (usually one) or the whole
    /// race, about `device` of the track profile if any, e.g. one whose
    /// connection was lost. Of several lanes it belongs to the lap of the
    /// first.
    pub fn note_device(
        &mut self,
        kind: ResultEventKind,
        lanes: Lanes,
        device: Option<ResultDevice>,
        moment: &Moment,
    ) {
        match kind {
            ResultEventKind::PowerOn => self.power = Some(true),
            ResultEventKind::PowerOff => self.power = Some(false),
            _ => {}
        }
        let lane = lanes.first();
        let lap = lane.map_or_else(|| moment.lap_under_way(), |lane| moment.laps_of(lane) + 1);
        let event = ResultEvent {
            lane: lane.map(|lane| lane + 1),
            lanes: lanes.several().iter().map(|lane| lane + 1).collect(),
            device,
            ..Self::event(kind, moment, lap)
        };
        self.push(moment, false, event);
    }

    /// `kind` happened on track lane `lane` at `moment`, about `driver` if
    /// any: one of a team, or in practice who got or left the lane.
    pub fn note_driver(
        &mut self,
        kind: ResultEventKind,
        lane: usize,
        driver: Option<i64>,
        moment: &Moment,
    ) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            driver,
            ..Self::event(kind, moment, moment.laps_of(lane) + 1)
        };
        self.push(moment, false, event);
    }

    /// `kind` happened to penalty `id` of the driver of standings row `row`
    /// on track lane `lane` at `moment`: given, taken back, served or
    /// replaced. `heat`, if given, is the heat it belongs to, also one
    /// driven before.
    pub fn penalty(
        &mut self,
        kind: ResultEventKind,
        (row, lane): (usize, usize),
        id: usize,
        heat: Option<usize>,
        moment: &Moment,
    ) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            penalty: Some(id),
            ..Self::event(kind, moment, moment.laps_of_row(row) + 1)
        };
        self.push(moment, false, event);
        if let (Some(heat), Some(entry)) = (heat, self.entries.last_mut()) {
            entry.heat = Some(heat);
        }
    }

    /// Forgets that the stop-and-go `id` (of heat `heat`) was replaced: it
    /// turned out to be served.
    pub fn drop_replaced(&mut self, id: usize, heat: Option<usize>) {
        self.entries.retain(|entry| {
            entry.event.kind != ResultEventKind::StopAndGoReplaced
                || entry.event.penalty != Some(id)
                || entry.heat != heat
        });
    }

    /// Race control made or took back (`kind`) correction `id` of standings
    /// row `row` on track lane `lane` (in heat `heat`) at `moment`.
    pub fn correction(
        &mut self,
        kind: ResultEventKind,
        (row, lane): (usize, usize),
        id: usize,
        heat: Option<usize>,
        moment: &Moment,
    ) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            correction: Some(id),
            ..Self::event(kind, moment, moment.laps_of_row(row))
        };
        self.push(moment, false, event);
        if let (Some(heat), Some(entry)) = (heat, self.entries.last_mut()) {
            entry.heat = Some(heat);
        }
    }

    /// The track power as last logged; `None` until first seen.
    pub fn power(&self) -> Option<bool> {
        self.power
    }

    /// Takes the track power as it is without logging it, when it was
    /// not seen yet or changed where it is not worth logging.
    pub fn see_power(&mut self, on: bool) {
        self.power = Some(on);
    }

    /// A race event was announced at `moment`; `device` of the track
    /// profile caused it if given: a chaos input or a lost connection. The
    /// lane of an event is a standings row.
    pub fn announced(
        &mut self,
        event: &AnnouncementDto,
        device: Option<ResultDevice>,
        moment: &Moment,
    ) {
        let Some(kind) = Self::kind_of(event) else {
            return;
        };
        let lane_event = |lane: usize, lap: usize| ResultEvent {
            lane: Some(lane + 1),
            ..Self::event(kind, moment, lap)
        };
        let event = match *event {
            AnnouncementDto::ChaosCalled {
                lane, ref lanes, ..
            } => {
                // The pause it made, if it made one, becomes the chaos.
                let lane = lane.map(|lane| lane + 1);
                let lanes = lanes.iter().map(|lane| lane + 1).collect();
                if let Some(entry) = self.pause_just_made() {
                    entry.event.kind = kind;
                    entry.event.lane = lane;
                    entry.event.lanes = lanes;
                    entry.event.device = device;
                    return;
                }
                ResultEvent {
                    lane,
                    lanes,
                    device,
                    ..Self::event(kind, moment, moment.lap_under_way())
                }
            }
            AnnouncementDto::ConnectionLost => {
                if let Some(entry) = self.pause_just_made() {
                    entry.event.kind = kind;
                    entry.event.device = device;
                    return;
                }
                ResultEvent {
                    device,
                    ..Self::event(kind, moment, moment.lap_under_way())
                }
            }
            AnnouncementDto::TimeUp => Self::event(kind, moment, moment.lap_under_way()),
            AnnouncementDto::FinalLap { lane } => lane_event(lane, moment.laps_of_row(lane) + 1),
            AnnouncementDto::PersonalBest { lane, time_ms }
            | AnnouncementDto::FastestLap { lane, time_ms }
            | AnnouncementDto::TrackRecord { lane, time_ms } => ResultEvent {
                time_s: Some(millis_to_seconds(time_ms)),
                ..lane_event(lane, moment.laps_of_row(lane))
            },
            AnnouncementDto::TopSpeed {
                lane, speed_mm_s, ..
            } => ResultEvent {
                speed_m_s: Some(f64::from(speed_mm_s) / 1_000.0),
                ..lane_event(lane, moment.laps_of_row(lane) + 1)
            },
            AnnouncementDto::Finished { lane, position } => ResultEvent {
                position: Some(position),
                ..lane_event(lane, moment.laps_of_row(lane))
            },
            AnnouncementDto::LeadChange { lane }
            | AnnouncementDto::FuelLow { lane, .. }
            | AnnouncementDto::FuelEmpty { lane }
            | AnnouncementDto::TiresLow { lane, .. }
            | AnnouncementDto::TiresWorn { lane }
            | AnnouncementDto::KnockoutWarning { lane }
            | AnnouncementDto::KnockedOut { lane } => lane_event(lane, moment.laps_of_row(lane)),
            AnnouncementDto::TiresChanged { lane, rain } => ResultEvent {
                tires: Some(if rain {
                    TireKind::Rain
                } else {
                    TireKind::Slick
                }),
                ..lane_event(lane, moment.laps_of_row(lane))
            },
            AnnouncementDto::RainComing { in_ms } | AnnouncementDto::RainEnding { in_ms } => {
                let rain = matches!(event, AnnouncementDto::RainComing { .. });
                ResultEvent {
                    duration_s: Some(millis_to_seconds(in_ms)),
                    tires: Some(if rain {
                        TireKind::Rain
                    } else {
                        TireKind::Slick
                    }),
                    ..Self::event(kind, moment, moment.lap_under_way())
                }
            }
            AnnouncementDto::RainStarted | AnnouncementDto::RainStopped => {
                Self::event(kind, moment, moment.lap_under_way())
            }
            _ => return,
        };
        self.push(moment, false, event);
    }

    /// The pause just made: the last entry but the track power switched
    /// off with it, if it is a pause not yet resumed. A chaos button or a
    /// lost connection is announced right after the pause it makes.
    fn pause_just_made(&mut self) -> Option<&mut Entry> {
        self.entries
            .iter_mut()
            .rev()
            .find(|entry| {
                !matches!(
                    entry.event.kind,
                    ResultEventKind::PowerOn | ResultEventKind::PowerOff
                )
            })
            .filter(|entry| entry.open)
    }

    /// The run was paused at `moment`.
    pub fn paused(&mut self, moment: &Moment) {
        let event = Self::event(ResultEventKind::Pause, moment, moment.lap_under_way());
        self.push(moment, true, event);
    }

    /// The run was resumed at `moment`: the open pause gets its length.
    pub fn resumed(&mut self, moment: &Moment) {
        if let Some(entry) = self.entries.iter_mut().rev().find(|entry| entry.open) {
            entry.open = false;
            entry.event.duration_s = moment.at.since(entry.at).map(seconds);
        }
    }

    /// A car passed start/finish on track lane `lane`, as `device`
    /// reported it; `pass` is what became of the pass and `lap` the lap
    /// time it counted, if any.
    pub fn passed(
        &mut self,
        lane: usize,
        pass: PassStatus,
        lap: Option<Duration>,
        device: Option<ResultDevice>,
        moment: &Moment,
    ) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            time_s: lap.map(seconds),
            pass: Some(pass),
            device,
            ..Self::event(ResultEventKind::Pass, moment, moment.laps_of(lane))
        };
        self.push(moment, false, event);
    }

    /// Track lane `lane`'s start/finish sensor seems to bounce: too many
    /// of its passes were rejected as too soon of late.
    pub fn sensor_bounce(&mut self, lane: usize, moment: &Moment) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            ..Self::event(ResultEventKind::SensorBounce, moment, moment.laps_of(lane))
        };
        self.push(moment, false, event);
    }

    /// A car passed timing point `sector` on track lane `lane`, as
    /// `device` reported it; `pass` only for a pass ignored, e.g. one
    /// earlier than the last at start/finish.
    pub fn sector(
        &mut self,
        lane: usize,
        sector: usize,
        pass: Option<PassStatus>,
        device: Option<ResultDevice>,
        moment: &Moment,
    ) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            sector: Some(sector),
            pass,
            device,
            ..Self::event(ResultEventKind::Sector, moment, moment.laps_of(lane))
        };
        self.push(moment, false, event);
    }

    /// Sector `sector` of lap `lap` on track lane `lane` took `time`.
    pub fn sector_time(
        &mut self,
        lane: usize,
        lap: usize,
        sector: usize,
        time: Duration,
        moment: &Moment,
    ) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            sector: Some(sector),
            time_s: Some(seconds(time)),
            ..Self::event(ResultEventKind::SectorTime, moment, lap)
        };
        self.push(moment, false, event);
    }

    /// The driver of `lane` (in qualifying the lane whose driver it is)
    /// reacted to the green in `time`: their first pass at start/finish or
    /// a timing point after it.
    pub fn reaction(&mut self, lane: usize, time: Duration, moment: &Moment) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            time_s: Some(seconds(time)),
            ..Self::event(ResultEventKind::Reaction, moment, moment.laps_of_row(lane))
        };
        self.push(moment, false, event);
    }

    /// The car on track lane `lane` went at `mm_per_s` through its speed
    /// trap on lap `lap`; `device` timed a trap of sensors.
    pub fn speed(
        &mut self,
        lane: usize,
        lap: usize,
        mm_per_s: u32,
        device: Option<ResultDevice>,
        moment: &Moment,
    ) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            speed_m_s: Some(f64::from(mm_per_s) / 1_000.0),
            device,
            ..Self::event(ResultEventKind::Speed, moment, lap)
        };
        self.push(moment, false, event);
    }

    /// The car on track lane `lane` made the pit stop `stop` at `place`.
    pub fn pit_stop(&mut self, lane: usize, stop: &PitStop, place: RefuelPlace, moment: &Moment) {
        let event = ResultEvent {
            at_s: seconds(stop.clock),
            lane: Some(lane + 1),
            duration_s: Some(seconds(stop.stood)),
            place: Some(place),
            ..Self::event(ResultEventKind::PitStop, moment, stop.lap)
        };
        self.push(moment, false, event);
    }

    /// The car on track lane `lane` reached its refuel point, at `place`,
    /// where it may refuel. A refuel point apart from start/finish is
    /// logged; at start/finish the pass is. Each pass at start/finish
    /// begins a stop; elsewhere a stop under way goes on. `device`
    /// reported it.
    pub fn arrived(
        &mut self,
        lane: usize,
        place: RefuelPlace,
        device: Option<ResultDevice>,
        moment: &Moment,
    ) {
        if place != RefuelPlace::StartFinish {
            self.entered.insert(lane);
            self.push_refuel_point(lane, ResultEventKind::RefuelEnter, place, device, moment);
        }
        if self.stops.len() <= lane {
            self.stops.resize(lane + 1, None);
        }
        let stop = &mut self.stops[lane];
        if stop.is_some() && place != RefuelPlace::StartFinish {
            return;
        }
        *stop = moment.fuel_of(lane).map(|fuel| Stop {
            at: moment.at,
            elapsed_ms: moment.elapsed_ms,
            fuel,
            place,
        });
    }

    /// The car on track lane `lane` left its refuel point at `place`: a
    /// refuelling stop if its tank filled up meanwhile. `device`
    /// reported it. A car that had not reached it left nothing: where
    /// start/finish is the exit of the refuel zone, every lap passes it.
    pub fn departed(
        &mut self,
        lane: usize,
        place: RefuelPlace,
        device: Option<ResultDevice>,
        moment: &Moment,
    ) {
        if self.entered.remove(&lane) && place != RefuelPlace::StartFinish {
            self.push_refuel_point(lane, ResultEventKind::RefuelExit, place, device, moment);
        }
        let Some(stop) = self.stops.get_mut(lane).and_then(Option::take) else {
            return;
        };
        if moment.fuel_of(lane).is_none_or(|fuel| fuel <= stop.fuel) {
            return;
        }
        let event = ResultEvent {
            at_s: millis_to_seconds(stop.elapsed_ms),
            lane: Some(lane + 1),
            duration_s: moment.at.since(stop.at).map(seconds),
            place: Some(stop.place),
            ..Self::event(ResultEventKind::Refuel, moment, moment.laps_of(lane))
        };
        self.push(moment, false, event);
    }

    fn push_refuel_point(
        &mut self,
        lane: usize,
        kind: ResultEventKind,
        place: RefuelPlace,
        device: Option<ResultDevice>,
        moment: &Moment,
    ) {
        let event = ResultEvent {
            lane: Some(lane + 1),
            place: Some(place),
            device,
            ..Self::event(kind, moment, moment.laps_of(lane))
        };
        self.push(moment, false, event);
    }

    /// The events so far: all of them, or those of heat `heat` of a race in
    /// heats. In the order of the race clock, those of a qualifying run by
    /// run, as each has a clock of its own, and each with its run. Those on
    /// a lane of a practice whose drivers changed say their stint instead.
    pub fn events(&self, heat: Option<usize>) -> Vec<ResultEvent> {
        let mut entries: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|entry| !entry.pending && (heat.is_none() || entry.heat == heat))
            .collect();
        // What happens to a heat after the next began is still the heat's.
        let run = |entry: &Entry| entry.heat.is_none().then_some((entry.run, entry.start));
        entries.sort_by(|a, b| {
            let clock = a.event.at_s.total_cmp(&b.event.at_s);
            run(a).cmp(&run(b)).then(clock)
        });
        entries
            .into_iter()
            .map(|entry| ResultEvent {
                run: entry
                    .run
                    .or(entry.stint.filter(|_| self.handed_over))
                    .map(|run| run + 1),
                ..entry.event.clone()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(at_ms: u64, laps: &[usize]) -> Moment {
        Moment {
            at: Timestamp::from_millis(at_ms + 500),
            elapsed_ms: at_ms,
            heat: None,
            run: None,
            stints: Vec::new(),
            laps: laps.to_vec(),
            row_laps: laps.to_vec(),
            fuel: Vec::new(),
            penalties: Vec::new(),
            pending: false,
            by: None,
        }
    }

    fn kinds(log: &RunLog) -> Vec<(ResultEventKind, usize, Option<usize>)> {
        log.events(None)
            .iter()
            .map(|e| (e.kind, e.lap, e.lane))
            .collect()
    }

    #[test]
    fn keeps_race_events_with_lane_and_lap_but_not_every_lap() {
        let mut log = RunLog::default();
        let at = moment(30_000, &[5, 4]);
        log.announced(
            &AnnouncementDto::LapCompleted {
                lane: 0,
                lap: 5,
                time_ms: 6_000,
            },
            None,
            &at,
        );
        assert!(!RunLog::wants(&AnnouncementDto::RaceStarted));
        log.announced(
            &AnnouncementDto::PersonalBest {
                lane: 0,
                time_ms: 5_874,
            },
            None,
            &at,
        );
        log.announced(&AnnouncementDto::FinalLap { lane: 1 }, None, &at);
        log.announced(&AnnouncementDto::TimeUp, None, &at);
        assert_eq!(
            kinds(&log),
            [
                (ResultEventKind::PersonalBest, 5, Some(1)),
                (ResultEventKind::FinalLap, 5, Some(2)),
                (ResultEventKind::TimeUp, 6, None),
            ]
        );
        let best = &log.events(None)[0];
        assert_eq!(best.at_s, 30.0);
        assert_eq!(best.time_s, Some(5.874));
    }

    #[test]
    fn a_pause_gets_its_length_and_becomes_chaos_if_a_button_made_it() {
        let mut log = RunLog::default();
        log.paused(&moment(10_000, &[1, 2]));
        log.resumed(&moment(14_000, &[1, 2]));
        log.paused(&moment(20_000, &[3, 3]));
        // A moment later on the controller clock.
        log.announced(
            &AnnouncementDto::chaos_called(1),
            None,
            &moment(20_001, &[3, 3]),
        );
        assert_eq!(
            kinds(&log),
            [
                (ResultEventKind::Pause, 3, None),
                (ResultEventKind::Chaos, 4, Some(2)),
            ]
        );
        let events = log.events(None);
        assert_eq!(events[0].duration_s, Some(4.0));
        // Not resumed yet.
        assert_eq!(events[1].duration_s, None);
    }

    #[test]
    fn a_pause_made_by_a_device_names_it() {
        let relays = ResultDevice {
            id: slotpilot_store::DeviceId::new("relays").unwrap(),
            name: "Relay board".into(),
        };
        let mut log = RunLog::default();
        log.paused(&moment(10_000, &[1, 2]));
        log.announced(
            &AnnouncementDto::ConnectionLost,
            Some(relays.clone()),
            &moment(10_000, &[1, 2]),
        );
        log.note_device(
            ResultEventKind::ConnectionRestored,
            Lanes::NONE,
            Some(relays.clone()),
            &moment(12_000, &[1, 2]),
        );
        let events = log.events(None);
        assert_eq!(events[0].kind, ResultEventKind::ConnectionLost);
        assert_eq!(events[0].device.as_ref(), Some(&relays));
        assert_eq!(events[1].device.as_ref(), Some(&relays));
    }

    #[test]
    fn chaos_without_a_pause_is_kept_on_its_own() {
        let mut log = RunLog::default();
        log.announced(
            &AnnouncementDto::chaos_called(None),
            None,
            &moment(0, &[0, 0]),
        );
        log.paused(&moment(5_000, &[1, 1]));
        log.announced(
            &AnnouncementDto::ConnectionLost,
            None,
            &moment(5_000, &[1, 1]),
        );
        assert_eq!(
            kinds(&log),
            [
                (ResultEventKind::Chaos, 1, None),
                (ResultEventKind::ConnectionLost, 2, None),
            ]
        );
    }

    #[test]
    fn a_stop_that_filled_the_tank_is_a_refuelling_stop() {
        let mut log = RunLog::default();
        let with_fuel = |at_ms: u64, laps: usize, fuel: u8| Moment {
            fuel: vec![Some(fuel)],
            ..moment(at_ms, &[laps])
        };
        let start_finish = RefuelPlace::StartFinish;
        log.passed(0, PassStatus::Lap, None, None, &with_fuel(20_000, 4, 10));
        log.arrived(0, start_finish, None, &with_fuel(20_000, 4, 10));
        log.departed(0, start_finish, None, &with_fuel(21_800, 4, 30));
        // Through without stopping.
        log.passed(0, PassStatus::Lap, None, None, &with_fuel(26_000, 5, 25));
        log.arrived(0, start_finish, None, &with_fuel(26_000, 5, 25));
        log.departed(0, start_finish, None, &with_fuel(26_050, 5, 25));
        // Without fuel nothing is refuelled.
        log.passed(1, PassStatus::Lap, None, None, &moment(26_000, &[5, 5]));
        log.arrived(1, start_finish, None, &moment(26_000, &[5, 5]));
        log.departed(1, start_finish, None, &moment(28_000, &[5, 5]));
        let events: Vec<_> = log
            .events(None)
            .into_iter()
            .filter(|e| e.kind != ResultEventKind::Pass)
            .collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, ResultEventKind::Refuel);
        assert_eq!(events[0].lap, 4);
        assert_eq!(events[0].lane, Some(1));
        assert_eq!(events[0].at_s, 20.0);
        assert_eq!(events[0].duration_s, Some(1.8));
        assert_eq!(events[0].place, Some(RefuelPlace::StartFinish));
    }

    #[test]
    fn a_refuel_point_apart_from_start_finish_is_logged_where_it_is() {
        let mut log = RunLog::default();
        let with_fuel = |at_ms: u64, laps: usize, fuel: u8| Moment {
            fuel: vec![Some(fuel)],
            ..moment(at_ms, &[laps])
        };
        let zone = RefuelPlace::Zone;
        log.arrived(0, zone, None, &with_fuel(20_000, 4, 10));
        // A bouncing entry sensor does not start the stop again.
        log.arrived(0, zone, None, &with_fuel(20_100, 4, 10));
        // Start/finish inside the zone.
        log.passed(0, PassStatus::Lap, None, None, &with_fuel(21_000, 5, 5));
        log.departed(0, zone, None, &with_fuel(24_000, 5, 40));
        let events: Vec<_> = log
            .events(None)
            .into_iter()
            .filter(|e| e.kind != ResultEventKind::Pass)
            .map(|e| (e.kind, e.at_s, e.lane, e.place, e.duration_s))
            .collect();
        assert_eq!(
            events,
            [
                (
                    ResultEventKind::RefuelEnter,
                    20.0,
                    Some(1),
                    Some(zone),
                    None
                ),
                (
                    ResultEventKind::Refuel,
                    20.0,
                    Some(1),
                    Some(zone),
                    Some(4.0)
                ),
                (
                    ResultEventKind::RefuelEnter,
                    20.1,
                    Some(1),
                    Some(zone),
                    None
                ),
                (ResultEventKind::RefuelExit, 24.0, Some(1), Some(zone), None),
            ]
        );
    }

    #[test]
    fn an_exit_without_an_entry_is_not_logged() {
        let mut log = RunLog::default();
        let zone = RefuelPlace::Zone;
        log.departed(0, zone, None, &moment(4_000, &[0]));
        // Without fuel too.
        log.arrived(0, zone, None, &moment(5_000, &[1]));
        log.departed(0, zone, None, &moment(8_000, &[1]));
        log.departed(0, zone, None, &moment(12_000, &[2]));
        assert_eq!(
            kinds(&log),
            [
                (ResultEventKind::RefuelEnter, 1, Some(1)),
                (ResultEventKind::RefuelExit, 1, Some(1)),
            ]
        );
    }

    #[test]
    fn every_pass_is_kept_with_what_became_of_it() {
        let mut log = RunLog::default();
        log.passed(0, PassStatus::Started, None, None, &moment(1_000, &[0, 0]));
        log.passed(
            0,
            PassStatus::Lap,
            Some(Duration::from_millis(4_321)),
            None,
            &moment(5_321, &[1, 0]),
        );
        log.passed(1, PassStatus::TooSoon, None, None, &moment(5_400, &[1, 0]));
        let events = log.events(None);
        let passes: Vec<_> = events
            .iter()
            .map(|e| (e.kind, e.lane, e.lap, e.pass, e.time_s))
            .collect();
        assert_eq!(
            passes,
            [
                (
                    ResultEventKind::Pass,
                    Some(1),
                    0,
                    Some(PassStatus::Started),
                    None
                ),
                (
                    ResultEventKind::Pass,
                    Some(1),
                    1,
                    Some(PassStatus::Lap),
                    Some(4.321)
                ),
                (
                    ResultEventKind::Pass,
                    Some(2),
                    0,
                    Some(PassStatus::TooSoon),
                    None
                ),
            ]
        );
        assert_eq!(events[1].at_s, 5.321);
    }

    #[test]
    fn a_bouncing_sensor_is_kept_with_its_lane_and_lap() {
        let mut log = RunLog::default();
        log.sensor_bounce(1, &moment(5_400, &[1, 3]));
        let events = log.events(None);
        let bounce: Vec<_> = events
            .iter()
            .map(|e| (e.kind, e.lane, e.lap, e.at_s, e.pass))
            .collect();
        assert_eq!(
            bounce,
            [(ResultEventKind::SensorBounce, Some(2), 3, 5.4, None)]
        );
    }

    #[test]
    fn what_comes_before_the_start_is_placed_before_it() {
        let mut log = RunLog::default();
        // An earlier run that is over.
        log.note(ResultEventKind::End, None, &moment(60_000, &[10, 9]));
        log.note(
            ResultEventKind::Countdown,
            None,
            &Moment::pending(Timestamp::from_millis(100_000)),
        );
        log.note(
            ResultEventKind::LightsOut,
            None,
            &Moment::pending(Timestamp::from_millis(106_250)),
        );
        // Nothing waiting for the start is shown before it.
        assert_eq!(log.events(None).len(), 1);
        let mut log = log.next_run();
        let start = Moment {
            run: None,
            stints: Vec::new(),
            at: Timestamp::from_millis(106_250),
            elapsed_ms: 0,
            heat: Some(2),
            laps: vec![0, 0],
            row_laps: vec![0, 0],
            fuel: Vec::new(),
            penalties: Vec::new(),
            pending: false,
            by: None,
        };
        log.started(&start);
        log.note(ResultEventKind::Start, None, &start);
        let events: Vec<_> = log
            .events(Some(2))
            .iter()
            .map(|e| (e.kind, e.at_s, e.lap))
            .collect();
        assert_eq!(
            events,
            [
                (ResultEventKind::Countdown, -6.25, 0),
                (ResultEventKind::LightsOut, 0.0, 0),
                (ResultEventKind::Start, 0.0, 1),
            ]
        );
    }

    #[test]
    fn what_waits_for_a_start_can_be_dropped() {
        let mut log = RunLog::default();
        log.note(
            ResultEventKind::Discarded,
            None,
            &Moment::pending(Timestamp::from_millis(5_000)),
        );
        log.drop_pending();
        let mut log = log.next_run();
        log.started(&moment(0, &[0]));
        assert_eq!(log.events(None), []);
    }

    #[test]
    fn a_heat_thrown_away_is_forgotten() {
        let mut log = RunLog::default();
        let in_heat = |heat: usize, at_ms: u64| Moment {
            heat: Some(heat),
            ..moment(at_ms, &[1, 1])
        };
        log.note(ResultEventKind::Start, None, &in_heat(0, 0));
        log.note(ResultEventKind::Start, None, &in_heat(1, 0));
        log.drop_heat(1);
        log.note(
            ResultEventKind::HeatDiscarded,
            None,
            &Moment::pending(Timestamp::from_millis(9_000)),
        );
        assert_eq!(log.events(Some(1)), []);
        assert_eq!(log.events(Some(0)).len(), 1);
        log.started(&Moment {
            at: Timestamp::from_millis(9_500),
            elapsed_ms: 0,
            ..in_heat(1, 0)
        });
        assert_eq!(log.events(Some(1))[0].kind, ResultEventKind::HeatDiscarded);
        assert_eq!(log.events(Some(1))[0].at_s, -0.5);
    }

    #[test]
    fn the_track_power_is_kept_as_logged() {
        let mut log = RunLog::default();
        assert_eq!(log.power(), None);
        log.see_power(true);
        log.note(ResultEventKind::PowerOff, None, &moment(1_000, &[0]));
        assert_eq!(log.power(), Some(false));
        let log = log.next_run();
        assert_eq!(log.power(), Some(false));
    }

    #[test]
    fn events_are_kept_per_heat() {
        let mut log = RunLog::default();
        let in_heat = |heat: usize, at_ms: u64| Moment {
            heat: Some(heat),
            ..moment(at_ms, &[1, 1])
        };
        log.announced(
            &AnnouncementDto::LeadChange { lane: 0 },
            None,
            &in_heat(0, 9_000),
        );
        log.announced(
            &AnnouncementDto::LeadChange { lane: 1 },
            None,
            &in_heat(1, 3_000),
        );
        assert_eq!(log.events(Some(1))[0].lane, Some(2));
        assert_eq!(log.events(Some(1)).len(), 1);
    }
}
