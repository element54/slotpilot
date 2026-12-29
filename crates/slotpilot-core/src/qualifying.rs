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
    /// Participants drive in groups, one run per group in the given order
    /// (see [`crate::group_heats`] and [`crate::rotation_heats`]). Whoever
    /// sits in several drives in each; the best lap of all counts.
    Groups { runs: Vec<Vec<Seat>> },
}

/// Why a qualifying could not be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingSetupError {
    /// The track has no such lane.
    UnknownLane(usize),
    /// The participant appears more than once, in groups in one group.
    DuplicateParticipant(ParticipantId),
    /// Two drive on the lane in one group.
    DuplicateLane(usize),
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
    /// The lane the participant drives on, counting from 0; who drives in
    /// several runs, the one they set their best lap on (without a lap,
    /// that of their first run).
    pub lane: usize,
    /// In all their runs.
    pub laps: usize,
    pub last_lap: Option<Duration>,
    pub best_lap: Option<Duration>,
    /// When the best lap was first set (controller time).
    pub best_lap_at: Option<Timestamp>,
    /// The participant's best laps struck by penalties; `best_lap` is the
    /// best of the rest.
    pub struck_laps: usize,
    /// The participant has driven their run (each, if they have several)
    /// to its end, which stays so while others still drive. Not while they drive or are still to
    /// come, nor when race control ended the run before.
    pub finished: bool,
    pub disqualified: bool,
}

/// A participant in one of their runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drive {
    pub participant: ParticipantId,
    /// Counting from 0 in driving order.
    pub run: usize,
    /// The track lane, counting from 0.
    pub lane: usize,
}

/// A participant in one of their runs and what they have driven in it so
/// far.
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
/// everyone; one at a time has one run per participant; in groups there is
/// one per group, and a participant may drive in several. Within a run, laps
/// are timed with the track's minimum lap time and first-pass rule, and
/// pauses and the time limit behave as in a race in which every driver
/// finishes on their own. A run ends when all its participants have
/// finished, or early when race control ends it.
///
/// Penalties and corrections are for a participant in one of their runs:
/// laps are struck and corrected among those of that run. Disqualified is
/// the participant, whatever the run.
#[derive(Debug, Clone)]
pub struct Qualifying {
    track: TrackSettings,
    rules: QualifyingRules,
    /// In the given order: lane order or driving order.
    participants: Vec<ParticipantId>,
    /// One for each participant in each of their runs; those of a run
    /// thrown away stay behind, in no run any more.
    entries: Vec<Entry>,
    /// Indices into `entries` for each run, in driving order.
    runs: Vec<Vec<usize>>,
    /// Drivers go in groups.
    in_groups: bool,
    /// The run under way, or the next to start.
    next_run: usize,
    current: Option<Run>,
    /// The run begun last, under way or driven.
    latest_run: Option<usize>,
    /// The race clock at the end of each run that ended.
    run_times: Vec<Duration>,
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
        let in_groups = matches!(format, QualifyingFormat::Groups { .. });
        let seats: Vec<Vec<Seat>> = match format {
            QualifyingFormat::Simultaneous { lanes } => {
                let on = |(lane, p): (usize, Option<ParticipantId>)| {
                    p.map(|participant| Seat { lane, participant })
                };
                vec![lanes.into_iter().enumerate().filter_map(on).collect()]
            }
            QualifyingFormat::OneAtATime { lane, order } => {
                check_lane(lane)?;
                for (i, &participant) in order.iter().enumerate() {
                    if order[..i].contains(&participant) {
                        return Err(QualifyingSetupError::DuplicateParticipant(participant));
                    }
                }
                order
                    .into_iter()
                    .map(|participant| vec![Seat { lane, participant }])
                    .collect()
            }
            QualifyingFormat::Groups { runs } => runs,
        };
        let mut participants = Vec::new();
        let mut entries = Vec::new();
        let mut runs = Vec::new();
        for seats in seats.into_iter().filter(|seats| !seats.is_empty()) {
            for (i, seat) in seats.iter().enumerate() {
                check_lane(seat.lane)?;
                if seats[..i].iter().any(|s| s.participant == seat.participant) {
                    let twice = QualifyingSetupError::DuplicateParticipant(seat.participant);
                    return Err(twice);
                }
                if seats[..i].iter().any(|s| s.lane == seat.lane) {
                    return Err(QualifyingSetupError::DuplicateLane(seat.lane));
                }
                if !participants.contains(&seat.participant) {
                    participants.push(seat.participant);
                }
            }
            let first = entries.len();
            entries.extend(seats.iter().map(|&seat| Entry::new(seat)));
            runs.push((first..entries.len()).collect());
        }
        Ok(Self {
            track,
            rules,
            participants,
            entries,
            runs,
            in_groups,
            next_run: 0,
            current: None,
            latest_run: None,
            run_times: Vec::new(),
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
    /// one per participant when they drive one at a time, else one per
    /// group.
    pub fn run_count(&self) -> usize {
        self.runs.len()
    }

    /// Whether drivers go in groups, see [`QualifyingFormat::Groups`].
    pub fn in_groups(&self) -> bool {
        self.in_groups
    }

    /// Whether run `run` was driven, to its end or until race control ended
    /// it.
    pub fn run_driven(&self, run: usize) -> bool {
        run < self.next_run || self.ended && self.latest_run == Some(run)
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

    /// The runs `participant` drives in, in driving order.
    pub fn drives(&self, participant: ParticipantId) -> Vec<Drive> {
        self.drive_entries(participant)
            .map(|(run, index)| Drive {
                participant,
                run,
                lane: self.entries[index].lane,
            })
            .collect()
    }

    /// The runs `participant` drives in with their entries, in driving
    /// order.
    fn drive_entries(
        &self,
        participant: ParticipantId,
    ) -> impl DoubleEndedIterator<Item = (usize, usize)> + '_ {
        self.runs
            .iter()
            .enumerate()
            .filter_map(move |(run, seats)| {
                seats
                    .iter()
                    .find(|&&index| self.entries[index].participant == participant)
                    .map(|&index| (run, index))
            })
    }

    /// The entry of `participant` in run `run`, or in the latest run of
    /// theirs begun (before their first, that one).
    fn entry_in(&self, participant: ParticipantId, run: Option<usize>) -> Option<usize> {
        if let Some(run) = run {
            let mut drives = self.drive_entries(participant);
            return drives.find(|(of, _)| *of == run).map(|(_, index)| index);
        }
        self.drive_entries(participant)
            .rfind(|&(run, _)| Some(run) <= self.latest_run)
            .or_else(|| self.drive_entries(participant).next())
            .map(|(_, index)| index)
    }

    /// The run and seat of entry `index`; `None` once the run was thrown
    /// away.
    fn drive_of(&self, index: usize) -> Option<Drive> {
        let run = self.runs.iter().position(|seats| seats.contains(&index))?;
        let entry = &self.entries[index];
        Some(Drive {
            participant: entry.participant,
            run,
            lane: entry.lane,
        })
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

    /// Drops the run under way, e.g. after a false start: its laps,
    /// penalties and corrections go, and the same run is next to start
    /// again.
    pub fn discard_run(&mut self) -> Result<(), QualifyingControlError> {
        self.run_mut(QualifyingControlError::NoRun)?;
        self.current = None;
        // The books keep their numbers: what they hold of the entries left
        // behind shows nowhere any more.
        let first = self.entries.len();
        for seat in self.seats(self.next_run) {
            self.entries.push(Entry::new(seat));
        }
        self.runs[self.next_run] = (first..self.entries.len()).collect();
        self.latest_run = self.next_run.checked_sub(1);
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
            self.run_times.push(run.race.elapsed(at));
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
        self.current.as_ref().map_or_else(
            || self.run_times.last().copied().unwrap_or_default(),
            |run| run.race.elapsed(now),
        )
    }

    /// The race clock of run `run` at `now`, or at its end once it ended;
    /// zero before its start.
    pub fn elapsed_in(&self, run: usize, now: Timestamp) -> Duration {
        match self.run_times.get(run) {
            Some(&time) => time,
            None if self.latest_run == Some(run) => self.run_elapsed(now),
            None => Duration::ZERO,
        }
    }

    /// Records a pass at start/finish on `lane` (counting from 0).
    pub fn record(&mut self, lane: usize, at: Timestamp) -> QualifyingPass {
        if self.is_over() {
            return QualifyingPass::Rejected(QualifyingRejection::Over);
        }
        let Some(run) = &self.current else {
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
        if self.disqualified(self.entries[index].participant) {
            return QualifyingPass::Rejected(QualifyingRejection::Disqualified);
        }
        if self.entries[index].finished_at.is_some() {
            return QualifyingPass::Rejected(QualifyingRejection::AlreadyFinished);
        }
        let Some(run) = &mut self.current else {
            return QualifyingPass::Rejected(QualifyingRejection::NoRun);
        };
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

    /// Whether `participant` is disqualified, in whatever run of theirs.
    fn disqualified(&self, participant: ParticipantId) -> bool {
        self.drive_entries(participant)
            .any(|(_, index)| self.penalties.disqualified(index))
    }

    /// Gives `penalty` to `participant` at `at`, in the latest run of
    /// theirs begun; see [`Self::penalize_in`].
    pub fn penalize(
        &mut self,
        participant: ParticipantId,
        penalty: Penalty,
        at: Timestamp,
    ) -> Result<PenaltyId, PenaltyError> {
        self.penalize_in(participant, None, penalty, at)
    }

    /// Gives `penalty` to `participant` in run `run` of theirs (`None`: the
    /// latest begun) at `at`, also between runs and after the qualifying.
    /// Laps strike the participant's best laps of that run; time penalties
    /// and stop-and-gos do not exist in qualifying.
    pub fn penalize_in(
        &mut self,
        participant: ParticipantId,
        run: Option<usize>,
        penalty: Penalty,
        at: Timestamp,
    ) -> Result<PenaltyId, PenaltyError> {
        let index = self
            .entry_in(participant, run)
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
        let records = self.penalties.records();
        if records
            .get(id.0)
            .is_some_and(|record| self.drive_of(record.lane).is_none())
        {
            return Err(PenaltyError::UnknownPenalty);
        }
        self.penalties.revoke(id)
    }

    /// Every penalty given, with whom and in which run, in order; without
    /// those of a run thrown away, whose numbers are left out.
    pub fn penalties(&self) -> Vec<(Drive, PenaltyRecord)> {
        self.penalties
            .records()
            .iter()
            .filter_map(|record| Some((self.drive_of(record.lane)?, *record)))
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

    /// Corrects the laps of `participant` at `at` in the latest run of
    /// theirs begun; see [`Self::correct_in`].
    pub fn correct(
        &mut self,
        participant: ParticipantId,
        correction: Correction,
        at: Timestamp,
    ) -> Result<CorrectionId, CorrectionError> {
        self.correct_in(participant, None, correction, at)
    }

    /// Corrects the laps of `participant` in run `run` of theirs (`None`:
    /// the latest begun) at `at`, also between runs and after the
    /// qualifying; laps count from 1 in that run. It changes the participant's laps and best
    /// lap; one that brings a driver of the run under way to the laps to
    /// drive finishes them with their last lap, and the run ends at `at`
    /// if they were the last.
    pub fn correct_in(
        &mut self,
        participant: ParticipantId,
        run: Option<usize>,
        correction: Correction,
        at: Timestamp,
    ) -> Result<CorrectionId, CorrectionError> {
        let index = self
            .entry_in(participant, run)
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
            || self.disqualified(self.entries[index].participant)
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

    /// Takes the correction `id` back; only the latest of its participant
    /// in its run.
    pub fn revoke_correction(
        &mut self,
        id: CorrectionId,
    ) -> Result<CorrectionRecord, CorrectionError> {
        let records = self.corrections.records();
        if records
            .get(id.0)
            .is_some_and(|record| self.drive_of(record.lane).is_none())
        {
            return Err(CorrectionError::UnknownCorrection);
        }
        self.corrections.revoke(id)
    }

    /// Every correction made, with for whom and in which run, in order;
    /// without those of a run thrown away, whose numbers are left out.
    pub fn corrections(&self) -> Vec<(Drive, CorrectionRecord)> {
        self.corrections
            .records()
            .iter()
            .filter_map(|record| Some((self.drive_of(record.lane)?, *record)))
            .collect()
    }

    /// Ends the run under way at `at` once each of its participants has
    /// finished or is disqualified.
    fn finish_run_if_done(&mut self, at: Timestamp) {
        let Some(run) = &self.current else {
            return;
        };
        let done = run.entries.iter().all(|&index| {
            let entry = &self.entries[index];
            entry.finished_at.is_some() || self.disqualified(entry.participant)
        });
        if let Some(run) = self.current.as_mut().filter(|_| done) {
            let _ = run.race.end(at);
            self.finish_run(at);
        }
    }

    fn finish_run(&mut self, at: Timestamp) {
        self.run_times.push(self.run_elapsed(at));
        self.current = None;
        self.next_run += 1;
    }

    /// The result so far over all runs, best first: by best lap, then by
    /// who set that time first (controller time). Participants without a
    /// lap come last in their given order, which also breaks any remaining
    /// tie.
    pub fn standings(&self) -> Vec<QualifyingStanding> {
        in_order(self.participants.iter().map(|&participant| {
            let drives: Vec<usize> = self
                .drive_entries(participant)
                .map(|(_, index)| index)
                .collect();
            self.standing(participant, &drives)
        }))
    }

    /// The standings of run `run` alone, ordered like [`Self::standings`];
    /// empty for one the qualifying does not have.
    pub fn run_standings(&self, run: usize) -> Vec<QualifyingStanding> {
        let entries = self.runs.get(run).map_or(&[][..], Vec::as_slice);
        in_order(
            entries
                .iter()
                .map(|&index| self.standing(self.entries[index].participant, &[index])),
        )
    }

    /// How `participant` stands by their entries `drives`, in driving
    /// order.
    fn standing(&self, participant: ParticipantId, drives: &[usize]) -> QualifyingStanding {
        let best = drives
            .iter()
            .filter_map(|&index| {
                self.best(index)
                    .map(|best| (best, self.entries[index].lane))
            })
            .min_by_key(|(best, _)| *best);
        let laps = drives.iter().rev().map(|&index| self.timed_laps(index));
        QualifyingStanding {
            participant,
            lane: best.map_or_else(
                || drives.first().map_or(0, |&index| self.entries[index].lane),
                |(_, lane)| lane,
            ),
            laps: drives.iter().map(|&index| self.lap_count(index)).sum(),
            last_lap: laps
                .filter_map(|laps| laps.last().map(|lap| lap.time))
                .next(),
            best_lap: best.map(|((lap, _), _)| lap),
            best_lap_at: best.map(|((_, at), _)| at),
            struck_laps: drives
                .iter()
                .map(|&index| self.penalties.laps(index))
                .fold(0, usize::saturating_add),
            finished: drives
                .iter()
                .all(|&index| self.entries[index].finished_at.is_some()),
            disqualified: self.disqualified(participant),
        }
    }

    /// The times of the laps `participant` has driven, in order over all
    /// their runs, as corrected.
    pub fn lap_times(&self, participant: ParticipantId) -> Vec<Duration> {
        self.drive_entries(participant)
            .flat_map(|(_, index)| self.timed_laps(index))
            .map(|lap| lap.time)
            .collect()
    }

    /// The times of the laps `participant` has driven in run `run`, as
    /// corrected.
    pub fn lap_times_in(&self, participant: ParticipantId, run: usize) -> Vec<Duration> {
        let laps = self.entry_in(participant, Some(run));
        laps.map_or_else(Vec::new, |index| self.timed_laps(index))
            .iter()
            .map(|lap| lap.time)
            .collect()
    }

    /// The laps of `participant` in run `run` as [`Self::lap_times_in`]
    /// counts them, with those added or taken off by hand.
    pub fn laps_in(&self, participant: ParticipantId, run: usize) -> usize {
        self.entry_in(participant, Some(run))
            .map_or(0, |index| self.lap_count(index))
    }

    /// The laps `participant` has driven as timed, before any correction,
    /// in order over all their runs, each ending at the time since their
    /// first pass of its run (a [`Timestamp`]).
    pub fn raw_laps(&self, participant: ParticipantId) -> Vec<TimedLap> {
        self.drive_entries(participant)
            .flat_map(|(_, index)| self.entries[index].raw_laps())
            .collect()
    }

    /// The laps `participant` has driven in run `run` as timed, see
    /// [`Self::raw_laps`].
    pub fn raw_laps_in(&self, participant: ParticipantId, run: usize) -> Vec<TimedLap> {
        self.entry_in(participant, Some(run))
            .map_or_else(Vec::new, |index| self.entries[index].raw_laps())
    }

    /// The grid for the following race, pole position first.
    pub fn grid(&self) -> Vec<ParticipantId> {
        self.standings().iter().map(|s| s.participant).collect()
    }
}

impl Entry {
    /// One that drove nothing yet.
    fn new(seat: Seat) -> Self {
        Self {
            participant: seat.participant,
            lane: seat.lane,
            lap_times: Vec::new(),
            lap_ends: Vec::new(),
            finished_at: None,
        }
    }

    /// The laps as timed, each ending at the time since the first pass.
    fn raw_laps(&self) -> Vec<TimedLap> {
        let origin = self
            .lap_times
            .first()
            .zip(self.lap_ends.first())
            .and_then(|(&time, end)| end.since(Timestamp::from_duration(time)));
        let origin = Timestamp::from_duration(origin.unwrap_or_default());
        self.lap_times
            .iter()
            .zip(&self.lap_ends)
            .map(|(&time, end)| {
                let end = Timestamp::from_duration(end.since(origin).unwrap_or_default());
                TimedLap::new(time, end)
            })
            .collect()
    }
}

/// `standings`, given in the order that breaks the last tie, best first.
fn in_order(standings: impl Iterator<Item = QualifyingStanding>) -> Vec<QualifyingStanding> {
    let mut standings: Vec<_> = standings.collect();
    standings.sort_by_key(|s| {
        (
            s.disqualified,
            s.best_lap.is_none(),
            s.best_lap,
            s.best_lap_at,
        )
    });
    standings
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

    const D: ParticipantId = ParticipantId(40);

    /// `participants` in groups on a track of 2 lanes, one lap per run; with
    /// `rotation` everyone on every lane.
    fn in_groups(participants: &[ParticipantId], rotation: bool) -> Qualifying {
        let runs = if rotation {
            crate::rotation_heats(participants, &[0, 1], crate::LaneRotation::Sequential)
        } else {
            crate::group_heats(
                participants,
                &[0, 1],
                crate::GroupSeeding::Consecutive,
                None,
            )
        };
        let format = QualifyingFormat::Groups { runs };
        Qualifying::new(track(2), rules(QualifyingLength::Laps(1)), format).unwrap()
    }

    /// Drives the next run from `at` with a lap of so many ms on each lane.
    fn drive_run(q: &mut Qualifying, at: u64, laps: [u64; 2]) {
        q.start_run(t(at)).unwrap();
        for (lane, lap) in laps.into_iter().enumerate() {
            assert_eq!(
                q.record(lane, t(at + lap)),
                QualifyingPass::Finished(ms(lap))
            );
        }
    }

    fn placed(standings: &[QualifyingStanding]) -> Vec<(ParticipantId, Option<u128>)> {
        let best = |s: &QualifyingStanding| s.best_lap.map(|lap| lap.as_millis());
        standings.iter().map(|s| (s.participant, best(s))).collect()
    }

    #[test]
    fn more_drivers_than_lanes_go_in_groups_for_one_grid() {
        let mut q = in_groups(&[A, B, C, D], false);
        assert_eq!((q.run_count(), q.in_groups()), (2, true));
        assert_eq!(q.run_participants(), [A, B]);
        drive_run(&mut q, 0, [4_000, 3_900]);
        assert_eq!(q.state(), QualifyingState::BetweenRuns);
        assert!(q.run_driven(0) && !q.run_driven(1));
        assert_eq!(
            placed(&q.standings()),
            [(B, Some(3_900)), (A, Some(4_000)), (C, None), (D, None)]
        );
        drive_run(&mut q, 60_000, [3_800, 4_100]);
        assert!(q.is_over());
        assert_eq!(q.grid(), [C, B, A, D]);
        assert_eq!(
            placed(&q.run_standings(1)),
            [(C, Some(3_800)), (D, Some(4_100))]
        );
        assert_eq!(q.run_standings(2), []);
        assert!(q.standings().iter().all(|s| s.finished));
    }

    #[test]
    fn on_every_lane_the_best_lap_counts_with_its_lane() {
        let mut q = in_groups(&[A, B, C], true);
        assert_eq!(q.run_count(), 3);
        let drives = |p| -> Vec<_> { q.drives(p).iter().map(|d| (d.run, d.lane)).collect() };
        let of_a = drives(A);
        assert_eq!(of_a.len(), 2, "each lane once");
        assert_ne!(of_a[0].1, of_a[1].1);
        // A is slow on their first lane and fast on their second.
        for run in 0..3 {
            let seats = q.seats(run);
            let lap = |lane: usize| {
                let on = seats.iter().find(|seat| seat.lane == lane).unwrap();
                match on.participant {
                    A if (run, lane) == of_a[1] => 3_000,
                    A => 5_000,
                    _ => 4_000 + 10 * run as u64,
                }
            };
            drive_run(&mut q, 60_000 * run as u64, [lap(0), lap(1)]);
        }
        let first = &q.standings()[0];
        assert_eq!((first.participant, first.lane), (A, of_a[1].1));
        assert_eq!((first.laps, first.best_lap), (2, Some(ms(3_000))));
        assert!(first.finished);
        assert_eq!(q.lap_times(A), [ms(5_000), ms(3_000)]);
        assert_eq!(q.lap_times_in(A, of_a[1].0), [ms(3_000)]);
        assert_eq!(q.laps_in(A, of_a[0].0), 1);
        assert_eq!(
            q.raw_laps_in(A, of_a[1].0)[0].end,
            Timestamp::from_millis(3_000)
        );
        assert_eq!(q.run_standings(of_a[0].0).last().unwrap().participant, A);
    }

    #[test]
    fn a_penalty_and_a_correction_are_for_one_run_the_latest_unless_named() {
        let mut q = in_groups(&[A, B], true);
        drive_run(&mut q, 0, [4_000, 4_500]);
        let first = q.drives(A)[0];
        // Before A drives again, the run they drove.
        q.penalize(A, Penalty::Laps(1), t(10_000)).unwrap();
        assert_eq!(q.penalties()[0].0, first);
        assert_eq!(q.standings()[0].participant, B);
        q.start_run(t(60_000)).unwrap();
        let second = q.drives(A)[1];
        q.correct(A, Correction::AdjustLaps(1), t(61_000)).unwrap();
        assert_eq!(q.corrections()[0].0, second);
        q.record(second.lane, t(63_000));
        assert!(!q.is_over(), "B still drives");
        q.record(first.lane, t(64_000));
        assert!(q.is_over());
        let correction = Correction::SetLapTime {
            lap: 1,
            time: ms(2_500),
        };
        q.correct_in(B, Some(1), correction, t(70_000)).unwrap();
        assert_eq!(q.standings()[0].best_lap, Some(ms(2_500)));
        // An earlier run can be named; one they do not drive in cannot.
        q.penalize_in(B, Some(0), Penalty::Laps(1), t(80_000))
            .unwrap();
        assert_eq!(q.penalties()[1].0.run, 0);
        assert_eq!(
            q.standings()[0].best_lap,
            Some(ms(2_500)),
            "the other run's"
        );
        assert_eq!(
            q.penalize_in(B, Some(2), Penalty::Laps(1), t(80_000)),
            Err(PenaltyError::UnknownLane)
        );
    }

    #[test]
    fn disqualified_in_one_run_is_disqualified() {
        let mut q = in_groups(&[A, B, C], true);
        drive_run(&mut q, 0, [4_000, 4_500]);
        let out = q.seats(0)[0].participant;
        q.penalize(out, Penalty::Disqualified, t(10_000)).unwrap();
        assert_eq!(q.standings().last().unwrap().participant, out);
        let again = q.drives(out)[1];
        while q.current_run() != Some(again.run) {
            drive_run(&mut q, 20_000, [4_000, 4_000]);
        }
        q.start_run(t(60_000)).unwrap();
        assert_eq!(
            q.record(again.lane, t(64_000)),
            QualifyingPass::Rejected(QualifyingRejection::Disqualified)
        );
        q.record(1 - again.lane, t(65_000));
        assert_ne!(q.current_run(), Some(again.run), "nobody waits for them");
    }

    #[test]
    fn a_run_thrown_away_leaves_nothing_and_is_driven_again() {
        let mut q = in_groups(&[A, B, C, D], false);
        assert_eq!(q.discard_run(), Err(QualifyingControlError::NoRun));
        q.start_run(t(0)).unwrap();
        q.record(0, t(4_000));
        q.penalize(A, Penalty::Laps(1), t(4_000)).unwrap();
        q.record(1, t(5_000));
        assert_eq!(q.discard_run(), Err(QualifyingControlError::NoRun));

        q.start_run(t(60_000)).unwrap();
        q.record(0, t(63_000));
        let lost = q.penalize(C, Penalty::Laps(1), t(64_000)).unwrap();
        let wrong = q.correct(C, Correction::AdjustLaps(1), t(64_000)).unwrap();
        q.discard_run().unwrap();
        assert_eq!((q.current_run(), q.latest_run()), (Some(1), Some(0)));
        assert_eq!(q.state(), QualifyingState::BetweenRuns);
        assert_eq!(q.penalties().len(), 1, "that of the first group stays");
        assert_eq!(q.corrections(), []);
        assert_eq!(q.revoke_penalty(lost), Err(PenaltyError::UnknownPenalty));
        assert_eq!(
            q.revoke_correction(wrong),
            Err(CorrectionError::UnknownCorrection)
        );
        assert_eq!(q.lap_times(C), []);
        assert_eq!(q.lap_times(B), [ms(5_000)]);

        drive_run(&mut q, 120_000, [4_200, 4_100]);
        assert_eq!(q.grid(), [D, C, B, A]);
        let id = q.penalize(C, Penalty::Laps(1), t(200_000)).unwrap();
        assert!(id > lost, "no number twice");
    }

    #[test]
    fn every_run_keeps_its_time() {
        let mut q = in_groups(&[A, B, C, D], false);
        drive_run(&mut q, 0, [4_000, 5_000]);
        q.start_run(t(60_000)).unwrap();
        assert_eq!(q.elapsed_in(0, t(61_000)), ms(5_000));
        assert_eq!(q.elapsed_in(1, t(61_000)), ms(1_000));
        assert_eq!(q.elapsed_in(2, t(61_000)), ms(0));
        q.end(t(63_000)).unwrap();
        assert_eq!(q.elapsed_in(1, t(90_000)), ms(3_000));
        assert!(q.run_driven(1));
    }

    #[test]
    fn a_group_has_everyone_and_every_lane_once() {
        let seat = |lane, participant| Seat { lane, participant };
        let refused = |run: Vec<Seat>| {
            let format = QualifyingFormat::Groups { runs: vec![run] };
            Qualifying::new(track(2), rules(QualifyingLength::Laps(1)), format).err()
        };
        assert_eq!(
            refused(vec![seat(0, A), seat(1, A)]),
            Some(QualifyingSetupError::DuplicateParticipant(A))
        );
        assert_eq!(
            refused(vec![seat(0, A), seat(0, B)]),
            Some(QualifyingSetupError::DuplicateLane(0))
        );
        assert_eq!(
            refused(vec![seat(2, A)]),
            Some(QualifyingSetupError::UnknownLane(2))
        );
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
        let drive = |participant, run, lane| Drive {
            participant,
            run,
            lane,
        };
        assert_eq!(q.drives(C), [drive(C, 2, 1)]);
        assert_eq!(q.drives(ParticipantId(9)), []);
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
        assert_eq!(q.penalties()[0].0.participant, A);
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
        assert_eq!(q.corrections()[0].0.participant, A);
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
