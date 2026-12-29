//! Qualifying: the best lap of each participant decides the grid.

use std::time::Duration;

use crate::correction::{
    Correction, CorrectionBook, CorrectionError, CorrectionId, CorrectionRecord, TimedLap,
};
use crate::heats::Seat;
use crate::lap::Rejection;
use crate::penalty::{Penalty, PenaltyBook, PenaltyError, PenaltyId, PenaltyRecord};
use crate::race::{
    ControlError, FinishRule, PauseRules, Race, RaceMode, RacePass, RaceRejection, RaceRules,
    RaceState, TrackSettings,
};
use crate::time::Timestamp;

/// Someone who qualifies. Core does not know who it is; the caller maps it
/// to a driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParticipantId(pub u32);

/// How long each participant drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingLength {
    /// A fixed time; the lap running when it is up is driven to the end and
    /// still counts, as in a time race.
    Time(Duration),
    /// A fixed number of laps.
    Laps(usize),
}

/// The rules of a qualifying, from the race profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualifyingRules {
    pub length: QualifyingLength,
    pub pause: PauseRules,
}

/// Who drives where and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QualifyingFormat {
    /// Everyone drives at the same time in a single run, each on their own
    /// lane. One entry per lane, in lane order; `None` leaves a lane empty.
    Simultaneous { lanes: Vec<Option<ParticipantId>> },
    /// Participants drive one after another on `lane` (counting from 0), in
    /// the given order, one run each.
    OneAtATime {
        lane: usize,
        order: Vec<ParticipantId>,
    },
}

/// Why a qualifying could not be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingSetupError {
    /// The track has no such lane.
    UnknownLane(usize),
    /// The participant appears more than once.
    DuplicateParticipant(ParticipantId),
}

/// Where a qualifying stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingState {
    /// No run is under way; nothing is timed until race control starts the
    /// next run.
    BetweenRuns,
    Running,
    Paused,
    /// Every run has been driven, or race control ended the qualifying.
    Over,
}

/// Why a race control command was refused during qualifying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingControlError {
    /// A run is already under way.
    RunInProgress,
    /// No run is under way.
    NoRun,
    /// Only a running run can be paused.
    NotRunning,
    /// Only a paused run can be resumed.
    NotPaused,
    /// The qualifying is over.
    Over,
}

/// What happened to a pass reported during qualifying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingPass {
    /// The first pass: timing starts, no lap is completed yet.
    Started,
    /// A lap was completed in the given time.
    Lap(Duration),
    /// The last lap was completed in the given time; this participant's
    /// run is over.
    Finished(Duration),
    /// The pass was not counted.
    Rejected(QualifyingRejection),
}

/// Why a pass was not counted during qualifying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingRejection {
    /// Rejected by the lane's timer.
    Lane(Rejection),
    /// The participant on this lane has already finished their run.
    AlreadyFinished,
    /// The run is paused.
    Paused,
    /// No run is under way.
    NoRun,
    /// Nobody qualifies on this lane in the current run, or there is no
    /// such lane.
    LaneNotInRun,
    /// The qualifying is over.
    Over,
    /// The participant on this lane is disqualified.
    Disqualified,
}

/// One row of the qualifying result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualifyingStanding {
    pub participant: ParticipantId,
    /// The lane the participant drives on, counting from 0.
    pub lane: usize,
    pub laps: usize,
    pub last_lap: Option<Duration>,
    pub best_lap: Option<Duration>,
    /// When the best lap was first set (controller time).
    pub best_lap_at: Option<Timestamp>,
    /// The participant's best laps struck by penalties; `best_lap` is the
    /// best of the rest.
    pub struck_laps: usize,
    /// The participant has driven their run to its end, which stays so
    /// while others still drive. Not while they drive or are still to
    /// come, nor when race control ended the run before.
    pub finished: bool,
    pub disqualified: bool,
}

/// One participant and what they have driven so far.
#[derive(Debug, Clone)]
struct Entry {
    participant: ParticipantId,
    lane: usize,
    /// Every lap, in order, and when it was completed.
    lap_times: Vec<Duration>,
    lap_ends: Vec<Timestamp>,
    /// When they finished their run, if they did.
    finished_at: Option<Timestamp>,
}

/// The run under way.
#[derive(Debug, Clone)]
struct Run {
    /// Indices into the entries, one per lane of `race`.
    entries: Vec<usize>,
    /// Times the run on only the lanes of its participants, as a race in
    /// which each driver finishes on their own.
    race: Race,
}

/// A qualifying session: each participant's best lap decides the grid.
///
/// Participants drive in runs that race control starts one by one; between
/// runs nothing is timed. A simultaneous qualifying has a single run with
/// everyone; one at a time has one run per participant. Within a run, laps
/// are timed with the track's minimum lap time and first-pass rule, and
/// pauses and the time limit behave as in a race in which every driver
/// finishes on their own. A run ends when all its participants have
/// finished, or early when race control ends it.
#[derive(Debug, Clone)]
pub struct Qualifying {
    track: TrackSettings,
    rules: QualifyingRules,
    /// In the given order: lane order or driving order.
    entries: Vec<Entry>,
    /// Indices into `entries` for each run, in driving order.
    runs: Vec<Vec<usize>>,
    /// The run under way, or the next to start.
    next_run: usize,
    current: Option<Run>,
    /// The run begun last, under way or driven.
    latest_run: Option<usize>,
    /// The race clock at the end of the run that ended last.
    last_run_time: Duration,
    /// Race control ended the whole qualifying.
    ended: bool,
    /// Per entry (its index stands for the lane).
    penalties: PenaltyBook,
    /// Per entry, like the penalties.
    corrections: CorrectionBook,
}

impl Qualifying {
    /// A qualifying on `track` that has not started its first run yet.
    pub fn new(
        track: TrackSettings,
        rules: QualifyingRules,
        format: QualifyingFormat,
    ) -> Result<Self, QualifyingSetupError> {
        let check_lane = |lane: usize| {
            if lane < track.lanes.len() {
                Ok(lane)
            } else {
                Err(QualifyingSetupError::UnknownLane(lane))
            }
        };
        let seats: Vec<(ParticipantId, usize)> = match &format {
            QualifyingFormat::Simultaneous { lanes } => lanes
                .iter()
                .enumerate()
                .filter_map(|(lane, p)| p.map(|p| check_lane(lane).map(|lane| (p, lane))))
                .collect::<Result<_, _>>()?,
            QualifyingFormat::OneAtATime { lane, order } => {
                let lane = check_lane(*lane)?;
                order.iter().map(|&p| (p, lane)).collect()
            }
        };
        for (i, &(participant, _)) in seats.iter().enumerate() {
            if seats[..i].iter().any(|&(p, _)| p == participant) {
                return Err(QualifyingSetupError::DuplicateParticipant(participant));
            }
        }
        let entries: Vec<Entry> = seats
            .into_iter()
            .map(|(participant, lane)| Entry {
                participant,
                lane,
                lap_times: Vec::new(),
                lap_ends: Vec::new(),
                finished_at: None,
            })
            .collect();
        let runs = match format {
            _ if entries.is_empty() => Vec::new(),
            QualifyingFormat::Simultaneous { .. } => vec![(0..entries.len()).collect()],
            QualifyingFormat::OneAtATime { .. } => (0..entries.len()).map(|i| vec![i]).collect(),
        };
        Ok(Self {
            track,
            rules,
            entries,
            runs,
            next_run: 0,
            current: None,
            latest_run: None,
            last_run_time: Duration::ZERO,
            ended: false,
            penalties: PenaltyBook::default(),
            corrections: CorrectionBook::new(),
        })
    }

    pub fn state(&self) -> QualifyingState {
        if self.is_over() {
            return QualifyingState::Over;
        }
        match self.current.as_ref().map(|run| run.race.state()) {
            None => QualifyingState::BetweenRuns,
            Some(RaceState::Paused) => QualifyingState::Paused,
            Some(_) => QualifyingState::Running,
        }
    }

    /// Whether every run has been driven or race control ended the
    /// qualifying.
    pub fn is_over(&self) -> bool {
        self.ended || self.next_run >= self.runs.len()
    }

    /// How many runs the qualifying has: one when everyone drives at once,
    /// one per participant when they drive one at a time.
    pub fn run_count(&self) -> usize {
        self.runs.len()
    }

    /// Who drives in the run under way, or in the next run between runs.
    /// Empty once the qualifying is over.
    pub fn run_participants(&self) -> Vec<ParticipantId> {
        self.current_run().map_or_else(Vec::new, |run| {
            let seats = self.seats(run);
            seats.iter().map(|seat| seat.participant).collect()
        })
    }

    /// The run under way, else the next to start; `None` once the qualifying
    /// is over. Runs count from 0 in driving order.
    pub fn current_run(&self) -> Option<usize> {
        (!self.is_over()).then_some(self.next_run)
    }

    /// The run under way, else the one driven last; `None` before the first.
    pub fn latest_run(&self) -> Option<usize> {
        self.latest_run
    }

    /// Who drives on which track lane in run `run`; nobody in one the
    /// qualifying does not have.
    pub fn seats(&self, run: usize) -> Vec<Seat> {
        self.runs.get(run).map_or_else(Vec::new, |entries| {
            entries
                .iter()
                .map(|&i| Seat {
                    lane: self.entries[i].lane,
                    participant: self.entries[i].participant,
                })
                .collect()
        })
    }

    /// The track lane `participant` drives on.
    pub fn lane_of(&self, participant: ParticipantId) -> Option<usize> {
        self.entries
            .iter()
            .find(|entry| entry.participant == participant)
            .map(|entry| entry.lane)
    }

    /// Who drives on `lane` (counting from 0) in the run under way; `None`
    /// between runs, after the qualifying and on a lane not in the run.
    pub fn participant_on(&self, lane: usize) -> Option<ParticipantId> {
        if self.is_over() {
            return None;
        }
        let run = self.current.as_ref()?;
        run.entries
            .iter()
            .map(|&i| &self.entries[i])
            .find(|entry| entry.lane == lane)
            .map(|entry| entry.participant)
    }

    /// When the participant on `lane` finished the run under way; `None`
    /// while they still drive, between runs and on a lane not in the run.
    pub fn finished_at(&self, lane: usize) -> Option<Timestamp> {
        let run = self.current.as_ref()?;
        run.entries
            .iter()
            .map(|&i| &self.entries[i])
            .find(|entry| entry.lane == lane)?
            .finished_at
    }

    /// Starts the next run with the start signal at `at` (controller time).
    pub fn start_run(&mut self, at: Timestamp) -> Result<(), QualifyingControlError> {
        match self.state() {
            QualifyingState::Over => return Err(QualifyingControlError::Over),
            QualifyingState::Running | QualifyingState::Paused => {
                return Err(QualifyingControlError::RunInProgress);
            }
            QualifyingState::BetweenRuns => {}
        }
        let entries = self.runs[self.next_run].clone();
        let track = TrackSettings {
            first_pass: self.track.first_pass,
            lanes: entries
                .iter()
                .map(|&i| self.track.lanes[self.entries[i].lane])
                .collect(),
        };
        let mode = match self.rules.length {
            QualifyingLength::Time(limit) => RaceMode::Time(limit),
            // The qualifying finishes each driver by their laps as
            // corrected, which the run's race does not know of.
            QualifyingLength::Laps(_) => RaceMode::Laps(usize::MAX),
        };
        let rules = RaceRules {
            driving_style: None,
            stop_and_go: Default::default(),
            ranking: Default::default(),
            knockout: None,
            mode,
            finish_rule: FinishRule::EachDriver,
            time_end: Default::default(),
            pause: self.rules.pause,
            fuel: None,
            tires: None,
            rain: None,
        };
        self.latest_run = Some(self.next_run);
        self.current = Some(Run {
            entries,
            race: Race::start(track, rules, at),
        });
        Ok(())
    }

    /// Pauses the run under way at `at`, e.g. for chaos. Passes are
    /// rejected until it is resumed.
    pub fn pause(&mut self, at: Timestamp) -> Result<(), QualifyingControlError> {
        // Between runs, nothing is running.
        let run = self.run_mut(QualifyingControlError::NotRunning)?;
        run.race.pause(at).map_err(map_control_error)
    }

    pub fn resume(&mut self, at: Timestamp) -> Result<(), QualifyingControlError> {
        // Between runs, nothing is paused.
        let run = self.run_mut(QualifyingControlError::NotPaused)?;
        run.race.resume(at).map_err(map_control_error)
    }

    /// Ends the run under way at `at`; its participants keep the laps they
    /// have. Ending the last run ends the qualifying.
    pub fn end_run(&mut self, at: Timestamp) -> Result<(), QualifyingControlError> {
        let run = self.run_mut(QualifyingControlError::NoRun)?;
        run.race.end(at).map_err(map_control_error)?;
        self.finish_run(at);
        Ok(())
    }

    /// The run under way, or `between_runs` as the error if there is none.
    fn run_mut(
        &mut self,
        between_runs: QualifyingControlError,
    ) -> Result<&mut Run, QualifyingControlError> {
        if self.is_over() {
            return Err(QualifyingControlError::Over);
        }
        self.current.as_mut().ok_or(between_runs)
    }

    /// Ends the whole qualifying at `at`, including the run under way.
    /// Participants who have not driven yet have no lap and come last.
    pub fn end(&mut self, at: Timestamp) -> Result<(), QualifyingControlError> {
        if self.is_over() {
            return Err(QualifyingControlError::Over);
        }
        if let Some(run) = &mut self.current {
            run.race.end(at).map_err(map_control_error)?;
            self.last_run_time = run.race.elapsed(at);
        }
        self.current = None;
        self.ended = true;
        Ok(())
    }

    /// Time of the run under way at `now`, as a race clock would show it;
    /// zero between runs.
    pub fn run_elapsed(&self, now: Timestamp) -> Duration {
        self.current
            .as_ref()
            .map_or(Duration::ZERO, |run| run.race.elapsed(now))
    }

    /// Whether the clock of the run under way runs now, see
    /// [`Race::clock_runs`]; not between runs.
    pub fn clock_runs(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|run| run.race.clock_runs())
    }

    /// Like [`Self::run_elapsed`], but once a run has ended the time at
    /// which it did, until the next one starts.
    pub fn last_run_elapsed(&self, now: Timestamp) -> Duration {
        self.current
            .as_ref()
            .map_or(self.last_run_time, |run| run.race.elapsed(now))
    }

    /// Records a pass at start/finish on `lane` (counting from 0).
    pub fn record(&mut self, lane: usize, at: Timestamp) -> QualifyingPass {
        if self.is_over() {
            return QualifyingPass::Rejected(QualifyingRejection::Over);
        }
        let Some(run) = &mut self.current else {
            return QualifyingPass::Rejected(QualifyingRejection::NoRun);
        };
        let Some(seat) = run
            .entries
            .iter()
            .position(|&i| self.entries[i].lane == lane)
        else {
            return QualifyingPass::Rejected(QualifyingRejection::LaneNotInRun);
        };
        let index = run.entries[seat];
        if self.penalties.disqualified(index) {
            return QualifyingPass::Rejected(QualifyingRejection::Disqualified);
        }
        if self.entries[index].finished_at.is_some() {
            return QualifyingPass::Rejected(QualifyingRejection::AlreadyFinished);
        }
        let (lap, finished) = match run.race.record(seat, at) {
            RacePass::Started => return QualifyingPass::Started,
            RacePass::Rejected(why) => return QualifyingPass::Rejected(map_rejection(why)),
            RacePass::Lap(lap) | RacePass::LapOffPace(lap) => (lap, false),
            RacePass::Finished(lap) => (lap, true),
        };
        let over = run.race.is_over();
        let entry = &mut self.entries[index];
        entry.lap_times.push(lap);
        entry.lap_ends.push(at);
        let finished = finished || self.reached_lap_limit(index);
        if finished {
            self.entries[index].finished_at = Some(at);
        }
        if over {
            self.finish_run(at);
        } else {
            self.finish_run_if_done(at);
        }
        if finished {
            QualifyingPass::Finished(lap)
        } else {
            QualifyingPass::Lap(lap)
        }
    }

    /// Whether entry `index` has driven the laps of a qualifying over a
    /// number of laps, as corrected.
    fn reached_lap_limit(&self, index: usize) -> bool {
        match self.rules.length {
            QualifyingLength::Laps(laps) => self.lap_count(index) >= laps,
            QualifyingLength::Time(_) => false,
        }
    }

    /// The best lap of entry `index` and when it was first set, without
    /// the best laps its penalties strike.
    fn best(&self, index: usize) -> Option<(Duration, Timestamp)> {
        let mut laps: Vec<(Duration, Timestamp)> = self
            .timed_laps(index)
            .iter()
            .map(|lap| (lap.time, lap.end))
            .collect();
        laps.sort();
        laps.get(self.penalties.laps(index)).copied()
    }

    /// Gives `penalty` to `participant` at `at`, also between runs and
    /// after the qualifying. Laps strike the participant's best laps;
    /// time penalties and stop-and-gos do not exist in qualifying.
    pub fn penalize(
        &mut self,
        participant: ParticipantId,
        penalty: Penalty,
        at: Timestamp,
    ) -> Result<PenaltyId, PenaltyError> {
        let index = self
            .entries
            .iter()
            .position(|entry| entry.participant == participant)
            .ok_or(PenaltyError::UnknownLane)?;
        if matches!(penalty, Penalty::Time(_) | Penalty::StopAndGo) {
            return Err(PenaltyError::NotAllowed);
        }
        let laps = self.lap_count(index);
        let id = self.penalties.give(index, penalty, laps, false);
        if penalty == Penalty::Disqualified {
            self.finish_run_if_done(at);
        }
        Ok(id)
    }

    /// Takes the penalty `id` back.
    pub fn revoke_penalty(&mut self, id: PenaltyId) -> Result<PenaltyRecord, PenaltyError> {
        self.penalties.revoke(id)
    }

    /// Every penalty given, with its participant, in order.
    pub fn penalties(&self) -> Vec<(ParticipantId, PenaltyRecord)> {
        self.penalties
            .records()
            .iter()
            .map(|record| (self.entries[record.lane].participant, *record))
            .collect()
    }

    /// Entry `index`'s laps as corrected, with when each was completed.
    fn timed_laps(&self, index: usize) -> Vec<TimedLap> {
        let entry = &self.entries[index];
        let timed: Vec<TimedLap> = entry
            .lap_times
            .iter()
            .zip(&entry.lap_ends)
            .map(|(&time, &end)| TimedLap::new(time, end))
            .collect();
        self.corrections.apply(index, &timed)
    }

    /// Entry `index`'s laps, corrected and with those set by hand.
    fn lap_count(&self, index: usize) -> usize {
        let timed = self.timed_laps(index).len() as i64;
        let count = timed.saturating_add(self.corrections.lap_adjustment(index));
        usize::try_from(count).unwrap_or(0)
    }

    /// Corrects the laps of `participant` at `at`, also between runs and
    /// after the qualifying. It changes the participant's laps and best
    /// lap; one that brings a driver of the run under way to the laps to
    /// drive finishes them with their last lap, and the run ends at `at`
    /// if they were the last.
    pub fn correct(
        &mut self,
        participant: ParticipantId,
        correction: Correction,
        at: Timestamp,
    ) -> Result<CorrectionId, CorrectionError> {
        let index = self
            .entries
            .iter()
            .position(|entry| entry.participant == participant)
            .ok_or(CorrectionError::UnknownLane)?;
        let laps = self.timed_laps(index);
        CorrectionBook::check(correction, &laps, self.lap_count(index) as i64, at)?;
        let id = self.corrections.give(index, correction);
        self.finish_if_corrected_to_goal(index, at);
        Ok(id)
    }

    /// Finishes entry `index` with its last lap if a correction made at
    /// `at` brought it to the laps to drive while it drives in the run
    /// under way.
    fn finish_if_corrected_to_goal(&mut self, index: usize, at: Timestamp) {
        let driving = self
            .current
            .as_ref()
            .is_some_and(|run| run.entries.contains(&index));
        if !driving
            || self.entries[index].finished_at.is_some()
            || self.penalties.disqualified(index)
            || !self.reached_lap_limit(index)
        {
            return;
        }
        let Some(last) = self.timed_laps(index).last().map(|lap| lap.end) else {
            return;
        };
        self.entries[index].finished_at = Some(last);
        self.finish_run_if_done(at.max(last));
    }

    /// Takes the correction `id` back; only the latest of its participant.
    pub fn revoke_correction(
        &mut self,
        id: CorrectionId,
    ) -> Result<CorrectionRecord, CorrectionError> {
        self.corrections.revoke(id)
    }

    /// Every correction made, with its participant, in order.
    pub fn corrections(&self) -> Vec<(ParticipantId, CorrectionRecord)> {
        self.corrections
            .records()
            .iter()
            .map(|record| (self.entries[record.lane].participant, *record))
            .collect()
    }

    /// Ends the run under way at `at` once each of its participants has
    /// finished or is disqualified.
    fn finish_run_if_done(&mut self, at: Timestamp) {
        let Some(run) = &mut self.current else {
            return;
        };
        let done = run.entries.iter().all(|&index| {
            self.entries[index].finished_at.is_some() || self.penalties.disqualified(index)
        });
        if done {
            let _ = run.race.end(at);
            self.finish_run(at);
        }
    }

    fn finish_run(&mut self, at: Timestamp) {
        self.last_run_time = self.run_elapsed(at);
        self.current = None;
        self.next_run += 1;
    }

    /// The result so far, best first: by best lap, then by who set that
    /// time first (controller time). Participants without a lap come last
    /// in their given order, which also breaks any remaining tie.
    pub fn standings(&self) -> Vec<QualifyingStanding> {
        let mut order: Vec<(usize, Option<(Duration, Timestamp)>)> =
            (0..self.entries.len()).map(|i| (i, self.best(i))).collect();
        order.sort_by_key(|&(i, best)| (self.penalties.disqualified(i), best.is_none(), best, i));
        order
            .into_iter()
            .map(|(i, best)| {
                let entry = &self.entries[i];
                QualifyingStanding {
                    participant: entry.participant,
                    lane: entry.lane,
                    laps: self.lap_count(i),
                    last_lap: self.timed_laps(i).last().map(|lap| lap.time),
                    best_lap: best.map(|(lap, _)| lap),
                    best_lap_at: best.map(|(_, at)| at),
                    struck_laps: self.penalties.laps(i),
                    finished: entry.finished_at.is_some(),
                    disqualified: self.penalties.disqualified(i),
                }
            })
            .collect()
    }

    /// The times of the laps `participant` has driven, in order, as
    /// corrected.
    pub fn lap_times(&self, participant: ParticipantId) -> Vec<Duration> {
        self.entries
            .iter()
            .position(|entry| entry.participant == participant)
            .map_or_else(Vec::new, |index| {
                self.timed_laps(index).iter().map(|lap| lap.time).collect()
            })
    }

    /// The laps `participant` has driven as timed, before any correction,
    /// each ending at the time since their first pass (a [`Timestamp`]).
    pub fn raw_laps(&self, participant: ParticipantId) -> Vec<TimedLap> {
        let Some(entry) = self.entries.iter().find(|e| e.participant == participant) else {
            return Vec::new();
        };
        let origin = entry
            .lap_times
            .first()
            .zip(entry.lap_ends.first())
            .and_then(|(&time, end)| end.since(Timestamp::from_duration(time)));
        let origin = Timestamp::from_duration(origin.unwrap_or_default());
        entry
            .lap_times
            .iter()
            .zip(&entry.lap_ends)
            .map(|(&time, end)| {
                let end = Timestamp::from_duration(end.since(origin).unwrap_or_default());
                TimedLap::new(time, end)
            })
            .collect()
    }

    /// The grid for the following race, pole position first.
    pub fn grid(&self) -> Vec<ParticipantId> {
        self.standings().iter().map(|s| s.participant).collect()
    }
}

fn map_control_error(error: ControlError) -> QualifyingControlError {
    match error {
        ControlError::NotRunning => QualifyingControlError::NotRunning,
        ControlError::NotPaused => QualifyingControlError::NotPaused,
        // Qualifying runs without rain, and its time never waits for metre
        // laps.
        ControlError::Over | ControlError::NoRain | ControlError::NotTimeUp => {
            QualifyingControlError::Over
        }
    }
}

fn map_rejection(rejection: RaceRejection) -> QualifyingRejection {
    match rejection {
        RaceRejection::Lane(why) => QualifyingRejection::Lane(why),
        RaceRejection::AlreadyFinished => QualifyingRejection::AlreadyFinished,
        RaceRejection::Paused => QualifyingRejection::Paused,
        // Qualifying runs without fuel, tires, knock-outs and a staggered
        // start, so no tank is ever empty, no tires are worn, nobody is
        // knocked out and every lane is green.
        RaceRejection::Over
        | RaceRejection::EmptyTank
        | RaceRejection::WornTires
        | RaceRejection::KnockedOut
        | RaceRejection::BeforeGreen => QualifyingRejection::Over,
        RaceRejection::UnknownLane => QualifyingRejection::LaneNotInRun,
        RaceRejection::Disqualified => QualifyingRejection::Disqualified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lap::FirstPass;
    use crate::race::{LaneSettings, RaceClockOnPause, RunningLapOnPause};

    const MIN_LAP: Duration = Duration::from_millis(1_500);
    const START: Timestamp = Timestamp::from_millis(10_000);

    const A: ParticipantId = ParticipantId(10);
    const B: ParticipantId = ParticipantId(20);
    const C: ParticipantId = ParticipantId(30);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// `millis` after `START`.
    fn t(millis: u64) -> Timestamp {
        START + ms(millis)
    }

    const CONTINUE: PauseRules = PauseRules {
        running_lap: RunningLapOnPause::Continue,
        race_clock: RaceClockOnPause::Runs,
    };

    fn track(lanes: usize) -> TrackSettings {
        TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(MIN_LAP); lanes],
        }
    }

    fn rules(length: QualifyingLength) -> QualifyingRules {
        QualifyingRules {
            length,
            pause: CONTINUE,
        }
    }

    fn simultaneous(length: QualifyingLength, lanes: &[Option<ParticipantId>]) -> Qualifying {
        let format = QualifyingFormat::Simultaneous {
            lanes: lanes.to_vec(),
        };
        let mut q = Qualifying::new(track(4), rules(length), format).unwrap();
        q.start_run(START).unwrap();
        q
    }

    /// One at a time on lane 1 of a 2-lane track; no run started yet.
    fn one_at_a_time(length: QualifyingLength, order: &[ParticipantId]) -> Qualifying {
        let format = QualifyingFormat::OneAtATime {
            lane: 1,
            order: order.to_vec(),
        };
        Qualifying::new(track(2), rules(length), format).unwrap()
    }

    #[test]
    fn tells_when_a_lane_of_the_run_finished() {
        let mut q = simultaneous(QualifyingLength::Laps(1), &[Some(A), None, Some(B)]);
        assert_eq!(q.finished_at(2), None);
        let at = START + Duration::from_secs(4);
        q.record(2, at);
        assert_eq!(q.finished_at(2), Some(at));
        assert_eq!(q.finished_at(0), None);
        assert_eq!(q.finished_at(1), None, "nobody drives there");
    }

    #[test]
    fn tells_who_drives_on_a_lane_in_the_run_under_way() {
        let q = simultaneous(QualifyingLength::Laps(3), &[Some(A), None, Some(B)]);
        assert_eq!(q.participant_on(0), Some(A));
        assert_eq!(q.participant_on(1), None);
        assert_eq!(q.participant_on(2), Some(B));

        let mut q = one_at_a_time(QualifyingLength::Laps(1), &[A, B]);
        assert_eq!(q.participant_on(1), None);
        q.start_run(START).unwrap();
        assert_eq!(q.participant_on(1), Some(A));
        assert_eq!(q.participant_on(0), None);
        q.end_run(t(1_000)).unwrap();
        q.start_run(t(2_000)).unwrap();
        assert_eq!(q.participant_on(1), Some(B));
    }

    #[test]
    fn tells_who_drives_where_in_each_run_and_which_was_the_latest() {
        let seat = |lane, participant| Seat { lane, participant };
        let q = simultaneous(QualifyingLength::Laps(3), &[Some(A), None, Some(B)]);
        assert_eq!(q.seats(0), [seat(0, A), seat(2, B)]);
        assert_eq!(q.seats(1), []);

        let mut q = one_at_a_time(QualifyingLength::Laps(1), &[A, B, C]);
        assert_eq!(
            (q.seats(0), q.seats(1)),
            (vec![seat(1, A)], vec![seat(1, B)])
        );
        assert_eq!((q.lane_of(C), q.lane_of(ParticipantId(9))), (Some(1), None));
        assert_eq!((q.latest_run(), q.current_run()), (None, Some(0)));
        q.start_run(START).unwrap();
        assert_eq!(q.latest_run(), Some(0));
        q.record(1, t(4_000));
        assert_eq!(q.latest_run(), Some(0), "between the runs the one driven");
        assert_eq!(q.current_run(), Some(1), "and the next one");
        q.start_run(t(10_000)).unwrap();
        q.end(t(12_000)).unwrap();
        assert_eq!(q.latest_run(), Some(1), "over before the last run");
        assert_eq!(q.current_run(), None);
    }

    /// Who has finished, in the given order of the participants.
    fn finished(q: &Qualifying) -> Vec<ParticipantId> {
        let mut finished: Vec<_> = q
            .standings()
            .iter()
            .filter(|s| s.finished)
            .map(|s| s.participant)
            .collect();
        finished.sort();
        finished
    }

    #[test]
    fn a_participant_has_finished_after_the_laps_to_drive() {
        let mut q = simultaneous(QualifyingLength::Laps(2), &[Some(A), Some(B)]);
        q.record(0, t(4_000));
        assert_eq!(finished(&q), []);
        q.record(0, t(8_000));
        assert_eq!(finished(&q), [A]);
        // A correction or a penalty changes the laps, not that they are done.
        q.correct(A, Correction::AdjustLaps(-1), t(8_500)).unwrap();
        q.penalize(A, Penalty::Laps(1), t(8_500)).unwrap();
        assert_eq!(finished(&q), [A]);
        // A lap set by hand counts as in a race: it finishes B with their
        // last lap, which ends the run.
        q.record(1, t(9_000));
        assert_eq!(finished(&q), [A]);
        q.correct(B, Correction::AdjustLaps(1), t(9_500)).unwrap();
        assert!(q.is_over());
        assert_eq!(finished(&q), [A, B]);
    }

    #[test]
    fn a_participant_has_finished_with_the_lap_after_the_time_is_up() {
        let time = QualifyingLength::Time(ms(10_000));
        let mut q = simultaneous(time, &[Some(A), Some(B)]);
        q.record(0, t(6_000));
        q.record(1, t(9_000));
        assert_eq!(finished(&q), []);
        q.record(0, t(12_000));
        assert_eq!(finished(&q), [A]);
        // Race control ends the run: B had not finished, as in a race.
        q.end_run(t(13_000)).unwrap();
        assert!(q.is_over());
        assert_eq!(finished(&q), [A]);
    }

    #[test]
    fn one_at_a_time_participants_stay_finished_while_later_runs_go_on() {
        let mut q = one_at_a_time(QualifyingLength::Laps(1), &[A, B, C]);
        q.start_run(START).unwrap();
        assert_eq!(finished(&q), []);
        q.record(1, t(4_000));
        assert_eq!(finished(&q), [A], "between the runs");
        q.start_run(t(10_000)).unwrap();
        assert_eq!(finished(&q), [A]);
        assert_eq!(q.finished_at(1), None, "B drives on the lane now");
        // B's run is ended by race control.
        q.end_run(t(12_000)).unwrap();
        q.start_run(t(20_000)).unwrap();
        q.record(1, t(24_000));
        assert!(q.is_over());
        assert_eq!(finished(&q), [A, C]);
    }

    #[test]
    fn ending_the_whole_qualifying_finishes_nobody() {
        let mut q = one_at_a_time(QualifyingLength::Laps(1), &[A, B, C]);
        q.start_run(START).unwrap();
        q.record(1, t(4_000));
        q.start_run(t(10_000)).unwrap();
        q.end(t(12_000)).unwrap();
        assert_eq!(finished(&q), [A]);
    }

    #[test]
    fn a_disqualification_finishes_nobody() {
        let mut q = simultaneous(QualifyingLength::Laps(1), &[Some(A), Some(B)]);
        let id = q.penalize(A, Penalty::Disqualified, t(1_000)).unwrap();
        q.record(1, t(4_000));
        assert!(q.is_over());
        assert_eq!(finished(&q), [B]);
        q.revoke_penalty(id).unwrap();
        assert_eq!(finished(&q), [B]);
    }

    fn best_laps(q: &Qualifying) -> Vec<(ParticipantId, Option<Duration>)> {
        q.standings()
            .iter()
            .map(|s| (s.participant, s.best_lap))
            .collect()
    }

    // Penalties.

    #[test]
    fn lap_penalty_strikes_the_best_laps() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A), Some(B)]);
        q.record(0, t(4_000));
        q.record(0, t(7_500)); // 3.5 s, A's best
        q.record(0, t(11_200)); // 3.7 s
        q.record(1, t(3_600)); // 3.6 s, B's best
        assert_eq!(q.penalize(A, Penalty::Laps(1), t(12_000)), Ok(PenaltyId(0)));
        assert_eq!(best_laps(&q), [(B, Some(ms(3_600))), (A, Some(ms(3_700)))]);
        let a = &q.standings()[1];
        assert_eq!((a.laps, a.struck_laps), (3, 1));
        assert_eq!(a.best_lap_at, Some(t(11_200)));
    }

    #[test]
    fn struck_laps_beyond_all_laps_leave_no_best() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A)]);
        q.record(0, t(4_000));
        q.penalize(A, Penalty::Laps(2), t(5_000)).unwrap();
        assert_eq!(best_laps(&q), [(A, None)]);
    }

    #[test]
    fn time_and_stop_and_go_do_not_exist_in_qualifying() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A)]);
        assert_eq!(
            q.penalize(A, Penalty::Time(ms(1_000)), t(1_000)),
            Err(PenaltyError::NotAllowed)
        );
        assert_eq!(
            q.penalize(A, Penalty::StopAndGo, t(1_000)),
            Err(PenaltyError::NotAllowed)
        );
        assert_eq!(
            q.penalize(C, Penalty::Laps(1), t(1_000)),
            Err(PenaltyError::UnknownLane)
        );
    }

    #[test]
    fn disqualified_participant_comes_last_and_drives_no_more() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A), Some(B)]);
        q.record(0, t(3_000));
        q.record(1, t(4_000));
        q.penalize(A, Penalty::Disqualified, t(5_000)).unwrap();
        assert_eq!(q.grid(), [B, A]);
        assert!(q.standings()[1].disqualified);
        assert_eq!(
            q.record(0, t(6_500)),
            QualifyingPass::Rejected(QualifyingRejection::Disqualified)
        );
    }

    #[test]
    fn run_ends_when_everyone_left_is_disqualified() {
        let mut q = one_at_a_time(QualifyingLength::Laps(5), &[A, B]);
        q.start_run(START).unwrap();
        q.record(1, t(4_000));
        q.penalize(A, Penalty::Disqualified, t(5_000)).unwrap();
        assert_eq!(q.state(), QualifyingState::BetweenRuns);
        assert_eq!(q.run_participants(), [B]);
    }

    #[test]
    fn penalties_can_be_given_and_taken_back_after_the_qualifying() {
        let mut q = simultaneous(QualifyingLength::Laps(1), &[Some(A), Some(B)]);
        q.record(0, t(3_000));
        q.record(1, t(4_000));
        assert!(q.is_over());
        let id = q.penalize(A, Penalty::Disqualified, t(9_000)).unwrap();
        assert_eq!(q.grid(), [B, A]);
        assert_eq!(q.penalties()[0].0, A);
        q.revoke_penalty(id).unwrap();
        assert_eq!(q.grid(), [A, B]);
    }

    #[test]
    fn corrections_change_the_laps_and_the_best_lap() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A), Some(B)]);
        q.record(0, t(4_000));
        q.record(0, t(11_000)); // 7 s: a pass was missed
        q.record(1, t(3_800));
        assert_eq!(best_laps(&q), [(B, Some(ms(3_800))), (A, Some(ms(4_000)))]);
        let id = q
            .correct(A, Correction::SplitLap { lap: 2 }, t(12_000))
            .unwrap();
        assert_eq!(best_laps(&q), [(A, Some(ms(3_500))), (B, Some(ms(3_800)))]);
        assert_eq!(q.lap_times(A), [ms(4_000), ms(3_500), ms(3_500)]);
        assert_eq!(q.standings()[0].laps, 3);
        assert_eq!(q.standings()[0].best_lap_at, Some(t(7_500)));
        assert_eq!(q.corrections()[0].0, A);
        q.revoke_correction(id).unwrap();
        assert_eq!(best_laps(&q)[0].0, B);
        assert_eq!(
            q.correct(C, Correction::AdjustLaps(1), t(12_000)),
            Err(CorrectionError::UnknownLane)
        );
        // A lap that was none goes into the next.
        q.record(1, t(7_600));
        q.correct(B, Correction::RemoveLap { lap: 1 }, t(12_000))
            .unwrap();
        assert_eq!(q.lap_times(B), [ms(7_600)]);
    }

    #[test]
    fn a_lap_struck_does_not_count_towards_the_lap_limit() {
        let mut q = simultaneous(QualifyingLength::Laps(3), &[Some(A), Some(B)]);
        q.record(0, t(4_000));
        q.record(0, t(5_600)); // a false pulse
        q.correct(A, Correction::RemoveLap { lap: 2 }, t(6_000))
            .unwrap();
        assert_eq!(q.record(0, t(8_000)), QualifyingPass::Lap(ms(2_400)));
        assert_eq!(q.finished_at(0), None);
        assert_eq!(q.record(0, t(12_000)), QualifyingPass::Finished(ms(4_000)));
        assert_eq!(q.finished_at(0), Some(t(12_000)));
    }

    #[test]
    fn a_split_lap_counts_towards_the_lap_limit() {
        let mut q = simultaneous(QualifyingLength::Laps(3), &[Some(A), Some(B)]);
        q.record(0, t(4_000));
        q.record(0, t(12_000)); // a pass was missed
        q.correct(A, Correction::SplitLap { lap: 2 }, t(13_000))
            .unwrap();
        assert_eq!(q.finished_at(0), Some(t(12_000)));
        assert!(
            q.standings()
                .iter()
                .any(|s| s.participant == A && s.finished)
        );
        // A lap beyond the limit is no longer timed.
        assert_eq!(
            q.record(0, t(14_000)),
            QualifyingPass::Rejected(QualifyingRejection::AlreadyFinished)
        );
        assert_eq!(q.lap_times(A), [ms(4_000), ms(4_000), ms(4_000)]);
        assert_eq!(q.state(), QualifyingState::Running);
    }

    #[test]
    fn a_correction_that_finishes_the_last_driver_ends_the_run_when_made() {
        let mut q = simultaneous(QualifyingLength::Laps(2), &[Some(A)]);
        q.record(0, t(4_000));
        q.correct(A, Correction::AdjustLaps(1), t(9_000)).unwrap();
        assert!(q.is_over());
        assert_eq!(q.last_run_elapsed(t(20_000)), ms(9_000));
        assert_eq!(q.standings()[0].laps, 2);
        assert!(q.standings()[0].finished);
    }

    #[test]
    fn nothing_is_timed_before_the_first_run_starts() {
        let format = QualifyingFormat::Simultaneous {
            lanes: vec![Some(A), Some(B)],
        };
        let mut q = Qualifying::new(track(2), rules(QualifyingLength::Laps(3)), format).unwrap();
        assert_eq!(q.state(), QualifyingState::BetweenRuns);
        assert_eq!(q.run_participants(), [A, B]);
        assert_eq!(
            q.record(0, t(4_000)),
            QualifyingPass::Rejected(QualifyingRejection::NoRun)
        );
        assert_eq!(q.start_run(t(5_000)), Ok(()));
        assert_eq!(q.state(), QualifyingState::Running);
        assert_eq!(q.record(0, t(9_000)), QualifyingPass::Lap(ms(4_000)));
    }

    #[test]
    fn simultaneous_everyone_drives_on_their_own_lane() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A), Some(B)]);
        assert_eq!(q.record(0, t(4_000)), QualifyingPass::Lap(ms(4_000)));
        assert_eq!(q.record(1, t(3_800)), QualifyingPass::Lap(ms(3_800)));
        let lanes: Vec<_> = q
            .standings()
            .iter()
            .map(|s| (s.participant, s.lane))
            .collect();
        assert_eq!(lanes, [(B, 1), (A, 0)]);
    }

    #[test]
    fn simultaneous_empty_lanes_are_not_timed() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[None, Some(A)]);
        assert_eq!(
            q.record(0, t(4_000)),
            QualifyingPass::Rejected(QualifyingRejection::LaneNotInRun)
        );
        // Lanes 2 and 3 of the track are left out entirely.
        assert_eq!(
            q.record(3, t(4_000)),
            QualifyingPass::Rejected(QualifyingRejection::LaneNotInRun)
        );
        assert_eq!(
            q.record(4, t(4_000)),
            QualifyingPass::Rejected(QualifyingRejection::LaneNotInRun)
        );
        assert_eq!(q.grid(), [A]);
    }

    #[test]
    fn lap_limit_the_best_lap_within_it_counts() {
        let mut q = simultaneous(QualifyingLength::Laps(3), &[Some(A)]);
        assert_eq!(q.record(0, t(4_200)), QualifyingPass::Lap(ms(4_200)));
        assert_eq!(q.record(0, t(8_100)), QualifyingPass::Lap(ms(3_900)));
        assert_eq!(q.record(0, t(12_100)), QualifyingPass::Finished(ms(4_000)));
        assert_eq!(best_laps(&q), [(A, Some(ms(3_900)))]);
        assert!(q.is_over());
        assert_eq!(
            q.record(0, t(15_000)),
            QualifyingPass::Rejected(QualifyingRejection::Over)
        );
    }

    #[test]
    fn simultaneous_the_run_lasts_until_everyone_has_finished() {
        let mut q = simultaneous(QualifyingLength::Laps(2), &[Some(A), Some(B)]);
        q.record(0, t(4_000));
        assert_eq!(q.record(0, t(8_000)), QualifyingPass::Finished(ms(4_000)));
        assert_eq!(q.state(), QualifyingState::Running);
        assert_eq!(
            q.record(0, t(12_000)),
            QualifyingPass::Rejected(QualifyingRejection::AlreadyFinished)
        );
        q.record(1, t(5_000));
        assert_eq!(q.record(1, t(8_500)), QualifyingPass::Finished(ms(3_500)));
        assert_eq!(q.state(), QualifyingState::Over);
        assert_eq!(q.grid(), [B, A]);
    }

    #[test]
    fn time_limit_laps_before_the_limit_count_as_usual() {
        let mut q = simultaneous(QualifyingLength::Time(ms(30_000)), &[Some(A)]);
        assert_eq!(q.record(0, t(29_999)), QualifyingPass::Lap(ms(29_999)));
        assert_eq!(q.state(), QualifyingState::Running);
    }

    #[test]
    fn time_limit_the_lap_running_when_time_is_up_still_counts() {
        let mut q = simultaneous(QualifyingLength::Time(ms(30_000)), &[Some(A)]);
        q.record(0, t(26_000));
        assert_eq!(q.record(0, t(29_500)), QualifyingPass::Lap(ms(3_500)));
        assert_eq!(q.record(0, t(32_800)), QualifyingPass::Finished(ms(3_300)));
        assert_eq!(best_laps(&q), [(A, Some(ms(3_300)))]);
        assert!(q.is_over());
    }

    #[test]
    fn time_limit_a_pass_exactly_when_time_is_up_finishes() {
        let mut q = simultaneous(QualifyingLength::Time(ms(30_000)), &[Some(A)]);
        assert_eq!(q.record(0, t(30_000)), QualifyingPass::Finished(ms(30_000)));
    }

    #[test]
    fn passes_sooner_than_min_lap_are_rejected() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A)]);
        q.record(0, t(4_000));
        assert_eq!(
            q.record(0, t(4_002)),
            QualifyingPass::Rejected(QualifyingRejection::Lane(Rejection::TooSoon))
        );
        assert_eq!(q.record(0, t(8_000)), QualifyingPass::Lap(ms(4_000)));
        assert_eq!(q.standings()[0].laps, 2);
    }

    #[test]
    fn min_lap_and_first_pass_come_from_the_track() {
        let mut track = track(2);
        track.first_pass = FirstPass::StartsTiming;
        track.lanes[1].min_lap = ms(5_000);
        let format = QualifyingFormat::OneAtATime {
            lane: 1,
            order: vec![A],
        };
        let mut q = Qualifying::new(track, rules(QualifyingLength::Laps(2)), format).unwrap();
        q.start_run(START).unwrap();
        assert_eq!(q.record(1, t(500)), QualifyingPass::Started);
        assert_eq!(
            q.record(1, t(4_500)),
            QualifyingPass::Rejected(QualifyingRejection::Lane(Rejection::TooSoon))
        );
        assert_eq!(q.record(1, t(5_500)), QualifyingPass::Lap(ms(5_000)));
    }

    #[test]
    fn equal_best_laps_go_to_whoever_set_the_time_first() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A), Some(B), Some(C)]);
        q.record(1, t(4_000)); // B: 4.0 s at 4.0 s
        q.record(0, t(4_100));
        q.record(0, t(8_100)); // A: 4.0 s at 8.1 s
        q.record(2, t(4_000)); // C: 4.0 s at 4.0 s, same moment as B
        assert_eq!(q.grid(), [B, C, A]);
    }

    #[test]
    fn a_repeated_best_lap_keeps_the_time_it_was_first_set() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A), Some(B)]);
        q.record(0, t(4_000)); // A: 4.0 s at 4.0 s
        q.record(1, t(4_500));
        q.record(1, t(8_500)); // B: 4.0 s at 8.5 s
        q.record(0, t(8_000)); // A: 4.0 s again
        let standing = &q.standings()[0];
        assert_eq!(standing.participant, A);
        assert_eq!(standing.best_lap_at, Some(t(4_000)));
    }

    #[test]
    fn participants_without_a_lap_come_last_in_their_given_order() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(C), Some(A), Some(B)]);
        q.record(2, t(4_000));
        assert_eq!(q.grid(), [B, C, A]);
        let none = &q.standings()[1];
        assert_eq!(
            (none.laps, none.best_lap, none.best_lap_at),
            (0, None, None)
        );
    }

    #[test]
    fn one_at_a_time_participants_drive_one_run_each_in_order() {
        let mut q = one_at_a_time(QualifyingLength::Laps(2), &[A, B]);
        assert_eq!(q.run_participants(), [A]);
        q.start_run(t(0)).unwrap();
        q.record(1, t(4_000));
        assert_eq!(q.record(1, t(8_000)), QualifyingPass::Finished(ms(4_000)));
        assert_eq!(q.state(), QualifyingState::BetweenRuns);
        assert_eq!(q.run_participants(), [B]);
        // Between runs nothing is timed.
        assert_eq!(
            q.record(1, t(12_000)),
            QualifyingPass::Rejected(QualifyingRejection::NoRun)
        );
        q.start_run(t(20_000)).unwrap();
        assert_eq!(q.record(1, t(23_800)), QualifyingPass::Lap(ms(3_800)));
        assert_eq!(q.record(1, t(27_700)), QualifyingPass::Finished(ms(3_900)));
        assert!(q.is_over());
        assert!(q.run_participants().is_empty());
        assert_eq!(q.grid(), [B, A]);
        assert!(q.standings().iter().all(|s| s.lane == 1));
        assert_eq!(q.lap_times(A), &[ms(4_000), ms(4_000)]);
        assert_eq!(q.lap_times(B), &[ms(3_800), ms(3_900)]);
        assert_eq!(q.lap_times(ParticipantId(9)), &[] as &[Duration]);
    }

    #[test]
    fn one_at_a_time_passes_on_other_lanes_are_rejected() {
        let mut q = one_at_a_time(QualifyingLength::Laps(2), &[A]);
        q.start_run(t(0)).unwrap();
        assert_eq!(
            q.record(0, t(4_000)),
            QualifyingPass::Rejected(QualifyingRejection::LaneNotInRun)
        );
        assert_eq!(q.record(1, t(4_100)), QualifyingPass::Lap(ms(4_100)));
        assert_eq!(q.standings()[0].laps, 1);
    }

    #[test]
    fn one_at_a_time_a_tie_goes_to_the_earlier_run() {
        let mut q = one_at_a_time(QualifyingLength::Laps(1), &[A, B]);
        q.start_run(t(0)).unwrap();
        q.record(1, t(4_000));
        q.start_run(t(10_000)).unwrap();
        q.record(1, t(14_000));
        assert_eq!(q.grid(), [A, B]);
    }

    #[test]
    fn one_at_a_time_each_run_has_the_same_time_limit() {
        let mut q = one_at_a_time(QualifyingLength::Time(ms(10_000)), &[A, B]);
        q.start_run(t(0)).unwrap();
        q.record(1, t(4_000));
        assert_eq!(q.record(1, t(10_500)), QualifyingPass::Finished(ms(6_500)));
        q.start_run(t(100_000)).unwrap();
        // The second run's time is counted from its own start.
        assert_eq!(q.record(1, t(109_000)), QualifyingPass::Lap(ms(9_000)));
        assert_eq!(q.run_elapsed(t(109_500)), ms(9_500));
        assert_eq!(q.record(1, t(112_000)), QualifyingPass::Finished(ms(3_000)));
        assert!(q.is_over());
    }

    #[test]
    fn race_control_can_end_a_run_early() {
        let mut q = one_at_a_time(QualifyingLength::Laps(10), &[A, B]);
        q.start_run(t(0)).unwrap();
        q.record(1, t(4_000));
        assert_eq!(q.end_run(t(6_000)), Ok(()));
        assert_eq!(q.state(), QualifyingState::BetweenRuns);
        assert_eq!(q.run_participants(), [B]);
        assert_eq!(best_laps(&q), [(A, Some(ms(4_000))), (B, None)]);
        // Ending the last run ends the qualifying.
        q.start_run(t(10_000)).unwrap();
        assert_eq!(q.end_run(t(11_000)), Ok(()));
        assert!(q.is_over());
        assert_eq!(q.grid(), [A, B]);
    }

    #[test]
    fn race_control_can_end_the_whole_qualifying() {
        let mut q = one_at_a_time(QualifyingLength::Laps(10), &[A, B, C]);
        q.start_run(t(0)).unwrap();
        q.record(1, t(4_000));
        assert_eq!(q.end(t(5_000)), Ok(()));
        assert_eq!(q.state(), QualifyingState::Over);
        assert_eq!(q.grid(), [A, B, C]);
        assert_eq!(q.end(t(6_000)), Err(QualifyingControlError::Over));
    }

    #[test]
    fn passes_during_a_pause_are_rejected() {
        let mut q = simultaneous(QualifyingLength::Laps(5), &[Some(A)]);
        assert_eq!(q.pause(t(2_000)), Ok(()));
        assert_eq!(q.state(), QualifyingState::Paused);
        assert_eq!(
            q.record(0, t(4_000)),
            QualifyingPass::Rejected(QualifyingRejection::Paused)
        );
        assert_eq!(q.resume(t(10_000)), Ok(()));
        assert_eq!(q.state(), QualifyingState::Running);
        // The running lap continued through the pause.
        assert_eq!(q.record(0, t(12_000)), QualifyingPass::Lap(ms(12_000)));
    }

    #[test]
    fn running_lap_can_restart_after_a_pause() {
        let rules = QualifyingRules {
            length: QualifyingLength::Laps(5),
            pause: PauseRules {
                running_lap: RunningLapOnPause::Restart,
                ..CONTINUE
            },
        };
        let format = QualifyingFormat::OneAtATime {
            lane: 0,
            order: vec![A],
        };
        let mut q = Qualifying::new(track(1), rules, format).unwrap();
        q.start_run(t(0)).unwrap();
        q.record(0, t(4_000));
        q.pause(t(5_000)).unwrap();
        q.resume(t(20_000)).unwrap();
        // The lap through the pause is dropped; timing starts again.
        assert_eq!(q.record(0, t(20_500)), QualifyingPass::Started);
        assert_eq!(q.record(0, t(24_000)), QualifyingPass::Lap(ms(3_500)));
        assert_eq!(best_laps(&q), [(A, Some(ms(3_500)))]);
    }

    #[test]
    fn run_clock_can_stop_during_a_pause() {
        let rules = QualifyingRules {
            length: QualifyingLength::Time(ms(30_000)),
            pause: PauseRules {
                race_clock: RaceClockOnPause::Stops,
                ..CONTINUE
            },
        };
        let format = QualifyingFormat::Simultaneous {
            lanes: vec![Some(A)],
        };
        let mut q = Qualifying::new(track(1), rules, format).unwrap();
        q.start_run(t(0)).unwrap();
        q.pause(t(10_000)).unwrap();
        assert_eq!(q.run_elapsed(t(15_000)), ms(10_000));
        q.resume(t(20_000)).unwrap();
        // 10 s of pause: the time is up at 40 s instead of 30 s.
        assert_eq!(q.record(0, t(39_000)), QualifyingPass::Lap(ms(39_000)));
        assert_eq!(q.record(0, t(41_000)), QualifyingPass::Finished(ms(2_000)));
        // The run is over; its clock stays where it ended.
        assert_eq!(q.run_elapsed(t(50_000)), Duration::ZERO);
        assert_eq!(q.last_run_elapsed(t(50_000)), ms(31_000));
    }

    #[test]
    fn race_control_commands_follow_the_state() {
        use QualifyingControlError::*;
        let mut q = one_at_a_time(QualifyingLength::Laps(1), &[A]);
        assert_eq!(q.pause(t(0)), Err(NotRunning));
        assert_eq!(q.resume(t(0)), Err(NotPaused));
        assert_eq!(q.end_run(t(0)), Err(NoRun));
        assert_eq!(q.run_elapsed(t(0)), Duration::ZERO);
        q.start_run(t(0)).unwrap();
        assert_eq!(q.start_run(t(1_000)), Err(RunInProgress));
        assert_eq!(q.resume(t(1_000)), Err(NotPaused));
        q.pause(t(2_000)).unwrap();
        assert_eq!(q.pause(t(3_000)), Err(NotRunning));
        assert_eq!(q.start_run(t(3_000)), Err(RunInProgress));
        // A paused run can be ended.
        assert_eq!(q.end_run(t(4_000)), Ok(()));
        assert!(q.is_over());
        for result in [
            q.start_run(t(5_000)),
            q.pause(t(5_000)),
            q.resume(t(5_000)),
            q.end_run(t(5_000)),
            q.end(t(5_000)),
        ] {
            assert_eq!(result, Err(Over));
        }
    }

    #[test]
    fn without_participants_the_qualifying_is_over_at_once() {
        let format = QualifyingFormat::Simultaneous {
            lanes: vec![None, None],
        };
        let q = Qualifying::new(track(2), rules(QualifyingLength::Laps(3)), format).unwrap();
        assert!(q.is_over());
        assert!(q.grid().is_empty());
    }

    #[test]
    fn setup_rejects_lanes_the_track_does_not_have() {
        let format = QualifyingFormat::OneAtATime {
            lane: 2,
            order: vec![A],
        };
        assert_eq!(
            Qualifying::new(track(2), rules(QualifyingLength::Laps(3)), format).unwrap_err(),
            QualifyingSetupError::UnknownLane(2)
        );
        let format = QualifyingFormat::Simultaneous {
            lanes: vec![Some(A), None, Some(B)],
        };
        assert_eq!(
            Qualifying::new(track(2), rules(QualifyingLength::Laps(3)), format).unwrap_err(),
            QualifyingSetupError::UnknownLane(2)
        );
    }

    #[test]
    fn setup_rejects_duplicate_participants() {
        for format in [
            QualifyingFormat::OneAtATime {
                lane: 0,
                order: vec![A, B, A],
            },
            QualifyingFormat::Simultaneous {
                lanes: vec![Some(A), Some(A)],
            },
        ] {
            assert_eq!(
                Qualifying::new(track(2), rules(QualifyingLength::Laps(3)), format).unwrap_err(),
                QualifyingSetupError::DuplicateParticipant(A)
            );
        }
    }
}
