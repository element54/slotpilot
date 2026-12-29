//! What an import keeps of a run or of laps without a result, how the
//! records of several imports become one, and the result and the laps they
//! make.

use serde::{Deserialize, Serialize};
use slotpilot_core::MAX_LANES;

use crate::lap_log::{DrivenLap, LapNotes, LapStint};
use crate::results::{
    RESULT_FORMAT, RESULT_VERSION, RaceResult, ResultCar, ResultDriver, ResultEntry, ResultKind,
    ResultProfile, ResultRanking, ResultTeam, ResultTimedLap,
};

use super::hash;

/// The prefix of the id of a track known only by its name, so that no
/// track profile here can have it.
pub const FORMER_TRACK: &str = "former:";

/// The track of a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct TrackRef {
    /// A track profile here, or [`FORMER_TRACK`] and the name.
    pub id: String,
    pub name: String,
    /// The lap length the other program knew, the same for every lane.
    pub lap_length_mm: Option<u32>,
    /// If its laps count for records: the shortest that does.
    pub records_from_ms: Option<u32>,
}

impl TrackRef {
    pub fn by_name(name: &str, lap_length_mm: Option<u32>) -> Self {
        Self {
            id: format!("{FORMER_TRACK}{name}"),
            name: name.to_owned(),
            lap_length_mm,
            records_from_ms: None,
        }
    }

    pub fn is_known(&self) -> bool {
        !self.id.starts_with(FORMER_TRACK)
    }

    fn merged(self, later: Self) -> Self {
        let lap_length_mm = self.lap_length_mm.or(later.lap_length_mm);
        // A choice, not data: the latest made counts.
        let records_from_ms = later.records_from_ms.or(self.records_from_ms);
        let track = if later.is_known() && !self.is_known() {
            later
        } else {
            self
        };
        Self {
            lap_length_mm,
            records_from_ms: records_from_ms.filter(|_| track.is_known()),
            ..track
        }
    }
}

/// Who drove: a driver, a team, or neither for somebody left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Who {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<ResultDriver>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<ResultTeam>,
}

impl Who {
    fn merged(self, later: Self) -> Self {
        if self.driver.is_none() && self.team.is_none() {
            later
        } else {
            self
        }
    }
}

/// A lap: its number, its time and the time driven when it ended in ms,
/// when it ended in Unix ms, and its place then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct LapRecord(
    pub u32,
    pub u32,
    pub Option<u32>,
    pub Option<i64>,
    pub Option<u8>,
);

/// Laps in a row of one driver on one lane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct StintRecord {
    pub key: String,
    pub laps: Vec<LapRecord>,
}

/// The one of two that has more laps, of equal ones the first.
fn longer(first: Option<StintRecord>, later: Option<StintRecord>) -> Option<StintRecord> {
    match (first, later) {
        (Some(a), Some(b)) if b.laps.len() > a.laps.len() => Some(b),
        (None, b) => b,
        (a, _) => a,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct EntryRecord {
    pub key: String,
    pub who: Who,
    pub car: Option<ResultCar>,
    pub lane: Option<u32>,
    pub place: Option<u32>,
    pub laps: u32,
    /// The laps race control counted instead.
    pub corrected: Option<u32>,
    pub total_ms: Option<u32>,
    pub best_ms: Option<u32>,
    /// In the standings of a race day: the heats driven.
    pub heats: Option<usize>,
    pub stint: Option<StintRecord>,
}

impl EntryRecord {
    fn merged(self, later: Self) -> Self {
        Self {
            key: self.key,
            who: self.who.merged(later.who),
            car: self.car.or(later.car),
            lane: self.lane.or(later.lane),
            place: self.place.or(later.place),
            laps: self.laps,
            corrected: self.corrected.or(later.corrected),
            total_ms: self.total_ms.or(later.total_ms),
            best_ms: self.best_ms.or(later.best_ms),
            heats: self.heats.or(later.heats),
            stint: longer(self.stint, later.stint),
        }
    }
}

/// A run with a result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct RunRecord {
    pub kind: ResultKind,
    pub track: TrackRef,
    /// In Unix ms.
    pub started_ms: i64,
    /// Whether the start was measured, not estimated.
    pub start_measured: bool,
    pub ended_ms: i64,
    pub entries: Vec<EntryRecord>,
}

impl RunRecord {
    /// This record completed by that of a later import. Where both say
    /// something, the first stays: what is there is not overwritten.
    pub fn merged(mut self, later: Self) -> Self {
        if later.start_measured && !self.start_measured {
            self.started_ms = later.started_ms;
            self.start_measured = true;
        }
        self.track = self.track.merged(later.track);
        for entry in later.entries {
            match self.entries.iter().position(|own| own.key == entry.key) {
                Some(index) => {
                    let own = self.entries.remove(index);
                    self.entries.insert(index, own.merged(entry));
                }
                None => self.entries.push(entry),
            }
        }
        self
    }

    /// The keys of its stints: their laps are of this run.
    pub fn stints(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter_map(|entry| Some(entry.stint.as_ref()?.key.as_str()))
    }

    /// The result it makes, and what the lap log keeps beside it.
    pub fn result(mut self) -> (RaceResult, LapNotes) {
        let qualifying = self.kind == ResultKind::Qualifying;
        self.entries.sort_by(|a, b| {
            let best = |entry: &EntryRecord| qualifying.then(|| entry.best_ms.unwrap_or(u32::MAX));
            let laps = |entry: &EntryRecord| entry.corrected.unwrap_or(entry.laps);
            (a.place.is_none(), a.place)
                .cmp(&(b.place.is_none(), b.place))
                .then(best(a).cmp(&best(b)))
                .then(laps(b).cmp(&laps(a)))
                .then(a.key.cmp(&b.key))
        });
        let mut notes = LapNotes {
            lane_lengths_mm: vec![self.track.lap_length_mm; MAX_LANES],
            ..LapNotes::default()
        };
        if self.track.lap_length_mm.is_none() {
            notes.lane_lengths_mm.clear();
        }
        let mut numbers = Numbers::default();
        for entry in &self.entries {
            numbers.reserve(entry.lane);
        }
        let (kind, started_ms) = (self.kind, self.started_ms);
        let entries = self.entries.into_iter().enumerate().map(|(index, entry)| {
            let number = numbers.take(entry.lane);
            if let Some(stint) = &entry.stint {
                notes.stints.push(LapStint {
                    entry: number,
                    lane: entry.lane.map(|lane| lane as usize),
                    driver: entry.who.driver.as_ref().map(|driver| driver.id),
                    team: entry.who.team.as_ref().and_then(|team| team.id),
                    car: entry.car.as_ref().map(|car| car.id),
                    scale: None,
                    laps: driven_laps(&stint.laps, kind == ResultKind::Race),
                });
            }
            entry.result(index + 1, kind)
        });
        let result = RaceResult {
            format: RESULT_FORMAT.to_owned(),
            version: RESULT_VERSION,
            kind,
            heat: None,
            started_at: utc(started_ms),
            ended_at: utc(self.ended_ms),
            track: ResultProfile {
                id: self.track.id,
                name: self.track.name,
            },
            race_profile: ResultProfile {
                id: String::new(),
                name: String::new(),
            },
            mini: false,
            length: None,
            entries: entries.collect(),
            events: Vec::new(),
            penalties: Vec::new(),
            corrections: Vec::new(),
            standings_after: Vec::new(),
            ranking: ResultRanking::Distance,
            rain: Vec::new(),
            bracket: None,
            gauges: None,
            metre_lap_end: false,
            marks_per_lap: None,
        };
        (result, notes)
    }
}

fn utc(ms: i64) -> String {
    let since = std::time::Duration::from_millis(u64::try_from(ms).unwrap_or(0));
    crate::results::utc_timestamp(std::time::UNIX_EPOCH + since)
}

fn seconds(ms: u32) -> f64 {
    f64::from(ms) / 1_000.0
}

/// Numbers for the entries of a drive in the lap log: the lane where it is
/// known, else one no lane has.
#[derive(Default)]
struct Numbers(std::collections::BTreeSet<usize>, Vec<usize>);

impl Numbers {
    fn reserve(&mut self, lane: Option<u32>) {
        self.0.extend(lane.map(|lane| lane as usize));
    }

    fn take(&mut self, lane: Option<u32>) -> usize {
        let wanted = lane
            .map(|lane| lane as usize)
            .filter(|n| !self.1.contains(n));
        let number = wanted.unwrap_or_else(|| self.0.last().map_or(1, |most| most + 1));
        self.0.insert(number);
        self.1.push(number);
        number
    }
}

/// `laps` as the lap log takes them, numbered as the result counts them;
/// `clock`: the time driven is the race clock.
fn driven_laps(laps: &[LapRecord], clock: bool) -> Vec<DrivenLap> {
    let laps = laps.iter().enumerate();
    laps.map(
        |(index, &LapRecord(_, time, total, ended_ms, place))| DrivenLap {
            number: index + 1,
            time_ms: Some(time.into()),
            clock_ms: total.filter(|_| clock).map(Into::into),
            ended_ms,
            place: place.map(Into::into),
            ..DrivenLap::default()
        },
    )
    .collect()
}

impl EntryRecord {
    fn result(self, position: usize, kind: ResultKind) -> ResultEntry {
        let laps = self.corrected.unwrap_or(self.laps) as usize;
        let driven = self.stint.map(|stint| stint.laps).unwrap_or_default();
        let lap_times_s: Vec<f64> = driven.iter().map(|lap| seconds(lap.1)).collect();
        let race = kind == ResultKind::Race;
        // As timed, if the source kept a clock that goes on.
        let ends: Vec<u32> = driven.iter().filter_map(|lap| lap.2).collect();
        let clock = ends.len() == driven.len() && ends.is_sorted_by(|a, b| a < b);
        let timed_laps = if clock && kind != ResultKind::Practice {
            driven
                .iter()
                .zip(&ends)
                .map(|(lap, &end)| ResultTimedLap {
                    time_s: seconds(lap.1),
                    end_s: seconds(end),
                    off_pace: false,
                })
                .collect()
        } else {
            Vec::new()
        };
        let best_ms = self
            .best_ms
            .or_else(|| driven.iter().map(|lap| lap.1).min());
        ResultEntry {
            runs: Vec::new(),
            position,
            lane: self.lane.map(|lane| lane as usize),
            driver: self.who.driver,
            car: self.car,
            laps,
            time_s: self
                .total_ms
                .filter(|_| laps > 0 && (race || kind == ResultKind::Meeting))
                .map(seconds),
            best_lap_s: best_ms.filter(|&ms| ms > 0).map(seconds),
            reaction_s: None,
            start_gap_s: None,
            metre_lap: None,
            penalty_s: 0.0,
            finished: true,
            heats: self.heats,
            named_best_lap_s: None,
            untimed_laps: if kind == ResultKind::Meeting {
                0
            } else {
                laps as i64 - lap_times_s.len() as i64
            },
            lap_times_s,
            timed_laps,
            laps_off_pace: Vec::new(),
            laps_deducted: 0,
            disqualified: false,
            lap_timing: Vec::new(),
            scale: None,
            pit_stops: Vec::new(),
            team: self.who.team,
            drivers: Vec::new(),
            driver_changes: Vec::new(),
            lap_drivers: Vec::new(),
            tires: None,
            knocked_out: None,
            shared_place: None,
            levels: None,
        }
    }
}

/// Laps of one driver without a result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct LooseStint {
    pub who: Who,
    pub car: Option<ResultCar>,
    pub lane: Option<u32>,
    pub stint: StintRecord,
}

/// Laps that belong to no result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct SessionRecord {
    pub kind: ResultKind,
    pub track: TrackRef,
    pub started_ms: i64,
    pub stints: Vec<LooseStint>,
}

impl SessionRecord {
    pub fn merged(mut self, later: Self) -> Self {
        self.track = self.track.merged(later.track);
        for loose in later.stints {
            let same = |own: &LooseStint| own.stint.key == loose.stint.key;
            match self.stints.iter().position(same) {
                Some(index) => {
                    let own = self.stints.remove(index);
                    let merged = LooseStint {
                        who: own.who.merged(loose.who),
                        car: own.car.or(loose.car),
                        lane: own.lane.or(loose.lane),
                        stint: longer(Some(own.stint), Some(loose.stint))
                            .expect("two make at least one"),
                    };
                    self.stints.insert(index, merged);
                }
                None => self.stints.push(loose),
            }
        }
        self
    }

    /// What the lap log keeps of it.
    pub fn notes(&self) -> LapNotes {
        let mut stints: Vec<&LooseStint> = self.stints.iter().collect();
        stints.sort_by(|a, b| a.stint.key.cmp(&b.stint.key));
        let laps = |loose: &LooseStint| {
            let mut laps = driven_laps(&loose.stint.laps, false);
            for (lap, record) in laps.iter_mut().zip(&loose.stint.laps) {
                lap.number = record.0 as usize;
            }
            laps
        };
        LapNotes {
            lane_lengths_mm: self
                .track
                .lap_length_mm
                .map(|length| vec![Some(length); MAX_LANES])
                .unwrap_or_default(),
            stints: stints
                .into_iter()
                .enumerate()
                .map(|(index, loose)| LapStint {
                    entry: index + 1,
                    lane: loose.lane.map(|lane| lane as usize),
                    driver: loose.who.driver.as_ref().map(|driver| driver.id),
                    team: loose.who.team.as_ref().and_then(|team| team.id),
                    car: loose.car.as_ref().map(|car| car.id),
                    scale: None,
                    laps: laps(loose),
                })
                .collect(),
            passes: Vec::new(),
        }
    }
}

/// A hash of what a record makes, to see whether it would be the same.
pub(super) fn made_of(value: &impl Serialize) -> String {
    hash(&super::json(value))
}
