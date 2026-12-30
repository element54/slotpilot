//! Which moments of a race are worth announcing: starts, laps, best laps,
//! lead changes, final laps, finishes, fuel, tires and rain.
//!
//! This module only decides *what* happened. Turning it into speech, and
//! choosing which of it a display plays, is up to the server and the
//! displays: a display plays the events of its selected lanes
//! ([`Announcement::lane`] is `Some`) plus all general events (`None`).

use std::time::Duration;

use crate::fuel::{FuelNotice, FuelWatch};
use crate::knockout::KnockoutEvent;
use crate::race::{FinishRule, Race, RaceMode, RaceState, Standing};
use crate::time::Timestamp;
use crate::tires::{TireNotice, TireType, TireWatch};
use crate::weather::WeatherChange;

/// Something that happened in a race and may be announced.
///
/// Lanes count from 0, positions and lap numbers from 1. Later features
/// (such as the start countdown) add variants here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Announcement {
    /// The start signal was given.
    RaceStarted,
    /// Race control began the same race again from scratch. Takes the place
    /// of [`Announcement::RaceStarted`] for the new start.
    RaceRestarted,
    RacePaused,
    RaceResumed,
    /// Race control threw the race away without a result.
    RaceDiscarded,
    /// The clock of a time race has run out; drivers complete their running
    /// lap.
    TimeUp,
    /// Everyone has finished or race control ended the race. The winner is
    /// the leader of the standings, if anyone has completed a lap.
    RaceOver {
        winner: Option<usize>,
    },
    /// `lane` completed lap number `lap` in `time`.
    LapCompleted {
        lane: usize,
        lap: usize,
        time: Duration,
    },
    /// `lane` beat its own best lap. Never on a lane's first lap.
    PersonalBest {
        lane: usize,
        time: Duration,
    },
    /// `lane` beat the best lap of all lanes. Never on the first lap of the
    /// race, which only sets the mark to beat.
    FastestLap {
        lane: usize,
        time: Duration,
    },
    /// `lane` is now first in the standings, taking over from another lane.
    LeadChange {
        lane: usize,
    },
    /// `lane` has started the lap that can end its race.
    FinalLap {
        lane: usize,
    },
    /// `lane` has finished, in this position of the standings at that moment.
    Finished {
        lane: usize,
        position: usize,
    },
    /// The tank of `lane` has dropped to `percent`, one of the reminder
    /// levels of the race profile. Once more only after it was refilled
    /// above it.
    FuelLow {
        lane: usize,
        percent: u8,
    },
    /// `lane` completed a lap on an empty tank: the lap that emptied it,
    /// and every further one (`again`) until the car has refuelled.
    FuelEmpty {
        lane: usize,
        again: bool,
    },
    /// The tires of `lane` have worn down to `percent`, one of the
    /// reminder levels of the race profile. Once more only after a change.
    TiresLow {
        lane: usize,
        percent: u8,
    },
    /// The tires of `lane` have worn below the race profile's worn level.
    TiresWorn {
        lane: usize,
    },
    /// The car on `lane` got new tires at `at`: rain tires (`rain`) or
    /// slicks.
    TiresChanged {
        lane: usize,
        rain: bool,
        at: Timestamp,
    },
    /// Rain (`rain`) or dry weather comes in `within`; warned at `at`.
    WeatherWarning {
        rain: bool,
        within: Duration,
        at: Timestamp,
    },
    /// Rain began (`rain`) or ended at `at`.
    WeatherChanged {
        rain: bool,
        at: Timestamp,
    },
    /// In a knock-out race, the section ends soon and `lane` is last, at
    /// `at`.
    KnockoutWarning {
        lane: usize,
        at: Timestamp,
    },
    /// In a knock-out race, `lane` was knocked out at `at`.
    KnockedOut {
        lane: usize,
        at: Timestamp,
    },
}

impl Announcement {
    /// The lane this event belongs to, or `None` for a general race event.
    pub fn lane(&self) -> Option<usize> {
        match *self {
            Announcement::RaceStarted
            | Announcement::RaceRestarted
            | Announcement::RacePaused
            | Announcement::RaceResumed
            | Announcement::RaceDiscarded
            | Announcement::TimeUp
            | Announcement::RaceOver { .. }
            | Announcement::WeatherWarning { .. }
            | Announcement::WeatherChanged { .. } => None,
            Announcement::LapCompleted { lane, .. }
            | Announcement::PersonalBest { lane, .. }
            | Announcement::FastestLap { lane, .. }
            | Announcement::LeadChange { lane }
            | Announcement::FinalLap { lane }
            | Announcement::Finished { lane, .. }
            | Announcement::FuelLow { lane, .. }
            | Announcement::FuelEmpty { lane, .. }
            | Announcement::TiresLow { lane, .. }
            | Announcement::TiresWorn { lane }
            | Announcement::TiresChanged { lane, .. }
            | Announcement::KnockoutWarning { lane, .. }
            | Announcement::KnockedOut { lane, .. } => Some(lane),
        }
    }

    /// The event with the lane it belongs to replaced by `of` it: for a
    /// practice, whose race counts its stints as lanes.
    pub(crate) fn on_lane(mut self, of: impl Fn(usize) -> usize) -> Self {
        match &mut self {
            Announcement::RaceStarted
            | Announcement::RaceRestarted
            | Announcement::RacePaused
            | Announcement::RaceResumed
            | Announcement::RaceDiscarded
            | Announcement::TimeUp
            | Announcement::RaceOver { .. }
            | Announcement::WeatherWarning { .. }
            | Announcement::WeatherChanged { .. } => {}
            Announcement::LapCompleted { lane, .. }
            | Announcement::PersonalBest { lane, .. }
            | Announcement::FastestLap { lane, .. }
            | Announcement::LeadChange { lane }
            | Announcement::FinalLap { lane }
            | Announcement::Finished { lane, .. }
            | Announcement::FuelLow { lane, .. }
            | Announcement::FuelEmpty { lane, .. }
            | Announcement::TiresLow { lane, .. }
            | Announcement::TiresWorn { lane }
            | Announcement::TiresChanged { lane, .. }
            | Announcement::KnockoutWarning { lane, .. }
            | Announcement::KnockedOut { lane, .. } => *lane = of(*lane),
        }
        self
    }

    /// When the event happened, for events noticed after the moment they
    /// happened (the weather and tire changes); `None` for the others,
    /// which happen when they are noticed.
    pub fn at(&self) -> Option<Timestamp> {
        match *self {
            Announcement::TiresChanged { at, .. }
            | Announcement::WeatherWarning { at, .. }
            | Announcement::WeatherChanged { at, .. }
            | Announcement::KnockoutWarning { at, .. }
            | Announcement::KnockedOut { at, .. } => Some(at),
            _ => None,
        }
    }
}

/// What was last seen of the weather and the tires of a race, to tell
/// what is new.
#[derive(Debug, Clone, Default)]
pub(crate) struct SimWatch {
    /// How many weather events were seen.
    weather: usize,
    /// By lane: the tires, and how many changes were seen.
    tires: Vec<(TireWatch, usize)>,
}

impl SimWatch {
    /// What is new in the weather and the tires of `race` at `now`, in
    /// order: weather, tire changes, worn tires. Nothing about the tires
    /// of lanes that are `done`.
    pub(crate) fn observe(
        &mut self,
        race: &Race,
        now: Timestamp,
        done: impl Fn(usize) -> bool,
        events: &mut Vec<Announcement>,
    ) {
        let log = race.weather_log();
        for record in log.get(self.weather..).unwrap_or_default() {
            events.push(match record.event.kind {
                WeatherChange::Warning { rain, at } => Announcement::WeatherWarning {
                    rain,
                    within: at.saturating_sub(record.event.clock),
                    at: record.at,
                },
                WeatherChange::Changed { rain } => Announcement::WeatherChanged {
                    rain,
                    at: record.at,
                },
            });
        }
        self.weather = log.len();
        for lane in 0.. {
            let Some(gauge) = race.tires(lane, now) else {
                break;
            };
            if self.tires.len() <= lane {
                self.tires.push(Default::default());
            }
            let (watch, seen) = &mut self.tires[lane];
            let changes = race.tire_changes(lane);
            let notices = watch.see(&gauge);
            if done(lane) {
                *seen = changes.len();
                continue;
            }
            for change in changes.get(*seen..).unwrap_or_default() {
                events.push(Announcement::TiresChanged {
                    lane,
                    rain: change.tire_type == TireType::Rain,
                    at: change.at,
                });
            }
            *seen = changes.len();
            events.extend(notices.into_iter().map(|notice| match notice {
                TireNotice::Reminder(percent) => Announcement::TiresLow { lane, percent },
                TireNotice::Worn => Announcement::TiresWorn { lane },
            }));
        }
    }
}

/// Finds the announcements a race calls for by comparing it with what it
/// saw last time.
///
/// [`Race`] changes in several ways (passes, race control, and the clock of
/// a time race running out), so rather than wrapping each of them, the
/// announcer looks at the race through its public view (state, standings,
/// elapsed time) after every change and reports what is new. Call
/// [`Announcer::observe`] after each pass and race control command, and
/// regularly while the race is live so that [`Announcement::TimeUp`] is
/// noticed on time. Calling it more often is harmless; calling it less
/// often may merge several laps of a lane into one (only the latest is
/// announced).
///
/// [`TimedLap::off_pace`]: crate::correction::TimedLap::off_pace
///
/// Decisions:
/// - Best laps: a lap must be strictly faster than the best so far.
///   [`Announcement::PersonalBest`] and [`Announcement::FastestLap`] are
///   judged independently; a lap that is both gets both.
/// - A lap whose time says nothing about the driving, such as one completed
///   rolling out ([`TimedLap::off_pace`]), is not announced with its time,
///   and is no best lap; it may take the lead.
/// - Lead: follows the standings of [`Race`] exactly, so the announcement
///   always matches what the displays show. Drawing level on laps does not
///   take the lead (whoever completed that many laps first stays ahead);
///   a dead heat to the millisecond goes to the lower lane, as in the
///   standings. The first lane to complete a lap becomes leader silently.
/// - Final lap: a lane is on its final lap when completing its running lap
///   can end its race. With [`FinishRule::EachDriver`] that is lap n of an
///   n-lap race, or any lap once a time race's clock has run out. With
///   [`FinishRule::AfterLeader`] it is, until someone finishes, a lane on
///   the leader's lap count when that lap can reach the goal (so a lane
///   that could still snatch the win is included), and every other lane
///   once the first lane has finished. Each lane's final lap is announced
///   once. In a one-lap race every lane is on its final lap at the start.
///   A pass that only starts timing (on a grid before the line, or after a
///   pause that restarts the running lap) is not visible here, so the final
///   lap may be announced one pass early in those cases.
/// - Fuel: each reminder level once, until the tank was refilled above it.
///   An empty tank is announced at every lap a lane completes on it, also
///   one that does not count, until the car has refuelled; not at a pass
///   that is rejected for another reason, and not once the lane finished.
/// - Tires: each reminder level once, until the tires were changed, and
///   wearing below the worn level once; each change of tires; not once
///   the lane finished.
/// - Rain: each warning, and rain beginning and ending, with the moment
///   they happened ([`Announcement::at`]), which may be a little before
///   they were noticed.
#[derive(Debug, Clone)]
pub struct Announcer {
    mode: RaceMode,
    finish_rule: FinishRule,
    /// Whether it is a knock-out race.
    knockout: bool,
    /// Whether it ends with the metre lap: no lap is driven after the time.
    metre_lap: bool,
    state: RaceState,
    /// What was last seen of each lane, in lane order.
    lanes: Vec<SeenLane>,
    leader: Option<usize>,
    fastest_lap: Option<Duration>,
    time_up: bool,
    sim: SimWatch,
    /// How many knock-out events were seen.
    knockouts: usize,
}

#[derive(Debug, Clone, Copy, Default)]
struct SeenLane {
    laps: usize,
    best_lap: Option<Duration>,
    finished: bool,
    final_lap_announced: bool,
    fuel: FuelWatch,
}

impl Announcer {
    /// An announcer for a race that has just started.
    pub fn start(race: &Race) -> (Self, Vec<Announcement>) {
        Self::begin(race, Announcement::RaceStarted)
    }

    /// An announcer for a race that race control has just restarted: a
    /// new race in place of the one thrown away.
    pub fn restart(race: &Race) -> (Self, Vec<Announcement>) {
        Self::begin(race, Announcement::RaceRestarted)
    }

    fn begin(race: &Race, first: Announcement) -> (Self, Vec<Announcement>) {
        let standings = race.standings();
        let mut announcer = Self {
            mode: race.rules().mode,
            finish_rule: race.rules().finish_rule,
            knockout: race.rules().knockout.is_some(),
            metre_lap: race.rules().ends_with_metre_lap(),
            state: race.state(),
            lanes: vec![SeenLane::default(); standings.len()],
            leader: None,
            fastest_lap: None,
            time_up: false,
            sim: SimWatch::default(),
            knockouts: 0,
        };
        let mut events = vec![first];
        announcer.final_laps(race, &by_lane(&standings), &mut events);
        (announcer, events)
    }

    /// The race is thrown away; nothing is observed after this.
    pub fn discard(self) -> Vec<Announcement> {
        vec![Announcement::RaceDiscarded]
    }

    /// What happened in `race` since the last call, at controller time `now`.
    pub fn observe(&mut self, race: &Race, now: Timestamp) -> Vec<Announcement> {
        let mut events = Vec::new();
        let was = self.state;
        let state = race.state();
        self.state = state;
        if was == RaceState::Over {
            return events;
        }
        if !self.time_up && self.time_is_up(race, now) {
            self.time_up = true;
            events.push(Announcement::TimeUp);
        }
        if was == RaceState::Paused && state == RaceState::Running {
            events.push(Announcement::RaceResumed);
        }
        let standings = race.standings();
        let lanes = by_lane(&standings);
        self.laps(race, &lanes, &mut events);
        // The metre laps entered, also at an early end, name the winner, not
        // a new leader.
        let entered = state == RaceState::Over && standings.iter().any(|s| s.metre_lap.is_some());
        if !entered && (was != RaceState::TimeUp || state == RaceState::TimeUp) {
            self.lead(race, &standings, &mut events);
        }
        self.finishes(&standings, &lanes, &mut events);
        self.fuel(race, now, &mut events);
        let finished: Vec<bool> = self.lanes.iter().map(|lane| lane.finished).collect();
        let done = |lane: usize| finished.get(lane).copied().unwrap_or(false);
        self.sim.observe(race, now, done, &mut events);
        self.knockouts(race, &mut events);
        if state != RaceState::Over {
            self.final_laps(race, &lanes, &mut events);
        }
        if was == RaceState::Running && state == RaceState::Paused {
            events.push(Announcement::RacePaused);
        }
        if state == RaceState::Over {
            events.push(Announcement::RaceOver {
                winner: leader(race, &standings),
            });
        }
        events
    }

    fn knockouts(&mut self, race: &Race, events: &mut Vec<Announcement>) {
        let log = race.knockout_log();
        for event in log.get(self.knockouts..).unwrap_or_default() {
            events.push(match *event {
                KnockoutEvent::Warning { lane, at, .. } => {
                    Announcement::KnockoutWarning { lane, at }
                }
                KnockoutEvent::Out(knockout) => Announcement::KnockedOut {
                    lane: knockout.lane,
                    at: knockout.at,
                },
            });
        }
        self.knockouts = log.len();
    }

    fn time_is_up(&self, race: &Race, now: Timestamp) -> bool {
        if self.knockout {
            return false;
        }
        match self.mode {
            RaceMode::Laps(_) => false,
            // Race control may have ended the time of a heat early.
            RaceMode::Time(duration) => {
                race.state() == RaceState::TimeUp || race.elapsed(now) >= duration
            }
        }
    }

    fn laps(&mut self, race: &Race, lanes: &[&Standing], events: &mut Vec<Announcement>) {
        for standing in lanes {
            let Some(seen) = self.lanes.get_mut(standing.lane) else {
                continue;
            };
            if standing.laps <= seen.laps {
                continue;
            }
            let lane = standing.lane;
            if let Some(time) = standing.last_lap.filter(|_| !race.last_lap_off_pace(lane)) {
                events.push(Announcement::LapCompleted {
                    lane,
                    lap: standing.laps,
                    time,
                });
                if seen.best_lap.is_some_and(|best| time < best) {
                    events.push(Announcement::PersonalBest { lane, time });
                }
                if self.fastest_lap.is_some_and(|fastest| time < fastest) {
                    events.push(Announcement::FastestLap { lane, time });
                }
                self.fastest_lap = Some(self.fastest_lap.map_or(time, |f| f.min(time)));
            }
            seen.laps = standing.laps;
            seen.best_lap = standing.best_lap;
        }
    }

    fn lead(&mut self, race: &Race, standings: &[Standing], events: &mut Vec<Announcement>) {
        let leader = leader(race, standings);
        if let (Some(old), Some(new)) = (self.leader, leader)
            && old != new
        {
            events.push(Announcement::LeadChange { lane: new });
        }
        self.leader = leader;
    }

    fn finishes(
        &mut self,
        standings: &[Standing],
        lanes: &[&Standing],
        events: &mut Vec<Announcement>,
    ) {
        for standing in lanes {
            let Some(seen) = self.lanes.get_mut(standing.lane) else {
                continue;
            };
            if standing.finished && !seen.finished {
                seen.finished = true;
                let position = standings
                    .iter()
                    .position(|s| s.lane == standing.lane)
                    .map_or(0, |index| index + 1);
                events.push(Announcement::Finished {
                    lane: standing.lane,
                    position,
                });
            }
        }
    }

    fn fuel(&mut self, race: &Race, now: Timestamp, events: &mut Vec<Announcement>) {
        for (lane, seen) in self.lanes.iter_mut().enumerate() {
            let Some(gauge) = race.fuel(lane, now) else {
                continue;
            };
            let notice = seen.fuel.see(&gauge);
            if !seen.finished {
                events.extend(notice.map(|notice| fuel_announcement(lane, notice)));
            }
        }
    }

    fn final_laps(&mut self, race: &Race, lanes: &[&Standing], events: &mut Vec<Announcement>) {
        // A knock-out race has no final lap but the one that ends it, and
        // one ending with the metre lap none after the time.
        if self.knockout || self.metre_lap {
            return;
        }
        let someone_finished = lanes.iter().any(|s| s.finished);
        // Nobody drives on a lane left out, and the disqualified no more.
        let driving: Vec<&&Standing> = lanes
            .iter()
            .filter(|s| !s.disqualified && !race.left_out(s.lane))
            .collect();
        let most_laps = driving.iter().map(|s| s.laps).max().unwrap_or(0);
        for standing in driving {
            let goal_next_pass = match self.mode {
                RaceMode::Laps(laps) => standing.laps + 1 >= laps,
                RaceMode::Time(_) => self.time_up,
            };
            let on_final_lap = match self.finish_rule {
                FinishRule::EachDriver => goal_next_pass,
                FinishRule::AfterLeader => {
                    someone_finished || (goal_next_pass && standing.laps == most_laps)
                }
            };
            let Some(seen) = self.lanes.get_mut(standing.lane) else {
                continue;
            };
            if on_final_lap && !standing.finished && !seen.final_lap_announced {
                seen.final_lap_announced = true;
                events.push(Announcement::FinalLap {
                    lane: standing.lane,
                });
            }
        }
    }
}

/// What `notice` about the tank of `lane` is announced as.
pub(crate) fn fuel_announcement(lane: usize, notice: FuelNotice) -> Announcement {
    match notice {
        FuelNotice::Reminder(percent) => Announcement::FuelLow { lane, percent },
        FuelNotice::Empty { again } => Announcement::FuelEmpty { lane, again },
    }
}

/// The standings in lane order.
fn by_lane(standings: &[Standing]) -> Vec<&Standing> {
    let mut lanes: Vec<&Standing> = standings.iter().collect();
    lanes.sort_by_key(|s| s.lane);
    lanes
}

/// The lane leading the standings, once anyone has completed a lap;
/// never a lane nobody drives on.
fn leader(race: &Race, standings: &[Standing]) -> Option<usize> {
    standings
        .iter()
        .find(|s| !race.left_out(s.lane))
        .filter(|s| s.laps > 0)
        .map(|s| s.lane)
}

#[cfg(test)]
mod tests {
    use super::Announcement::*;
    use super::*;
    use crate::lap::FirstPass;
    use crate::race::{
        FinishRule, LaneSettings, PauseRules, RaceClockOnPause, RaceMode, RaceRules,
        RunningLapOnPause, TrackSettings,
    };

    const MIN_LAP: Duration = Duration::from_millis(1_500);
    const START: Timestamp = Timestamp::from_millis(10_000);
    const MINUTE: Duration = Duration::from_secs(60);

    const CONTINUE: PauseRules = PauseRules {
        running_lap: RunningLapOnPause::Continue,
        race_clock: RaceClockOnPause::Runs,
    };

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// `millis` after the start signal.
    fn t(millis: u64) -> Timestamp {
        START + ms(millis)
    }

    fn rules(mode: RaceMode, finish_rule: FinishRule, pause: PauseRules) -> RaceRules {
        RaceRules {
            driving_style: None,
            tires: None,
            rain: None,
            stop_and_go: Default::default(),
            ranking: Default::default(),
            knockout: None,
            mode,
            finish_rule,
            time_end: Default::default(),
            pause,
            fuel: None,
        }
    }

    fn track(lanes: usize) -> TrackSettings {
        TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(MIN_LAP); lanes],
        }
    }

    /// A race under test together with its announcer.
    struct Fixture {
        race: Race,
        announcer: Announcer,
    }

    impl Fixture {
        fn with_rules(lanes: usize, rules: RaceRules) -> (Self, Vec<Announcement>) {
            Self::with_track(track(lanes), rules)
        }

        fn with_track(track: TrackSettings, rules: RaceRules) -> (Self, Vec<Announcement>) {
            let race = Race::start(track, rules, START);
            let (announcer, events) = Announcer::start(&race);
            (Self { race, announcer }, events)
        }

        /// A lap race on a grid before the line: first passes start timing.
        fn timing_on_first_pass(lanes: usize) -> Self {
            let mut track = track(lanes);
            track.first_pass = FirstPass::StartsTiming;
            let rules = rules(RaceMode::Laps(10), FinishRule::EachDriver, CONTINUE);
            Self::with_track(track, rules).0
        }

        fn new(lanes: usize, mode: RaceMode, finish_rule: FinishRule) -> Self {
            Self::with_rules(lanes, rules(mode, finish_rule, CONTINUE)).0
        }

        fn pass(&mut self, lane: usize, millis: u64) -> Vec<Announcement> {
            self.race.record(lane, t(millis));
            self.tick(millis)
        }

        fn passes(&mut self, passes: &[(usize, u64)]) {
            for &(lane, millis) in passes {
                self.pass(lane, millis);
            }
        }

        fn tick(&mut self, millis: u64) -> Vec<Announcement> {
            self.announcer.observe(&self.race, t(millis))
        }

        fn pause(&mut self, millis: u64) -> Vec<Announcement> {
            let _ = self.race.pause(t(millis));
            self.tick(millis)
        }

        fn resume(&mut self, millis: u64) -> Vec<Announcement> {
            let _ = self.race.resume(t(millis));
            self.tick(millis)
        }

        fn end(&mut self, millis: u64) -> Vec<Announcement> {
            let _ = self.race.end(t(millis));
            self.tick(millis)
        }
    }

    fn lap(lane: usize, lap: usize, millis: u64) -> Announcement {
        LapCompleted {
            lane,
            lap,
            time: ms(millis),
        }
    }

    // Race control

    #[test]
    fn starting_announces_the_start() {
        let (_, events) = Fixture::with_rules(
            2,
            rules(RaceMode::Laps(10), FinishRule::EachDriver, CONTINUE),
        );
        assert_eq!(events, [RaceStarted]);
    }

    #[test]
    fn nothing_new_announces_nothing() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(f.tick(1_000), []);
        f.pass(0, 4_000);
        assert_eq!(f.tick(4_100), []);
    }

    #[test]
    fn restarting_announces_the_restart_instead_of_the_start() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        f.pass(0, 4_000);
        let rules = rules(RaceMode::Laps(10), FinishRule::EachDriver, CONTINUE);
        let race = Race::start(track(2), rules, t(20_000));
        let (mut announcer, events) = Announcer::restart(&race);
        assert_eq!(events, [RaceRestarted]);
        assert_eq!(announcer.observe(&race, t(20_100)), []);
    }

    #[test]
    fn discarding_announces_the_discard() {
        let f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(f.announcer.discard(), [RaceDiscarded]);
    }

    #[test]
    fn pausing_and_resuming_are_announced_once() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(f.pause(2_000), [RacePaused]);
        assert_eq!(f.pause(2_500), [], "a second pause is refused");
        assert_eq!(f.tick(3_000), []);
        assert_eq!(f.resume(5_000), [RaceResumed]);
        assert_eq!(f.resume(5_500), [], "a second resume is refused");
    }

    #[test]
    fn passes_during_a_pause_announce_nothing() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        f.pause(2_000);
        assert_eq!(f.pass(0, 4_000), []);
        f.resume(6_000);
        assert_eq!(f.pass(0, 8_000), [lap(0, 1, 8_000)]);
    }

    #[test]
    fn ending_the_race_announces_the_leader_as_winner() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        f.passes(&[(1, 4_000), (0, 4_500)]);
        assert_eq!(f.end(6_000), [RaceOver { winner: Some(1) }]);
        assert_eq!(f.tick(7_000), []);
        assert_eq!(f.pass(0, 9_000), []);
    }

    #[test]
    fn ending_a_race_without_laps_has_no_winner() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(f.end(3_000), [RaceOver { winner: None }]);
    }

    #[test]
    fn ending_a_paused_race_only_announces_the_end() {
        let mut f = Fixture::new(1, RaceMode::Laps(10), FinishRule::EachDriver);
        f.pass(0, 4_000);
        f.pause(5_000);
        assert_eq!(f.end(6_000), [RaceOver { winner: Some(0) }]);
    }

    // Laps

    #[test]
    fn completed_laps_are_announced_with_number_and_time() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(f.pass(0, 4_000), [lap(0, 1, 4_000)]);
        assert_eq!(f.pass(1, 4_500), [lap(1, 1, 4_500)]);
        assert_eq!(f.pass(0, 8_000), [lap(0, 2, 4_000)]);
        assert_eq!(f.pass(1, 9_000), [lap(1, 2, 4_500)]);
    }

    #[test]
    fn a_pass_that_only_starts_timing_announces_nothing() {
        let mut f = Fixture::timing_on_first_pass(1);
        assert_eq!(f.pass(0, 300), []);
        assert_eq!(f.pass(0, 4_300), [lap(0, 1, 4_000)]);
    }

    #[test]
    fn rejected_passes_announce_nothing() {
        let mut f = Fixture::new(2, RaceMode::Laps(1), FinishRule::EachDriver);
        assert_eq!(f.pass(0, 200), [], "too soon");
        assert_eq!(f.pass(5, 4_000), [], "unknown lane");
        f.pass(0, 4_000);
        assert_eq!(f.pass(0, 8_000), [], "already finished");
    }

    // Best laps

    #[test]
    fn first_lap_of_the_race_is_no_best_lap() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(f.pass(0, 4_000), [lap(0, 1, 4_000)]);
    }

    #[test]
    fn beating_the_own_best_lap_is_a_personal_best() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        f.passes(&[(1, 3_000), (1, 6_000), (0, 5_000)]);
        assert_eq!(
            f.pass(0, 9_500),
            [
                lap(0, 2, 4_500),
                PersonalBest {
                    lane: 0,
                    time: ms(4_500)
                }
            ]
        );
    }

    #[test]
    fn equalling_or_missing_a_best_lap_is_no_best_lap() {
        let mut f = Fixture::new(1, RaceMode::Laps(10), FinishRule::EachDriver);
        f.pass(0, 4_000);
        assert_eq!(f.pass(0, 8_000), [lap(0, 2, 4_000)]);
        assert_eq!(f.pass(0, 12_100), [lap(0, 3, 4_100)]);
    }

    #[test]
    fn beating_every_lane_is_the_fastest_lap_even_on_a_first_lap() {
        let mut f = Fixture::timing_on_first_pass(2);
        f.passes(&[(0, 100), (1, 500), (0, 4_100)]);
        assert_eq!(
            f.pass(1, 4_300),
            [
                lap(1, 1, 3_800),
                FastestLap {
                    lane: 1,
                    time: ms(3_800)
                }
            ]
        );
    }

    #[test]
    fn a_lap_that_is_both_bests_announces_both() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        f.passes(&[(0, 4_000), (1, 4_200)]);
        assert_eq!(
            f.pass(0, 7_900),
            [
                lap(0, 2, 3_900),
                PersonalBest {
                    lane: 0,
                    time: ms(3_900)
                },
                FastestLap {
                    lane: 0,
                    time: ms(3_900)
                }
            ]
        );
        // The other lane must now beat 3.9 s for the fastest lap.
        assert_eq!(
            f.pass(1, 8_200),
            [
                lap(1, 2, 4_000),
                PersonalBest {
                    lane: 1,
                    time: ms(4_000)
                }
            ]
        );
    }

    // Lead

    #[test]
    fn the_first_leader_is_no_lead_change() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(f.pass(1, 4_000), [lap(1, 1, 4_000)]);
        assert_eq!(f.pass(1, 8_000), [lap(1, 2, 4_000)]);
    }

    #[test]
    fn crossing_the_line_first_on_the_same_lap_takes_the_lead() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        // Both on lap 1, lane 1 half a second behind ...
        f.passes(&[(0, 3_000), (1, 3_500)]);
        // ... then lane 1 completes lap 2 first.
        assert_eq!(f.pass(1, 7_400), [lap(1, 2, 3_900), LeadChange { lane: 1 }]);
        assert_eq!(f.pass(0, 7_500), [lap(0, 2, 4_500)]);
    }

    #[test]
    fn making_up_laps_takes_the_lead() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        f.passes(&[(0, 4_000), (0, 8_000), (0, 12_000)]);
        f.passes(&[(1, 4_500), (1, 8_500)]);
        // Level on laps but later across the line: no lead change.
        assert_eq!(f.pass(1, 12_500), [lap(1, 3, 4_000)]);
        assert_eq!(
            f.pass(1, 16_500),
            [lap(1, 4, 4_000), LeadChange { lane: 1 }]
        );
    }

    #[test]
    fn a_dead_heat_follows_the_standings() {
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        f.passes(&[(1, 4_000), (1, 8_000)]);
        f.pass(0, 4_000);
        // Both complete lap 2 at the same millisecond: lane order decides,
        // as in the standings.
        assert_eq!(f.pass(0, 8_000), [lap(0, 2, 4_000), LeadChange { lane: 0 }]);
        assert_eq!(f.race.standings()[0].lane, 0);
    }

    // Lap race: final lap and finish

    #[test]
    fn each_driver_lap_race_announces_each_final_lap_and_finish() {
        let mut f = Fixture::new(2, RaceMode::Laps(3), FinishRule::EachDriver);
        f.passes(&[(0, 4_000), (1, 4_500)]);
        assert_eq!(f.pass(0, 8_000), [lap(0, 2, 4_000), FinalLap { lane: 0 }]);
        assert_eq!(f.pass(1, 9_000), [lap(1, 2, 4_500), FinalLap { lane: 1 }]);
        assert_eq!(
            f.pass(0, 12_000),
            [
                lap(0, 3, 4_000),
                Finished {
                    lane: 0,
                    position: 1
                }
            ]
        );
        assert_eq!(
            f.pass(1, 13_500),
            [
                lap(1, 3, 4_500),
                Finished {
                    lane: 1,
                    position: 2
                },
                RaceOver { winner: Some(0) }
            ]
        );
    }

    #[test]
    fn nobody_disqualified_or_on_a_lane_left_out_is_on_the_final_lap() {
        let mut f = Fixture::new(4, RaceMode::Laps(3), FinishRule::AfterLeader);
        f.race.leave_out(3);
        f.passes(&[(0, 4_000), (1, 4_500), (2, 5_000), (0, 8_000)]);
        f.race
            .penalize(2, crate::penalty::Penalty::Disqualified, t(8_500))
            .unwrap();
        f.tick(8_500);
        assert_eq!(
            f.pass(0, 12_000),
            [
                lap(0, 3, 4_000),
                Finished {
                    lane: 0,
                    position: 1
                },
                FinalLap { lane: 1 }
            ]
        );
        let mut f = Fixture::new(2, RaceMode::Time(ms(10_000)), FinishRule::EachDriver);
        f.race.leave_out(1);
        assert_eq!(f.tick(10_000), [TimeUp, FinalLap { lane: 0 }]);
    }

    #[test]
    fn a_car_on_a_lane_left_out_is_never_announced_as_leader_or_winner() {
        let mut f = Fixture::new(3, RaceMode::Laps(3), FinishRule::AfterLeader);
        f.race.leave_out(2);
        f.passes(&[(2, 2_000), (2, 4_000)]);
        assert_eq!(f.pass(0, 4_500), [lap(0, 1, 4_500)]);
        assert_eq!(f.pass(1, 5_000), [lap(1, 1, 5_000)]);
        assert_eq!(f.pass(2, 6_000), [lap(2, 3, 2_000)]);
        // Lane 0 leads those who drive, on their final lap.
        assert_eq!(f.pass(0, 9_000), [lap(0, 2, 4_500), FinalLap { lane: 0 }]);
        assert_eq!(f.pass(1, 10_000), [lap(1, 2, 5_000), FinalLap { lane: 1 }]);
        assert_eq!(
            f.pass(1, 13_000),
            [
                lap(1, 3, 3_000),
                PersonalBest {
                    lane: 1,
                    time: ms(3_000)
                },
                LeadChange { lane: 1 },
                Finished {
                    lane: 1,
                    position: 1
                }
            ]
        );
        assert_eq!(
            f.pass(0, 13_500),
            [
                lap(0, 3, 4_500),
                Finished {
                    lane: 0,
                    position: 2
                },
                RaceOver { winner: Some(1) }
            ]
        );
        // A car alone on a lane left out wins nothing.
        let mut f = Fixture::new(2, RaceMode::Laps(10), FinishRule::EachDriver);
        f.race.leave_out(1);
        f.pass(1, 4_000);
        assert_eq!(f.end(5_000), [RaceOver { winner: None }]);
    }

    #[test]
    fn a_one_lap_race_is_on_its_final_lap_from_the_start() {
        for finish_rule in [FinishRule::EachDriver, FinishRule::AfterLeader] {
            let (_, events) =
                Fixture::with_rules(2, rules(RaceMode::Laps(1), finish_rule, CONTINUE));
            assert_eq!(
                events,
                [RaceStarted, FinalLap { lane: 0 }, FinalLap { lane: 1 }],
                "{finish_rule:?}"
            );
        }
    }

    #[test]
    fn after_leader_lap_race_puts_everyone_on_the_final_lap_when_the_leader_finishes() {
        let mut f = Fixture::new(3, RaceMode::Laps(3), FinishRule::AfterLeader);
        f.passes(&[(0, 4_000), (1, 4_500), (2, 5_000)]);
        assert_eq!(f.pass(0, 8_000), [lap(0, 2, 4_000), FinalLap { lane: 0 }]);
        // Lane 1 draws level on laps and could still win the race.
        assert_eq!(f.pass(1, 9_000), [lap(1, 2, 4_500), FinalLap { lane: 1 }]);
        assert_eq!(
            f.pass(0, 12_000),
            [
                lap(0, 3, 4_000),
                Finished {
                    lane: 0,
                    position: 1
                },
                FinalLap { lane: 2 }
            ]
        );
        assert_eq!(
            f.pass(2, 12_500),
            [
                lap(2, 2, 7_500),
                Finished {
                    lane: 2,
                    position: 3
                }
            ]
        );
        assert_eq!(
            f.pass(1, 13_500),
            [
                lap(1, 3, 4_500),
                Finished {
                    lane: 1,
                    position: 2
                },
                RaceOver { winner: Some(0) }
            ]
        );
    }

    #[test]
    fn a_finishing_lap_can_be_a_best_lap_and_take_the_lead() {
        let mut f = Fixture::new(2, RaceMode::Laps(2), FinishRule::EachDriver);
        f.passes(&[(0, 4_000), (1, 4_100)]);
        assert_eq!(
            f.pass(1, 7_900),
            [
                lap(1, 2, 3_800),
                PersonalBest {
                    lane: 1,
                    time: ms(3_800)
                },
                FastestLap {
                    lane: 1,
                    time: ms(3_800)
                },
                LeadChange { lane: 1 },
                Finished {
                    lane: 1,
                    position: 1
                }
            ]
        );
    }

    // Time race

    #[test]
    fn a_metre_lap_race_announces_time_up_and_the_winner_once_entered() {
        let mut rules = rules(RaceMode::Time(MINUTE), FinishRule::EachDriver, CONTINUE);
        rules.time_end = crate::race::TimeEnd::MetreLap;
        let (mut f, _) = Fixture::with_rules(2, rules);
        f.passes(&[(0, 30_000), (1, 31_000)]);
        f.race.advance(t(60_050));
        assert_eq!(f.tick(60_050), [TimeUp]);
        assert_eq!(f.pass(0, 63_001), []);
        assert_eq!(f.tick(70_000), []);
        f.race.enter_metre_laps(&[2, 5], t(80_000)).unwrap();
        assert_eq!(f.tick(80_000), [RaceOver { winner: Some(1) }]);
    }

    #[test]
    fn a_race_ended_early_with_its_metre_laps_announces_the_winner_alone() {
        let mut rules = rules(RaceMode::Time(MINUTE), FinishRule::EachDriver, CONTINUE);
        rules.time_end = crate::race::TimeEnd::MetreLap;
        let (mut f, _) = Fixture::with_rules(2, rules);
        f.passes(&[(0, 30_000), (1, 31_000)]);
        f.race.end_with_metre_laps(&[2, 5], t(40_000)).unwrap();
        assert_eq!(f.tick(40_000), [RaceOver { winner: Some(1) }]);
    }

    #[test]
    fn a_lap_reported_after_the_time_of_a_metre_lap_race_ran_out_may_take_the_lead() {
        let mut rules = rules(RaceMode::Time(MINUTE), FinishRule::EachDriver, CONTINUE);
        rules.time_end = crate::race::TimeEnd::MetreLap;
        let mut f = Fixture::with_rules(2, rules).0;
        f.passes(&[(0, 30_000), (1, 31_000)]);
        assert_eq!(f.tick(60_010), [TimeUp]);
        assert_eq!(
            f.pass(1, 59_990),
            [
                LapCompleted {
                    lane: 1,
                    lap: 2,
                    time: ms(28_990)
                },
                PersonalBest {
                    lane: 1,
                    time: ms(28_990)
                },
                FastestLap {
                    lane: 1,
                    time: ms(28_990)
                },
                LeadChange { lane: 1 },
            ]
        );
        assert_eq!(f.tick(60_100), []);
    }

    #[test]
    fn a_lap_completed_rolling_out_only_takes_the_lead() {
        let mut rules = rules(RaceMode::Time(MINUTE), FinishRule::EachDriver, CONTINUE);
        rules.time_end = crate::race::TimeEnd::MetreLap;
        let mut f = Fixture::with_rules(2, rules).0;
        f.passes(&[(0, 31_000), (1, 32_000)]);
        assert_eq!(f.tick(60_010), [TimeUp]);
        // Faster than any lap before, but it is no best lap.
        assert_eq!(f.pass(1, 61_000), [LeadChange { lane: 1 }]);
        // Level again, but later.
        assert_eq!(f.pass(0, 61_500), []);
        assert_eq!(f.tick(62_000), []);
    }

    #[test]
    fn each_driver_time_race_announces_time_up_and_every_final_lap() {
        let mut f = Fixture::new(2, RaceMode::Time(MINUTE), FinishRule::EachDriver);
        f.passes(&[(0, 30_000), (1, 31_000)]);
        assert_eq!(f.tick(59_999), []);
        assert_eq!(
            f.tick(60_000),
            [TimeUp, FinalLap { lane: 0 }, FinalLap { lane: 1 }]
        );
        assert_eq!(f.tick(60_100), []);
        assert_eq!(
            f.pass(0, 61_000),
            [
                lap(0, 2, 31_000),
                Finished {
                    lane: 0,
                    position: 1
                }
            ]
        );
        assert_eq!(
            f.pass(1, 62_000),
            [
                lap(1, 2, 31_000),
                Finished {
                    lane: 1,
                    position: 2
                },
                RaceOver { winner: Some(0) }
            ]
        );
    }

    #[test]
    fn time_up_and_finish_in_one_observation_skip_the_finished_final_lap() {
        let mut f = Fixture::new(2, RaceMode::Time(MINUTE), FinishRule::EachDriver);
        f.pass(0, 30_000);
        assert_eq!(
            f.pass(0, 61_000),
            [
                TimeUp,
                lap(0, 2, 31_000),
                Finished {
                    lane: 0,
                    position: 1
                },
                FinalLap { lane: 1 }
            ]
        );
    }

    #[test]
    fn after_leader_time_race_puts_lanes_on_the_leaders_lap_on_the_final_lap() {
        let mut f = Fixture::new(3, RaceMode::Time(MINUTE), FinishRule::AfterLeader);
        f.passes(&[(0, 20_000), (0, 40_000), (1, 21_000), (2, 25_000)]);
        assert_eq!(f.tick(60_000), [TimeUp, FinalLap { lane: 0 }]);
        // Lane 1 draws level with the leader and could still take the win.
        assert_eq!(f.pass(1, 60_500), [lap(1, 2, 39_500), FinalLap { lane: 1 }]);
        assert_eq!(
            f.pass(0, 61_000),
            [
                lap(0, 3, 21_000),
                Finished {
                    lane: 0,
                    position: 1
                },
                FinalLap { lane: 2 }
            ]
        );
    }

    #[test]
    fn after_leader_the_final_lap_follows_the_most_laps_of_those_still_driving() {
        let mut f = Fixture::new(3, RaceMode::Time(MINUTE), FinishRule::AfterLeader);
        f.race.leave_out(2);
        // The disqualified lane 0 and the car on the empty lane 2 have more
        // laps than lane 1, who leads those still driving.
        f.passes(&[(0, 20_000), (0, 40_000), (0, 55_000)]);
        f.passes(&[(2, 15_000), (2, 30_000), (2, 45_000)]);
        f.passes(&[(1, 21_000), (1, 42_000)]);
        f.race
            .penalize(0, crate::penalty::Penalty::Disqualified, t(56_000))
            .unwrap();
        f.tick(56_000);
        assert_eq!(f.tick(60_000), [TimeUp, FinalLap { lane: 1 }]);
    }

    #[test]
    fn time_up_waits_for_the_race_clock_when_it_stops_during_pauses() {
        let pause = PauseRules {
            race_clock: RaceClockOnPause::Stops,
            ..CONTINUE
        };
        let (mut f, _) = Fixture::with_rules(
            1,
            rules(RaceMode::Time(MINUTE), FinishRule::EachDriver, pause),
        );
        f.pause(30_000);
        assert_eq!(f.tick(60_000), []);
        f.resume(40_000);
        assert_eq!(f.tick(69_999), []);
        assert_eq!(f.tick(70_000), [TimeUp, FinalLap { lane: 0 }]);
    }

    #[test]
    fn a_lap_race_never_announces_time_up() {
        let mut f = Fixture::new(1, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(f.tick(3_600_000), []);
    }

    // Audience

    #[test]
    fn lane_events_name_their_lane_and_race_events_name_none() {
        let general = [
            RaceStarted,
            RaceRestarted,
            RacePaused,
            RaceResumed,
            RaceDiscarded,
            TimeUp,
            RaceOver { winner: Some(1) },
        ];
        for event in general {
            assert_eq!(event.lane(), None, "{event:?}");
        }
        let per_lane = [
            lap(2, 1, 4_000),
            PersonalBest {
                lane: 2,
                time: ms(1),
            },
            FastestLap {
                lane: 2,
                time: ms(1),
            },
            LeadChange { lane: 2 },
            FinalLap { lane: 2 },
            Finished {
                lane: 2,
                position: 1,
            },
        ];
        for event in per_lane {
            assert_eq!(event.lane(), Some(2), "{event:?}");
        }
    }

    fn fuel_race() -> Race {
        fuel_race_with(crate::fuel::EmptyTank::LapsDoNotCount)
    }

    fn fuel_race_with(empty_tank: crate::fuel::EmptyTank) -> Race {
        let mut rules = rules(RaceMode::Laps(100), FinishRule::EachDriver, CONTINUE);
        rules.fuel = Some(crate::fuel::FuelRules {
            consumption_per_lap: 30.0,
            low_level: 20.0,
            reminders: vec![20, 10, 5],
            refuelling: crate::fuel::Refuelling::Full,
            delay: ms(1_000),
            empty_tank,
            carry_between_heats: true,
        });
        Race::start(track(1), rules, START)
    }

    /// What `announcer` makes of the fuel after a pass of lane 0 at
    /// `millis`, looking twice, and of leaving start/finish `stood` later.
    fn fuel_events(
        race: &mut Race,
        announcer: &mut Announcer,
        millis: u64,
        stood: u64,
    ) -> Vec<Announcement> {
        race.record(0, t(millis));
        let mut events = announcer.observe(race, t(millis));
        events.extend(announcer.observe(race, t(millis)));
        race.leave(0, t(millis + stood));
        events.extend(announcer.observe(race, t(millis + stood)));
        events.retain(|e| {
            matches!(
                e,
                Announcement::FuelLow { .. } | Announcement::FuelEmpty { .. }
            )
        });
        events
    }

    const RAN_EMPTY: Announcement = Announcement::FuelEmpty {
        lane: 0,
        again: false,
    };
    const STILL_EMPTY: Announcement = Announcement::FuelEmpty {
        lane: 0,
        again: true,
    };

    #[test]
    fn an_empty_tank_is_announced_at_every_lap_under_both_rules() {
        use crate::fuel::EmptyTank;
        for (rule, laps) in [
            (EmptyTank::LapsDoNotCount, 4),
            (EmptyTank::Penalty(ms(5_000)), 6),
        ] {
            let mut race = fuel_race_with(rule);
            let (mut a, _) = Announcer::start(&race);
            for lap in 1..=3 {
                fuel_events(&mut race, &mut a, lap * 4_000, 10);
            }
            assert_eq!(fuel_events(&mut race, &mut a, 16_000, 10), [RAN_EMPTY]);
            assert_eq!(fuel_events(&mut race, &mut a, 20_000, 10), [STILL_EMPTY]);
            // Contact bounce and a pass too soon are no laps.
            assert_eq!(fuel_events(&mut race, &mut a, 20_020, 10), []);
            assert_eq!(fuel_events(&mut race, &mut a, 20_500, 10), []);
            // Nor is a pass during a pause.
            race.pause(t(21_000)).unwrap();
            assert_eq!(fuel_events(&mut race, &mut a, 23_000, 10), []);
            race.resume(t(23_500)).unwrap();
            assert_eq!(fuel_events(&mut race, &mut a, 26_000, 10), [STILL_EMPTY]);
            assert_eq!(race.standings()[0].laps, laps, "{rule:?}");
            // The pass that brings it to refuel still is a lap; then quiet.
            assert_eq!(fuel_events(&mut race, &mut a, 30_000, 2_000), [STILL_EMPTY]);
            assert_eq!(fuel_events(&mut race, &mut a, 36_000, 10), []);
            assert_eq!(fuel_events(&mut race, &mut a, 40_000, 10), []);
            assert_eq!(fuel_events(&mut race, &mut a, 44_000, 10).len(), 1); // low
            assert_eq!(fuel_events(&mut race, &mut a, 48_000, 10), [RAN_EMPTY]);
            assert_eq!(fuel_events(&mut race, &mut a, 52_000, 10), [STILL_EMPTY]);
        }
    }

    #[test]
    fn an_empty_tank_is_not_announced_from_the_finish_on() {
        let penalty = crate::fuel::EmptyTank::Penalty(ms(5_000));
        let mut rules = fuel_race_with(penalty).rules().clone();
        rules.mode = RaceMode::Laps(6);
        let mut race = Race::start(track(2), rules, START);
        let (mut a, _) = Announcer::start(&race);
        for lap in 1..=4 {
            fuel_events(&mut race, &mut a, lap * 4_000, 10);
        }
        assert_eq!(fuel_events(&mut race, &mut a, 20_000, 10), [STILL_EMPTY]);
        assert_eq!(fuel_events(&mut race, &mut a, 24_000, 10), []);
        assert!(race.standings()[0].finished);
        assert_eq!(fuel_events(&mut race, &mut a, 28_000, 10), []);
    }

    #[test]
    fn a_low_tank_is_announced_once_and_an_empty_one_at_every_lap() {
        let mut race = fuel_race();
        let (mut announcer, _) = Announcer::start(&race);
        let mut fuel_events = Vec::new();
        for lap in 1..=5 {
            let at = t(lap * 4_000);
            race.record(0, at);
            race.leave(0, at + ms(10));
            fuel_events.extend(
                announcer
                    .observe(&race, at + ms(10))
                    .into_iter()
                    .filter(|e| {
                        matches!(
                            e,
                            Announcement::FuelLow { .. } | Announcement::FuelEmpty { .. }
                        )
                    }),
            );
        }
        // 70, 40, 10 (low), 0 (empty), still empty.
        assert_eq!(
            fuel_events,
            [
                Announcement::FuelLow {
                    lane: 0,
                    percent: 10
                },
                RAN_EMPTY,
                STILL_EMPTY,
            ]
        );
    }

    #[test]
    fn a_refilled_tank_can_run_low_again() {
        let mut race = fuel_race();
        let (mut announcer, _) = Announcer::start(&race);
        for lap in 1..=3 {
            race.record(0, t(lap * 4_000));
            race.leave(0, t(lap * 4_000 + 10));
        }
        announcer.observe(&race, t(12_010)); // low
        race.record(0, t(16_000));
        race.leave(0, t(18_000)); // refilled to full
        announcer.observe(&race, t(18_000));
        for lap in 5..=7 {
            race.record(0, t(lap * 4_000));
            race.leave(0, t(lap * 4_000 + 10));
        }
        let events = announcer.observe(&race, t(28_010));
        assert!(events.contains(&Announcement::FuelLow {
            lane: 0,
            percent: 10
        }));
    }

    #[test]
    fn a_tank_low_at_the_start_is_told_after_the_first_lap() {
        let mut rules = fuel_race().rules().clone();
        rules.fuel.as_mut().unwrap().consumption_per_lap = 5.0;
        let mut race = Race::start_with_fuel(track(1), rules, START, &[18.0]);
        let (mut a, events) = Announcer::start(&race);
        assert_eq!(events, [Announcement::RaceStarted]);
        assert_eq!(a.observe(&race, t(100)), []);
        let low = |percent| Announcement::FuelLow { lane: 0, percent };
        // 13 %, 8 % and 3 % left.
        assert_eq!(fuel_events(&mut race, &mut a, 4_000, 10), [low(20)]);
        assert_eq!(fuel_events(&mut race, &mut a, 8_000, 10), [low(10)]);
        assert_eq!(fuel_events(&mut race, &mut a, 12_000, 10), [low(5)]);
        assert_eq!(fuel_events(&mut race, &mut a, 16_000, 10), [RAN_EMPTY]);
    }

    #[test]
    fn a_tank_empty_at_the_start_is_told_at_every_lap_on_it() {
        let rules = fuel_race().rules().clone();
        let mut race = Race::start_with_fuel(track(1), rules, START, &[0.0]);
        let (mut a, _) = Announcer::start(&race);
        assert_eq!(a.observe(&race, t(100)), []);
        assert_eq!(fuel_events(&mut race, &mut a, 4_000, 10), [STILL_EMPTY]);
        // Stands until the tank is full.
        assert_eq!(fuel_events(&mut race, &mut a, 8_000, 2_000), [STILL_EMPTY]);
        assert_eq!(fuel_events(&mut race, &mut a, 14_000, 10), []);
    }

    #[test]
    fn tires_and_rain_are_announced() {
        let mut rules = rules(RaceMode::Laps(100), FinishRule::EachDriver, CONTINUE);
        rules.tires = Some(crate::tires::TireRules {
            wear_per_lap: 35.0,
            reminders: vec![50],
            ..Default::default()
        });
        rules.rain = Some(crate::weather::RainRules {
            random: None,
            grid: None,
            warning: ms(10_000),
            seed: 0,
        });
        let mut race = Race::start(track(1), rules, START);
        let (mut a, _) = Announcer::start(&race);
        race.call_weather(true, t(1_000)).unwrap();
        assert_eq!(
            a.observe(&race, t(1_000)),
            [Announcement::WeatherWarning {
                rain: true,
                within: ms(10_000),
                at: t(1_000)
            }]
        );
        race.record(0, t(4_000));
        race.leave(0, t(4_010));
        race.record(0, t(8_000));
        race.leave(0, t(8_010));
        let events = a.observe(&race, t(8_010));
        assert!(events.contains(&Announcement::TiresLow {
            lane: 0,
            percent: 50
        }));
        race.record(0, t(12_000)); // 30 %, worn; it rains since 11 s
        let events = a.observe(&race, t(12_500));
        assert!(events.contains(&Announcement::WeatherChanged {
            rain: true,
            at: t(11_000)
        }));
        assert!(
            events.contains(&Announcement::TiresWorn { lane: 0 }),
            "{events:?}"
        );
        race.advance(t(17_500));
        let events = a.observe(&race, t(17_500));
        assert_eq!(
            events,
            [Announcement::TiresChanged {
                lane: 0,
                rain: true,
                at: t(17_000)
            }]
        );
        assert_eq!(events[0].at(), Some(t(17_000)));
        assert_eq!(events[0].lane(), Some(0));
    }

    #[test]
    fn tires_without_wear_announce_their_changes_only() {
        let mut rules = rules(RaceMode::Laps(100), FinishRule::EachDriver, CONTINUE);
        rules.tires = Some(crate::tires::TireRules::without_wear(ms(5_000), ms(1_000)));
        rules.rain = Some(crate::weather::RainRules {
            random: None,
            grid: None,
            warning: ms(10_000),
            seed: 0,
        });
        let mut race = Race::start(track(1), rules, START);
        let (mut a, _) = Announcer::start(&race);
        for lap in 1..=60 {
            race.record(0, t(lap * 4_000));
            race.leave(0, t(lap * 4_000 + 10));
            let events = a.observe(&race, t(lap * 4_000 + 10));
            assert!(
                !events.iter().any(|e| matches!(
                    e,
                    Announcement::TiresLow { .. } | Announcement::TiresWorn { .. }
                )),
                "{events:?}"
            );
        }
        let mut changes = |race: &Race, at: u64| -> Vec<_> {
            a.observe(race, t(at))
                .into_iter()
                .filter(|e| matches!(e, Announcement::TiresChanged { .. }))
                .collect()
        };
        // A stand on slicks while it is dry changes none.
        race.record(0, t(250_000));
        race.advance(t(300_000));
        assert_eq!(changes(&race, 300_000), []);
        // Rain in the same stand does.
        race.call_weather(true, t(300_000)).unwrap();
        race.advance(t(320_000));
        assert_eq!(
            changes(&race, 320_000),
            [Announcement::TiresChanged {
                lane: 0,
                rain: true,
                at: t(315_000)
            }]
        );
    }

    #[test]
    fn knockouts_are_announced_without_final_laps_or_time_up() {
        use crate::knockout::{KnockoutInterval, KnockoutRules};
        let mut rules = rules(RaceMode::Time(ms(1_000)), FinishRule::EachDriver, CONTINUE);
        rules.knockout = Some(KnockoutRules::new(KnockoutInterval::Laps(2)));
        let (mut f, events) = Fixture::with_rules(3, rules);
        assert_eq!(events, [RaceStarted]);
        let events = f.pass(0, 3_000);
        assert!(events.contains(&KnockoutWarning {
            lane: 2,
            at: t(3_000)
        }));
        assert!(!events.iter().any(|e| matches!(e, FinalLap { .. } | TimeUp)));
        f.pass(1, 3_100);
        f.pass(2, 3_200);
        let events = f.pass(0, 6_000);
        let out = KnockedOut {
            lane: 2,
            at: t(6_000),
        };
        assert!(events.contains(&out));
        assert_eq!(out.lane(), Some(2));
        assert_eq!(out.at(), Some(t(6_000)));
        f.pass(1, 6_100);
        let events = f.pass(0, 9_000);
        assert!(events.contains(&KnockoutWarning {
            lane: 1,
            at: t(9_000)
        }));
        f.pass(1, 9_100);
        let events = f.pass(0, 12_000);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, FinalLap { .. } | TimeUp | Finished { .. }))
        );
        assert_eq!(
            &events[events.len() - 2..],
            [
                KnockedOut {
                    lane: 1,
                    at: t(12_000)
                },
                RaceOver { winner: Some(0) }
            ]
        );
    }
}
