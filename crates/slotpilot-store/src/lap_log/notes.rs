//! What the lap log needs of a drive beside its result: when each lap
//! ended, on which place, by which device, and the passes that did not
//! count. The session notes it as it happens; for a result saved before it
//! is worked out from its race events, as far as they say.

use std::collections::HashMap;

use crate::results::{
    PassStatus, RaceResult, ResultEntry, ResultEvent, ResultEventKind, ResultKind,
};

use super::utc_millis;

/// What is known of the laps of a drive beside its result.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LapNotes {
    /// How long each track lane is, in millimetres.
    pub lane_lengths_mm: Vec<Option<u32>>,
    pub stints: Vec<LapStint>,
    /// The passes that did not count, in order.
    pub passes: Vec<UncountedPass>,
}

/// The laps one entry of a result drove.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LapStint {
    /// Which entry of the drive, counting from 1: the lane, or the driver
    /// where several drive on one lane after each other.
    pub entry: usize,
    /// The track lane, counting from 1.
    pub lane: Option<usize>,
    /// The driver who started, the team and the car.
    pub driver: Option<i64>,
    pub team: Option<i64>,
    pub car: Option<i64>,
    pub scale: Option<u32>,
    /// The laps as driven, before corrections.
    pub laps: Vec<DrivenLap>,
}

/// A lap as driven.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrivenLap {
    /// Counting from 1, before corrections.
    pub number: usize,
    pub time_ms: Option<u64>,
    /// The race clock as it ended.
    pub clock_ms: Option<u64>,
    /// When it ended, in Unix milliseconds.
    pub ended_ms: Option<i64>,
    /// The entry's place then.
    pub place: Option<usize>,
    /// The id of the device that reported the pass.
    pub device: Option<String>,
    /// Counted with a penalty.
    pub penalised: bool,
    /// Its time says nothing about the driving
    /// ([`ResultTimedLap::off_pace`](crate::ResultTimedLap::off_pace)).
    pub off_pace: bool,
    /// Who was at the controller.
    pub driver: Option<i64>,
}

/// A pass at start/finish that made no lap.
#[derive(Debug, Clone, PartialEq)]
pub struct UncountedPass {
    /// Whose pass, as [`LapStint::entry`]; `None` if nobody drives there.
    pub entry: Option<usize>,
    pub lane: Option<usize>,
    pub at_ms: Option<i64>,
    pub clock_ms: Option<u64>,
    pub reason: PassReason,
    pub device: Option<String>,
    /// Since the pass before it on the lane.
    pub gap_ms: Option<u64>,
}

/// Why a pass made no lap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassReason {
    TooSoon,
    OutOfOrder,
    Paused,
    AfterFinish,
    EmptyTank,
    NotInRun,
    Disqualified,
    WornTires,
    KnockedOut,
    BeforeGreen,
    /// It counted, but race control struck the lap.
    Removed,
}

impl PassReason {
    const ALL: [Self; 11] = [
        Self::TooSoon,
        Self::OutOfOrder,
        Self::Paused,
        Self::AfterFinish,
        Self::EmptyTank,
        Self::NotInRun,
        Self::Disqualified,
        Self::WornTires,
        Self::KnockedOut,
        Self::BeforeGreen,
        Self::Removed,
    ];

    /// Why a pass of `status` made no lap; `None` for one that counted or
    /// started the first lap, and for passes while nothing was measured
    /// (between heats, after the run), which belong to no run.
    pub fn of(status: PassStatus) -> Option<Self> {
        match status {
            PassStatus::Started
            | PassStatus::Lap
            | PassStatus::Finished
            | PassStatus::Penalty
            | PassStatus::Over
            | PassStatus::BetweenRuns => None,
            PassStatus::TooSoon => Some(Self::TooSoon),
            PassStatus::OutOfOrder => Some(Self::OutOfOrder),
            PassStatus::Paused => Some(Self::Paused),
            PassStatus::AfterFinish => Some(Self::AfterFinish),
            PassStatus::EmptyTank => Some(Self::EmptyTank),
            PassStatus::NotInRun => Some(Self::NotInRun),
            PassStatus::Disqualified => Some(Self::Disqualified),
            PassStatus::WornTires => Some(Self::WornTires),
            PassStatus::KnockedOut => Some(Self::KnockedOut),
            PassStatus::BeforeGreen => Some(Self::BeforeGreen),
        }
    }

    /// As the lap log keeps it.
    pub fn name(self) -> &'static str {
        match self {
            Self::TooSoon => "too_soon",
            Self::OutOfOrder => "out_of_order",
            Self::Paused => "paused",
            Self::AfterFinish => "after_finish",
            Self::EmptyTank => "empty_tank",
            Self::NotInRun => "not_in_run",
            Self::Disqualified => "disqualified",
            Self::WornTires => "worn_tires",
            Self::KnockedOut => "knocked_out",
            Self::BeforeGreen => "before_green",
            Self::Removed => "removed",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.name() == name)
    }
}

/// Whether a pass of `status` ended a lap that counted.
fn counted(status: PassStatus) -> bool {
    matches!(
        status,
        PassStatus::Lap | PassStatus::Finished | PassStatus::Penalty
    )
}

impl LapNotes {
    /// The stint of `entry`, made with `lane` and `driver` if there is
    /// none yet.
    pub fn stint(
        &mut self,
        entry: usize,
        lane: Option<usize>,
        driver: Option<i64>,
    ) -> &mut LapStint {
        let index = self
            .stints
            .iter()
            .position(|stint| stint.entry == entry)
            .unwrap_or_else(|| {
                self.stints.push(LapStint {
                    entry,
                    lane,
                    ..LapStint::default()
                });
                self.stints.len() - 1
            });
        let stint = &mut self.stints[index];
        stint.driver = stint.driver.or(driver);
        stint
    }

    /// What `result` itself says: the passes among its race events and the
    /// times its laps ended. Nothing of the drivers of a qualifying one at
    /// a time, whose runs do not say when they began.
    pub fn of_result(result: &RaceResult) -> Self {
        let mut notes = Self::default();
        let wall = WallClock::of(result);
        for (index, entry) in result.entries.iter().enumerate() {
            let Some(lane) = entry.lane else { continue };
            // Several runs, each with a clock of its own: not to be told.
            if !entry.runs.is_empty() {
                continue;
            }
            let alone = |other: &ResultEntry| other.lane != Some(lane);
            let (before, after) = (&result.entries[..index], &result.entries[index + 1..]);
            if !before.iter().chain(after).all(alone) {
                continue;
            }
            let laps = laps_by_events(result, entry, lane, &wall)
                .or_else(|| laps_by_clock(result, entry, &wall));
            if let Some(laps) = laps {
                let driver = entry.driver.as_ref().map(|driver| driver.id);
                notes.stint(lane, Some(lane), driver).laps = laps;
            }
        }
        let mut last: HashMap<usize, f64> = HashMap::new();
        for (event, lane, status) in passes(result) {
            let before = last.insert(lane, event.at_s);
            if let Some(reason) = PassReason::of(status) {
                let known = notes.stints.iter().any(|stint| stint.entry == lane);
                notes.passes.push(UncountedPass {
                    entry: known.then_some(lane),
                    lane: Some(lane),
                    at_ms: wall.at(event.at_s),
                    clock_ms: Some(millis(event.at_s)),
                    reason,
                    device: device(event),
                    gap_ms: before
                        .filter(|before| *before <= event.at_s)
                        .map(|before| millis(event.at_s - before)),
                });
            }
        }
        notes
    }

    /// These notes with `stored`, what the log holds of the same laps, in
    /// their place where it knows more.
    pub(super) fn overlaid(mut self, stored: Self) -> Self {
        if !stored.lane_lengths_mm.is_empty() {
            self.lane_lengths_mm = stored.lane_lengths_mm;
        }
        for stint in stored.stints {
            let own = self.stint(stint.entry, stint.lane, stint.driver);
            for lap in stint.laps.into_iter().filter(|lap| lap.ended_ms.is_some()) {
                match own.laps.iter_mut().find(|own| own.number == lap.number) {
                    Some(own) => *own = lap,
                    None => own.laps.push(lap),
                }
            }
        }
        if stored.passes.len() >= self.passes.len() {
            self.passes = stored.passes;
        }
        self
    }
}

/// The passes at start/finish among the race events of `result`, with
/// lane and status, in order.
fn passes(result: &RaceResult) -> impl Iterator<Item = (&ResultEvent, usize, PassStatus)> {
    result
        .events
        .iter()
        .filter(|event| event.kind == ResultEventKind::Pass)
        .filter_map(|event| Some((event, event.lane?, event.pass?)))
}

fn device(event: &ResultEvent) -> Option<String> {
    event.device.as_ref().map(|device| device.id.to_string())
}

/// The laps of `entry` as the passes on its `lane` counted them; `None` if
/// those are not its laps as timed.
fn laps_by_events(
    result: &RaceResult,
    entry: &ResultEntry,
    lane: usize,
    wall: &WallClock,
) -> Option<Vec<DrivenLap>> {
    let times = driven_times(entry);
    let laps: Vec<DrivenLap> = passes(result)
        .filter(|&(_, on, status)| on == lane && counted(status))
        .enumerate()
        .map(|(index, (event, _, status))| DrivenLap {
            number: index + 1,
            time_ms: event.time_s.map(millis),
            clock_ms: Some(millis(event.at_s)),
            ended_ms: wall.at(event.at_s),
            place: None,
            device: device(event),
            penalised: status == PassStatus::Penalty,
            off_pace: entry.timed_laps.get(index).is_some_and(|lap| lap.off_pace),
            driver: None,
        })
        .collect();
    let same = laps.len() == times.len()
        && laps
            .iter()
            .zip(&times)
            .all(|(lap, &time)| lap.time_ms.is_none_or(|ms| ms.abs_diff(time) <= 1));
    (same && !laps.is_empty()).then_some(laps)
}

/// The laps of `entry` by the race clock they ended at, in a race that
/// keeps it.
fn laps_by_clock(
    result: &RaceResult,
    entry: &ResultEntry,
    wall: &WallClock,
) -> Option<Vec<DrivenLap>> {
    if !matches!(result.kind, ResultKind::Race | ResultKind::Heat) || entry.timed_laps.is_empty() {
        return None;
    }
    Some(
        entry
            .timed_laps
            .iter()
            .enumerate()
            .map(|(index, lap)| DrivenLap {
                number: index + 1,
                time_ms: Some(millis(lap.time_s)),
                clock_ms: Some(millis(lap.end_s)),
                ended_ms: wall.at(lap.end_s),
                off_pace: lap.off_pace,
                ..DrivenLap::default()
            })
            .collect(),
    )
}

/// The lap times of `entry` as timed, before corrections.
fn driven_times(entry: &ResultEntry) -> Vec<u64> {
    if entry.timed_laps.is_empty() {
        entry.lap_times_s.iter().copied().map(millis).collect()
    } else {
        entry
            .timed_laps
            .iter()
            .map(|lap| millis(lap.time_s))
            .collect()
    }
}

pub(super) fn millis(seconds: f64) -> u64 {
    (seconds.max(0.0) * 1_000.0).round() as u64
}

/// The pauses among the race events of `result`: when on the race clock
/// each began and how long it lasted, in seconds.
pub(super) fn pauses(result: &RaceResult) -> impl Iterator<Item = (usize, f64, f64)> {
    result
        .events
        .iter()
        .enumerate()
        .filter(|(_, event)| {
            matches!(
                event.kind,
                ResultEventKind::Pause | ResultEventKind::Chaos | ResultEventKind::ConnectionLost
            )
        })
        .filter_map(|(index, event)| Some((index, event.at_s, event.duration_s?)))
}

/// Whether `result` is of a qualifying one at a time, which has a race
/// clock for each run.
pub(super) fn several_runs(result: &RaceResult) -> bool {
    result.kind == ResultKind::Qualifying
        && result
            .events
            .iter()
            .filter(|event| event.kind == ResultEventKind::Start)
            .count()
            > 1
}

/// Tells when something on the race clock of a result happened.
struct WallClock {
    started_ms: Option<i64>,
    /// For how long the race clock stood in each pause, and since when.
    stops: Vec<(f64, f64)>,
}

impl WallClock {
    fn of(result: &RaceResult) -> Self {
        Self {
            started_ms: utc_millis(&result.started_at).filter(|_| !several_runs(result)),
            stops: pauses(result)
                .map(|(index, at, lasted)| {
                    let resumed = result.events[index..]
                        .iter()
                        .find(|event| event.kind == ResultEventKind::Resume)
                        .map_or(at, |event| event.at_s);
                    (at, (lasted - (resumed - at)).max(0.0))
                })
                .collect(),
        }
    }

    fn at(&self, clock_s: f64) -> Option<i64> {
        let stood: f64 = self
            .stops
            .iter()
            .filter(|(since, _)| *since < clock_s)
            .map(|(_, stood)| stood)
            .sum();
        Some(self.started_ms? + ((clock_s + stood) * 1_000.0).round() as i64)
    }
}
