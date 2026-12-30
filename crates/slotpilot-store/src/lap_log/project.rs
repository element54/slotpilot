//! The rows of the lap log a result makes: the one place that says which
//! laps count, so the log and the results never disagree.

use std::collections::{HashMap, HashSet};

use slotpilot_core::TimedLap;

use crate::results::{RaceResult, ResultEntry, ResultKind, Stint, TireKind};

use super::notes::{millis, pauses, several_runs};
use super::{DriveHead, DrivenLap, LapNotes, LapStint, PassReason, utc_millis};

/// A row of `laps`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct LapRow {
    pub entry: usize,
    pub lane: Option<usize>,
    pub number: Option<usize>,
    pub driven: Option<usize>,
    pub laps: usize,
    pub counted: bool,
    pub ended_ms: i64,
    pub time_known: bool,
    pub clock_ms: Option<u64>,
    pub time_ms: Option<u64>,
    pub paused_ms: Option<u64>,
    pub sectors_ms: Option<String>,
    pub speed_mm_s: Option<u64>,
    pub driver: Option<i64>,
    pub team: Option<i64>,
    pub car: Option<i64>,
    pub scale: Option<u32>,
    pub length_mm: Option<u32>,
    pub device: Option<String>,
    pub place: Option<usize>,
    pub fuel: Option<f64>,
    pub tires: Option<f64>,
    pub tire_type: Option<&'static str>,
    pub pace: Option<f64>,
    pub rain: Option<bool>,
    pub pit_stop: Option<bool>,
    pub penalised: Option<bool>,
    pub off_pace: bool,
    pub last: bool,
    pub disqualified: bool,
}

/// A row of `lap_passes`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PassRow {
    pub entry: Option<usize>,
    pub lane: Option<usize>,
    pub at_ms: i64,
    pub time_known: bool,
    pub clock_ms: Option<u64>,
    pub reason: PassReason,
    pub device: Option<String>,
    pub gap_ms: Option<u64>,
    pub driven: Option<usize>,
    pub place: Option<usize>,
}

/// The rows of a drive.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Rows {
    pub laps: Vec<LapRow>,
    pub passes: Vec<PassRow>,
}

/// The rows of laps just driven, before there is a result: what the
/// session knows at once. The result's take their place.
pub(super) fn as_driven(notes: &LapNotes, head: &DriveHead) -> Rows {
    let begun = head.started_ms.unwrap_or_default();
    let laps = notes.stints.iter().flat_map(|stint| {
        stint.laps.iter().map(move |lap| LapRow {
            entry: stint.entry,
            lane: stint.lane,
            number: Some(lap.number),
            driven: Some(lap.number),
            laps: 1,
            counted: true,
            ended_ms: lap.ended_ms.unwrap_or(begun),
            time_known: lap.ended_ms.is_some(),
            clock_ms: lap.clock_ms,
            time_ms: lap.time_ms,
            driver: lap.driver.or(stint.driver),
            team: stint.team,
            car: stint.car,
            scale: stint.scale,
            length_mm: length_of(notes, stint.lane),
            device: lap.device.clone(),
            place: lap.place,
            penalised: Some(lap.penalised),
            off_pace: lap.off_pace,
            ..LapRow::default()
        })
    });
    Rows {
        laps: in_order(laps.collect()),
        passes: uncounted(notes, begun),
    }
}

/// The rows `result` makes, with what `notes` know of its laps: for each
/// entry as many counted laps as its result counts.
pub(super) fn project(result: &RaceResult, notes: &LapNotes) -> Rows {
    let begun = utc_millis(&result.started_at).unwrap_or_default();
    let mut rows = Rows {
        passes: uncounted(notes, begun),
        laps: Vec::new(),
    };
    let mut free: Vec<&LapStint> = notes.stints.iter().collect();
    let mut taken: HashSet<usize> = notes.stints.iter().map(|stint| stint.entry).collect();
    let of_entries = result.entries.iter().enumerate();
    // The runs of a qualifying of several and the stints of a practice each
    // count for themselves.
    for (index, entry, own) in of_entries
        .flat_map(|(index, entry)| entry.stints().into_iter().map(move |s| (index, entry, s)))
    {
        let raw = laps_as_timed(result, index, &own);
        // The notes number the stints of a practice as its result does.
        let numbered = own.run.filter(|_| result.kind == ResultKind::Practice);
        let stint = match numbered {
            Some(number) => (free.iter())
                .position(|stint| stint.entry == number)
                .map(|index| free.remove(index)),
            None => take_stint(&mut free, entry, &own, &raw),
        };
        let number = stint.map_or_else(
            || {
                let wanted = numbered.or(own.lane);
                let wanted = wanted.filter(|number| !taken.contains(number));
                let number =
                    wanted.unwrap_or_else(|| taken.iter().max().map_or(1, |most| most + 1));
                taken.insert(number);
                number
            },
            |stint| stint.entry,
        );
        let projection = Entry {
            result,
            entry,
            number,
            notes: stint
                .map(|stint| stint.laps.iter().map(|lap| (lap.number, lap)).collect())
                .unwrap_or_default(),
            raw,
            length_mm: length_of(notes, own.lane),
            laps: laps_of(result, index, &own),
            own,
            begun,
        };
        projection.rows(index, &mut rows);
    }
    rows.laps = in_order(rows.laps);
    rows.passes.sort_by_key(|pass| pass.at_ms);
    rows
}

/// In the order they ended, as they would have been written one by one.
fn in_order(mut laps: Vec<LapRow>) -> Vec<LapRow> {
    laps.sort_by_key(|lap| lap.ended_ms);
    laps
}

fn length_of(notes: &LapNotes, lane: Option<usize>) -> Option<u32> {
    let lane = lane?.checked_sub(1)?;
    notes.lane_lengths_mm.get(lane).copied().flatten()
}

fn uncounted(notes: &LapNotes, begun: i64) -> Vec<PassRow> {
    notes
        .passes
        .iter()
        .map(|pass| PassRow {
            entry: pass.entry,
            lane: pass.lane,
            at_ms: pass.at_ms.unwrap_or(begun),
            time_known: pass.at_ms.is_some(),
            clock_ms: pass.clock_ms,
            reason: pass.reason,
            device: pass.device.clone(),
            gap_ms: pass.gap_ms,
            driven: None,
            place: None,
        })
        .collect()
}

/// The laps of entry `index` as timed; where the result keeps none, its lap
/// times one after the other. `own` says which of the entry's.
fn laps_as_timed(result: &RaceResult, index: usize, own: &Stint) -> Vec<TimedLap> {
    let raw = result.raw_laps(index, own.run);
    if !raw.is_empty() {
        return raw;
    }
    one_by_one(&result.entries[index].lap_times_s[own.laps.clone()])
}

/// How many laps the result counts of entry `index` in `own`.
fn laps_of(result: &RaceResult, index: usize, own: &Stint) -> usize {
    if own.run.is_none() {
        return result.entries[index].laps;
    }
    let by_hand = result.book(index, own.run).lap_adjustment(0);
    usize::try_from((own.laps.len() as i64).saturating_add(by_hand)).unwrap_or(0)
}

fn one_by_one(times_s: &[f64]) -> Vec<TimedLap> {
    let mut end = 0;
    times_s
        .iter()
        .map(|&time_s| {
            let time = millis(time_s);
            end += time;
            TimedLap::new(
                std::time::Duration::from_millis(time),
                slotpilot_core::Timestamp::from_millis(end),
            )
        })
        .collect()
}

/// Takes the stint of `entry` out of `free`: on its lane, and where
/// several drove there, the one with its laps and its driver.
fn take_stint<'a>(
    free: &mut Vec<&'a LapStint>,
    entry: &ResultEntry,
    own: &Stint,
    raw: &[TimedLap],
) -> Option<&'a LapStint> {
    let driver = entry.driver.as_ref().map(|driver| driver.id);
    let fits = |stint: &LapStint| {
        let same_laps = stint
            .laps
            .iter()
            .zip(raw)
            .filter(|(lap, raw)| lap.time_ms == Some(raw.time.as_millis() as u64))
            .count();
        2 * same_laps + usize::from(stint.driver == driver)
    };
    let on_lane = |stint: &&LapStint| stint.lane == own.lane;
    let several = free.iter().filter(|stint| on_lane(stint)).count() > 1;
    let (index, _) = free
        .iter()
        .enumerate()
        .filter(|(_, stint)| on_lane(stint))
        .map(|(index, stint)| (index, fits(stint)))
        .filter(|&(_, fit)| fit > 0 || !several)
        // The first of those that fit best.
        .max_by_key(|&(index, fit)| (fit, std::cmp::Reverse(index)))?;
    Some(free.remove(index))
}

/// An entry of a result on its way into the log.
struct Entry<'a> {
    result: &'a RaceResult,
    entry: &'a ResultEntry,
    number: usize,
    notes: HashMap<usize, &'a DrivenLap>,
    /// Its laps as timed.
    raw: Vec<TimedLap>,
    /// Which of the entry's laps these are, and how many count.
    own: Stint,
    laps: usize,
    length_mm: Option<u32>,
    begun: i64,
}

impl Entry<'_> {
    fn rows(&self, index: usize, rows: &mut Rows) {
        let entry = self.entry;
        // Each lap of the result with the lap driven whose pass ended it.
        let mut traced = self.result.book(index, self.own.run).trace(0, &self.raw);
        let times = &entry.lap_times_s[self.own.laps.clone()];
        let as_corrected = traced.len() == times.len();
        if !as_corrected {
            // Not as its corrections say: the lap times stand.
            traced = one_by_one(times)
                .into_iter()
                .map(|lap| (lap, None))
                .collect();
        }
        let mut laps: Vec<LapRow> = Vec::with_capacity(traced.len());
        for (at, &(_, driven)) in traced.iter().enumerate().rev() {
            let driven = driven.map(|index| index + 1);
            laps.push(self.lap(at, driven, laps.last()));
        }
        laps.reverse();
        self.pauses(&mut laps);
        self.circumstances(&mut laps);
        // More laps than were timed: added by hand, or all there is.
        let more = self.laps.saturating_sub(laps.len());
        if more > 0 {
            let last = laps.last();
            laps.push(LapRow {
                laps: more,
                counted: true,
                ended_ms: last.map_or(self.begun, |last| last.ended_ms),
                driver: match last {
                    Some(last) => last.driver,
                    None => entry.driver.as_ref().map(|driver| driver.id),
                },
                ..self.blank()
            });
        }
        if let Some(last) = laps.iter_mut().rev().find(|lap| lap.counted) {
            last.last = true;
        }
        rows.laps.extend(laps);
        if as_corrected {
            let kept: HashSet<usize> = traced.iter().filter_map(|&(_, driven)| driven).collect();
            for (index, raw) in self.raw.iter().enumerate() {
                if !kept.contains(&index) {
                    rows.passes.push(self.struck(index + 1, raw));
                }
            }
        }
    }

    /// What every row of the entry says.
    fn blank(&self) -> LapRow {
        LapRow {
            entry: self.number,
            lane: self.own.lane,
            laps: 1,
            team: self.entry.team.as_ref().and_then(|team| team.id),
            car: self.entry.car_in(self.own.run).map(|car| car.id),
            scale: self.entry.scale,
            length_mm: self.length_mm,
            disqualified: self.entry.disqualified,
            ..LapRow::default()
        }
    }

    /// Lap `at` (from 0) of the result, ended by the pass of lap `driven`;
    /// `next` is the lap after it.
    fn lap(&self, at: usize, driven: Option<usize>, next: Option<&LapRow>) -> LapRow {
        let entry = self.entry;
        let note = driven.and_then(|driven| self.notes.get(&driven).copied());
        // A lap without a pass ended where the next began.
        let before = |ended: Option<i64>, took: Option<u64>| Some(ended? - took? as i64);
        let ended_ms = match driven {
            Some(_) => note.and_then(|note| note.ended_ms),
            None => next
                .filter(|next| next.time_known)
                .and_then(|next| before(Some(next.ended_ms), next.time_ms)),
        };
        let clock_ms = match driven {
            Some(driven) => note
                .and_then(|note| note.clock_ms)
                .or_else(|| self.timed_clock(driven)),
            None => next
                .and_then(|next| before(next.clock_ms.map(|clock| clock as i64), next.time_ms))
                .map(|clock| clock.max(0) as u64),
        };
        let timing = driven.and_then(|driven| {
            let found = entry
                .lap_timing
                .binary_search_by_key(&(self.driven_before() + driven), |lap| lap.lap);
            found.ok().map(|index| &entry.lap_timing[index])
        });
        LapRow {
            number: Some(at + 1),
            driven,
            counted: at < self.laps,
            ended_ms: ended_ms.unwrap_or(self.begun),
            time_known: ended_ms.is_some(),
            clock_ms,
            time_ms: Some(millis(entry.lap_times_s[self.own.laps.start + at])),
            sectors_ms: timing
                .filter(|timing| timing.sectors_s.iter().any(Option::is_some))
                .map(|timing| {
                    let sectors: Vec<_> = timing.sectors_s.iter().map(|s| s.map(millis)).collect();
                    serde_json::to_string(&sectors).expect("numbers serialize")
                }),
            speed_mm_s: timing.and_then(|timing| timing.top_speed_m_s).map(millis),
            driver: self.driver(at, note),
            device: note.and_then(|note| note.device.clone()),
            place: note.and_then(|note| note.place),
            penalised: note.map(|note| note.penalised),
            off_pace: entry.is_off_pace(self.own.laps.start + at),
            ..self.blank()
        }
    }

    /// Who drove lap `at`, as the result says; of a team it does not say
    /// it of (a heat not driven to its end), who was at the controller.
    fn driver(&self, at: usize, note: Option<&DrivenLap>) -> Option<i64> {
        let entry = self.entry;
        let started = entry.driver.as_ref().map(|driver| driver.id);
        match entry.lap_drivers.get(self.own.laps.start + at) {
            Some(driver) => Some(*driver),
            None if entry.team.is_some() => note.and_then(|note| note.driver).or(started),
            None => started,
        }
    }

    /// The race clock lap `driven` ended at, where the result keeps it.
    fn timed_clock(&self, driven: usize) -> Option<u64> {
        let races = matches!(self.result.kind, ResultKind::Race | ResultKind::Heat);
        let lap = self.entry.timed_laps.get(driven - 1).filter(|_| races)?;
        Some(millis(lap.end_s))
    }

    /// How long the run was paused in each lap.
    fn pauses(&self, laps: &mut [LapRow]) {
        if several_runs(self.result) {
            return;
        }
        for lap in laps.iter_mut() {
            lap.paused_ms = lap.clock_ms.map(|_| 0);
        }
        for (_, at_s, lasted_s) in pauses(self.result) {
            let at = millis(at_s);
            let Some(index) = laps
                .iter()
                .position(|lap| lap.clock_ms.is_some_and(|end| end > at))
            else {
                continue;
            };
            let lap = &mut laps[index];
            // Before the first lap began, a pause held up none. The lap's
            // time holds the pause also if the race clock stood still.
            let begun = lap
                .clock_ms
                .map(|end| end.saturating_sub(lap.time_ms.unwrap_or(0)));
            if index > 0 || begun.is_some_and(|begun| at + SLACK_MS >= begun) {
                *lap.paused_ms.get_or_insert(0) += millis(lasted_s);
            }
        }
    }

    /// How many laps the entry drove before these, as they are numbered in
    /// what was measured of them. Practice, which is never corrected, keeps
    /// no laps as timed.
    fn driven_before(&self) -> usize {
        if self.entry.timed_laps.is_empty() {
            self.own.laps.start
        } else {
            self.own.timed.start
        }
    }

    /// Fuel, tires, rain and pit stops of the laps.
    fn circumstances(&self, laps: &mut [LapRow]) {
        let entry = self.entry;
        let before = self.driven_before();
        let gauges = entry.levels.as_ref().map_or(&[][..], |levels| &levels.laps);
        let stops: HashSet<usize> = entry.pit_stops.iter().map(|stop| stop.lap + 1).collect();
        // A lap without a pass goes with the one after it.
        let mut driven = None;
        for lap in laps.iter_mut().rev() {
            driven = lap.driven.or(driven);
            if let Some(driven) = driven {
                lap.tire_type = entry.tires.as_ref().map(|tires| {
                    let put_on = tires.changes.iter().rev().find(|c| c.lap < before + driven);
                    match put_on.map(|change| change.tires) {
                        Some(TireKind::Rain) => "rain",
                        Some(TireKind::Slick) | None => "slick",
                    }
                });
            }
            lap.pit_stop = lap
                .driven
                .map(|driven| stops.contains(&(self.driven_before() + driven)));
            let Some(clock) = lap.clock_ms else { continue };
            if lap.driven.is_some() {
                let from = gauges.partition_point(|gauge| millis(gauge.at_s) + 1 < clock);
                if let Some(gauge) = gauges
                    .get(from)
                    .filter(|gauge| millis(gauge.at_s).abs_diff(clock) <= 1)
                {
                    (lap.fuel, lap.tires, lap.pace) = (gauge.fuel, gauge.tires, gauge.pace);
                }
            }
            let begun = clock.saturating_sub(lap.time_ms.unwrap_or(0));
            lap.rain = Some(self.result.rain.iter().any(|rain| {
                millis(rain.from_s) < clock && rain.to_s.is_none_or(|to| millis(to) > begun)
            }));
        }
    }

    /// The pass of lap `driven`, which race control struck.
    fn struck(&self, driven: usize, raw: &TimedLap) -> PassRow {
        let note = self.notes.get(&driven);
        let at_ms = note.and_then(|note| note.ended_ms);
        PassRow {
            entry: Some(self.number),
            lane: self.own.lane,
            at_ms: at_ms.unwrap_or(self.begun),
            time_known: at_ms.is_some(),
            clock_ms: note
                .and_then(|note| note.clock_ms)
                .or_else(|| self.timed_clock(driven)),
            reason: PassReason::Removed,
            device: note.and_then(|note| note.device.clone()),
            gap_ms: Some(raw.time.as_millis() as u64),
            driven: Some(driven),
            place: note.and_then(|note| note.place),
        }
    }
}

/// How far a pause may lie before the first lap as worked out from its
/// time.
const SLACK_MS: u64 = 1;
