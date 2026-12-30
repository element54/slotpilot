//! Turns finished runs into results to save: practice, qualifying, races,
//! each heat of a race in heats and its overall result.

use std::cmp::Reverse;
use std::time::{Duration, SystemTime};

use slotpilot_core::{
    BracketView, DuelSide, Knockout, Meeting, MeetingStanding, ParticipantId, Practice,
    PracticeStanding, Qualifying, Race, RaceMode, Ranking, Round, TimedLap, TireType,
    WeatherChange,
};
use slotpilot_store::{
    RESULT_FORMAT, RESULT_VERSION, RaceResult, ResultBracket, ResultCar, ResultDriver,
    ResultDriverChange, ResultDuel, ResultDuelSide, ResultEntry, ResultFuelGauge, ResultGauges,
    ResultHeat, ResultKind, ResultKnockout, ResultLapLevel, ResultLapTiming, ResultLength,
    ResultLevel, ResultLevels, ResultPitStop, ResultProfile, ResultRain, ResultRanking,
    ResultRefuel, ResultRound, ResultRun, ResultTeam, ResultTimedLap, ResultTireChange,
    ResultTireGauge, ResultTires, ResultTrack, TireKind, utc_timestamp,
};

use crate::crews::{Crews, DriverChange};
use crate::lap_timing::{Driver, LapTiming};
use crate::pit_stops::PitStops;
use crate::protocol::{EntrantDto, LaneEntry};
use crate::qualifiers::Qualifiers;
use crate::reaction_times::ReactionTimes;

/// What every result of a run shares.
#[derive(Debug, Clone)]
pub struct RunInfo {
    /// When the run (or the heat) began, in UTC.
    pub started_at: String,
    pub track: ResultTrack,
    pub race_profile: ResultProfile,
    /// A mini race, set up without a race profile.
    pub mini: bool,
    /// The race profile's scale for every car, if it sets one.
    pub scale: Option<u32>,
    /// The track profile's marks per lap, for metre laps.
    pub marks_per_lap: Option<u32>,
}

/// The current time in UTC, as results record it.
pub fn now_utc() -> String {
    utc_timestamp(SystemTime::now())
}

pub fn length_of(mode: RaceMode) -> ResultLength {
    match mode {
        RaceMode::Laps(laps) => ResultLength::Laps { laps },
        RaceMode::Time(duration) => ResultLength::Time {
            duration_s: seconds(duration),
        },
    }
}

/// A row before it gets its position.
struct Row {
    lane: Option<usize>,
    entry: Option<LaneEntry>,
    laps: usize,
    time: Option<Duration>,
    best_lap: Option<Duration>,
    penalty: Duration,
    finished: bool,
    heats: Option<usize>,
    lap_times: Vec<Duration>,
    /// The laps of `lap_times`, counted from 1, whose times say nothing.
    off_pace: Vec<usize>,
    /// The laps as timed, before corrections; empty where they cannot be
    /// corrected.
    timed: Vec<TimedLap>,
    laps_deducted: usize,
    disqualified: bool,
    /// Sector times and top speeds by lap.
    timing: Vec<ResultLapTiming>,
    pit_stops: Vec<ResultPitStop>,
    /// A team's driver changes, and the driver of each of `lap_times`.
    driver_changes: Vec<DriverChange>,
    lap_drivers: Vec<i64>,
    /// The tires, in a run with tire wear.
    tires: Option<ResultTires>,
    /// When the entry was knocked out of a knock-out race.
    knocked_out: Option<Knockout>,
    /// What the fuel and tire gauges showed, in a run with either.
    levels: Option<ResultLevels>,
    /// The reaction time of the start.
    reaction: Option<Duration>,
    /// In a pursuit race, the start gap.
    start_gap: Option<Duration>,
    /// In a race ending with the metre lap, the metre lap entered, in
    /// marks; in the overall result that of the driver's last heat.
    metre_lap: Option<u64>,
    /// In a qualifying of several runs, those of the entry; in a practice
    /// whose drivers changed, its stints.
    runs: Vec<ResultRun>,
}

/// What the session measured besides lap times, by driver.
#[derive(Clone, Copy)]
pub struct Measurements<'a> {
    pub timing: &'a LapTiming,
    pub pits: &'a PitStops,
    pub crews: &'a Crews,
    pub reactions: &'a ReactionTimes,
    /// In a pursuit race, the start gap of each track lane; empty
    /// otherwise.
    pub start_gaps: &'a [Duration],
}

/// The driver changes of the team `entry`, which `crews` keeps under `row`
/// (its lane, or stint of a practice), and who completed each lap ending at
/// the race clock `ends`; nothing for a single driver.
fn crew(
    measured: Measurements,
    entry: Option<&LaneEntry>,
    row: usize,
    ends: &[Duration],
) -> (Vec<DriverChange>, Vec<i64>) {
    let Some(entry) = entry.filter(|entry| entry.team.is_some()) else {
        return (Vec::new(), Vec::new());
    };
    let starting = entry.driver.as_ref().map(|driver| driver.id);
    (
        measured.crews.of(row).to_vec(),
        measured.crews.lap_drivers(row, starting, ends),
    )
}

/// The reaction time of `driver`, if they reacted.
fn reaction_of(measured: Measurements, driver: Driver) -> Option<Duration> {
    measured.reactions.of(driver).map(|reaction| reaction.time)
}

/// The pit stops of `driver`.
fn pit_stops(measured: Measurements, driver: Driver) -> Vec<ResultPitStop> {
    measured
        .pits
        .of(driver)
        .iter()
        .map(|stop| ResultPitStop {
            lap: stop.lap,
            at_s: seconds(stop.clock),
            stood_s: seconds(stop.stood),
        })
        .collect()
}

/// What the laps of `driver` measured besides their times.
fn lap_timing(timing: &LapTiming, driver: Driver) -> Vec<ResultLapTiming> {
    timing
        .laps_of(driver)
        .into_iter()
        .map(|(lap, times)| ResultLapTiming {
            lap,
            sectors_s: times.sectors.iter().map(|time| time.map(seconds)).collect(),
            top_speed_m_s: times.speed.map(|mm| f64::from(mm) / 1_000.0),
        })
        .collect()
}

fn result(
    info: &RunInfo,
    kind: ResultKind,
    heat: Option<ResultHeat>,
    length: Option<ResultLength>,
    rows: Vec<Row>,
) -> RaceResult {
    let metre_laps = rows.iter().any(|row| row.metre_lap.is_some());
    RaceResult {
        metre_lap_end: false,
        marks_per_lap: info.marks_per_lap.filter(|_| metre_laps),
        bracket: None,
        format: RESULT_FORMAT.to_owned(),
        version: RESULT_VERSION,
        kind,
        heat,
        started_at: info.started_at.clone(),
        ended_at: now_utc(),
        track: info.track.clone(),
        race_profile: info.race_profile.clone(),
        mini: info.mini,
        length,
        entries: rows
            .into_iter()
            // A lane nobody was put on and nobody drove is not a result;
            // one penalised is, even with no laps left.
            .filter(|row| {
                row.laps + row.laps_deducted > 0
                    || row.disqualified
                    || row.entry.as_ref().is_some_and(|e| e.driver.is_some())
            })
            .enumerate()
            .map(|(index, row)| {
                let entry = row.entry.unwrap_or_default();
                let scale = info.scale.or(entry.car.as_ref().and_then(|car| car.scale));
                ResultEntry {
                    runs: row.runs,
                    reaction_s: row.reaction.map(seconds),
                    start_gap_s: row.start_gap.map(seconds),
                    metre_lap: row.metre_lap,
                    shared_place: None,
                    knocked_out: row.knocked_out.map(|out| ResultKnockout {
                        lap: out.laps,
                        at_s: seconds(out.clock),
                        section: out.section,
                    }),
                    position: index + 1,
                    lane: row.lane.map(|lane| lane + 1),
                    driver: entry.driver.as_ref().map(ResultDriver::from),
                    car: entry.car.map(|car| ResultCar {
                        id: car.id,
                        name: car.name,
                    }),
                    laps: row.laps,
                    time_s: row.time.map(seconds),
                    best_lap_s: row.best_lap.map(seconds),
                    penalty_s: seconds(row.penalty),
                    finished: row.finished,
                    heats: row.heats,
                    seed: None,
                    laps_off_pace: row.off_pace,
                    lap_times_s: row.lap_times.into_iter().map(seconds).collect(),
                    timed_laps: row
                        .timed
                        .iter()
                        .map(|lap| ResultTimedLap {
                            time_s: seconds(lap.time),
                            end_s: seconds(lap.end.since_origin()),
                            off_pace: lap.off_pace,
                        })
                        .collect(),
                    named_best_lap_s: None,
                    untimed_laps: 0,
                    laps_deducted: row.laps_deducted,
                    disqualified: row.disqualified,
                    lap_timing: row.timing,
                    scale,
                    pit_stops: row.pit_stops,
                    team: entry.team.map(|team| ResultTeam {
                        id: team.id,
                        name: team.name,
                        short_name: team.short_name,
                    }),
                    drivers: entry.drivers.iter().map(ResultDriver::from).collect(),
                    driver_changes: row
                        .driver_changes
                        .iter()
                        .map(|change| ResultDriverChange {
                            at_s: seconds(change.at),
                            lap: change.lap,
                            driver: change.driver,
                        })
                        .collect(),
                    lap_drivers: row.lap_drivers,
                    tires: row.tires,
                    levels: row.levels,
                }
            })
            .collect(),
        events: Vec::new(),
        penalties: Vec::new(),
        corrections: Vec::new(),
        standings_after: Vec::new(),
        ranking: Default::default(),
        rain: Vec::new(),
        gauges: None,
    }
}

/// What the tires of `lane` of `race` did; `None` without tire wear.
/// `penalised` false for practice, whose penalties have no effect.
fn tires_of(race: &Race, lane: usize, penalised: bool) -> Option<ResultTires> {
    race.rules().tires.as_ref()?;
    let tally = race.tire_tally(lane);
    Some(ResultTires {
        changes: race
            .tire_changes(lane)
            .iter()
            .map(|change| ResultTireChange {
                lap: change.lap,
                at_s: seconds(change.clock),
                tires: tire_kind(change.tire_type),
            })
            .collect(),
        penalty_s: if penalised {
            seconds(tally.penalty)
        } else {
            0.0
        },
        worn_laps: tally.worn_laps,
        wrong_type_laps: tally.wrong_type_laps,
    })
}

pub fn tire_kind(tire_type: TireType) -> TireKind {
    match tire_type {
        TireType::Slick => TireKind::Slick,
        TireType::Rain => TireKind::Rain,
    }
}

/// The phases of rain of `race`, on its race clock.
fn rain_of(race: &Race) -> Vec<ResultRain> {
    let mut phases: Vec<ResultRain> = Vec::new();
    for record in race.weather_log() {
        match record.event.kind {
            WeatherChange::Changed { rain: true } => phases.push(ResultRain {
                from_s: seconds(record.event.clock),
                to_s: None,
            }),
            WeatherChange::Changed { rain: false } => {
                if let Some(phase) = phases.last_mut().filter(|phase| phase.to_s.is_none()) {
                    phase.to_s = Some(seconds(record.event.clock));
                }
            }
            WeatherChange::Warning { .. } => {}
        }
    }
    phases
}

/// `result` with what `race` tells beside its laps: how it ended, its rain
/// and what its gauges showed.
fn with_race(result: RaceResult, race: Option<&Race>) -> RaceResult {
    RaceResult {
        metre_lap_end: race.is_some_and(Race::ended_by_metre_lap),
        rain: race.map_or_else(Vec::new, rain_of),
        gauges: race.and_then(gauges_of),
        ..result
    }
}

/// The fuel and tire rules of `race` as its gauges showed them; `None`
/// without either.
fn gauges_of(race: &Race) -> Option<ResultGauges> {
    let rules = race.rules();
    let style = rules.driving_style.as_ref();
    let gauges = ResultGauges {
        fuel: rules.fuel.as_ref().map(|fuel| ResultFuelGauge {
            per_lap: fuel.consumption_per_lap,
            low_level: fuel.low_level,
            reminders: fuel.reminders.clone(),
            by_style: style.is_some_and(|style| style.fuel),
        }),
        tires: rules.tires.as_ref().map(|tires| ResultTireGauge {
            per_lap: tires.wear_per_lap,
            worn_level: tires.worn_level,
            reminders: tires.reminders.clone(),
            change_s: seconds(tires.change_time),
            by_style: style.is_some_and(|style| style.tires),
            wear: tires.wear,
        }),
    };
    (gauges.fuel.is_some() || gauges.tires.is_some()).then_some(gauges)
}

/// A level in percent as results keep it: to a hundredth.
fn percent(level: f64) -> f64 {
    (level * 100.0).round() / 100.0
}

/// What the gauges of `lane` of `race` showed; `None` without fuel and
/// tire wear.
fn levels_of(race: &Race, lane: usize) -> Option<ResultLevels> {
    let levels = race.levels(lane)?;
    Some(ResultLevels {
        start: ResultLevel {
            fuel: levels.start_fuel.map(percent),
            tires: levels.start_tires.map(percent),
        },
        laps: levels
            .laps
            .iter()
            .map(|lap| ResultLapLevel {
                at_s: seconds(lap.clock),
                fuel: lap.fuel.map(percent),
                tires: lap.tires.map(percent),
                pace: lap.pace.map(|pace| (pace * 1_000.0).round() / 1_000.0),
            })
            .collect(),
        refuels: levels
            .inflows
            .iter()
            .map(|inflow| ResultRefuel {
                from_s: seconds(inflow.from),
                to_s: seconds(inflow.to),
                from: percent(inflow.from_level),
                to: percent(inflow.to_level),
            })
            .collect(),
    })
}

pub fn seconds(duration: Duration) -> f64 {
    duration.as_millis() as f64 / 1_000.0
}

fn lane_entry(lanes: &[LaneEntry], lane: usize) -> Option<LaneEntry> {
    lanes.get(lane).cloned()
}

fn entrant_entry(entrants: &[EntrantDto], participant: ParticipantId) -> Option<LaneEntry> {
    entrants
        .get(participant.0 as usize)
        .map(|entrant| LaneEntry {
            driver: Some(entrant.driver.clone()),
            car: entrant.car.clone(),
            team: entrant.team.clone(),
            drivers: entrant.drivers.clone(),
        })
}

/// Who drove in a stint of a practice, where, and from when on the race
/// clock.
#[derive(Debug, Clone)]
pub struct PracticeStint {
    pub lane: usize,
    pub entry: LaneEntry,
    pub from: Duration,
}

impl PracticeStint {
    /// `entry` on `lane` when the practice begins.
    pub fn first(lane: usize, entry: LaneEntry) -> Self {
        PracticeStint {
            lane,
            entry,
            from: Duration::ZERO,
        }
    }
}

/// The result of `practice`, whose stints are `stints`: an entry for
/// everyone with all their stints, which it names once a driver changed.
pub fn practice_result(
    info: &RunInfo,
    practice: &Practice,
    stints: &[PracticeStint],
    length: Option<ResultLength>,
    measured: Measurements,
) -> RaceResult {
    let rows = practice
        .everyone()
        .into_iter()
        .map(|standing| practice_row(practice, stints, &standing, measured))
        .collect();
    let result = result(info, ResultKind::Practice, None, length, rows);
    with_race(result, Some(practice.race()))
}

fn practice_row(
    practice: &Practice,
    stints: &[PracticeStint],
    standing: &PracticeStanding,
    measured: Measurements,
) -> Row {
    let race = practice.race();
    let own = practice.stints_of(standing.driver);
    let entry_of = |stint: usize| stints.get(stint).map(|stint| &stint.entry);
    // Lane and car of the best lap; without one where they drove last.
    let last = own.last().copied().unwrap_or(standing.driver);
    let shown = standing.best_stint.unwrap_or(last);
    let entry = entry_of(shown).cloned();
    let mut row = Row {
        runs: Vec::new(),
        knocked_out: None,
        lane: practice.lane_of(shown),
        laps: standing.laps,
        time: None,
        best_lap: standing.best_lap,
        penalty: Duration::ZERO,
        finished: standing.finished,
        heats: None,
        lap_times: Vec::new(),
        off_pace: Vec::new(),
        timed: Vec::new(),
        laps_deducted: 0,
        disqualified: false,
        timing: Vec::new(),
        pit_stops: Vec::new(),
        driver_changes: Vec::new(),
        lap_drivers: Vec::new(),
        tires: None,
        levels: None,
        reaction: None,
        start_gap: None,
        metre_lap: None,
        entry,
    };
    let car = |entry: Option<&LaneEntry>| entry.and_then(|entry| entry.car.clone());
    let car_id = |entry: Option<&LaneEntry>| car(entry).map(|car| car.id);
    let mut at_the_wheel = None;
    for &stint in &own {
        let laps = race.laps(stint);
        let on = entry_of(stint);
        if practice.changed() {
            row.runs.push(ResultRun {
                run: stint + 1,
                lane: practice.lane_of(stint).unwrap_or(stint) + 1,
                laps: laps.len(),
                timed_laps: 0,
                car: car(on)
                    .filter(|_| car_id(on) != car_id(row.entry.as_ref()))
                    .map(|car| ResultCar {
                        id: car.id,
                        name: car.name,
                    }),
                without_car: car_id(on).is_none() && car_id(row.entry.as_ref()).is_some(),
            });
        }
        // Laps count on over the stints.
        let before = row.lap_times.len();
        let team = on.filter(|entry| entry.team.is_some());
        if let Some(starter) = team.and_then(|entry| entry.driver.as_ref()) {
            // Whoever is on the lane as the team gets it again.
            if at_the_wheel.is_some_and(|driver| driver != starter.id) {
                row.driver_changes.push(DriverChange {
                    at: stints[stint].from,
                    lap: before + 1,
                    driver: starter.id,
                });
            }
            let (changes, drivers) = crew(measured, team, stint, &race.lap_clocks(stint));
            at_the_wheel = Some(changes.last().map_or(starter.id, |change| change.driver));
            let changes = changes.into_iter().map(|change| DriverChange {
                lap: change.lap + before,
                ..change
            });
            row.driver_changes.extend(changes);
            row.lap_drivers.extend(drivers);
        }
        let timing = lap_timing(measured.timing, (None, stint)).into_iter();
        row.timing.extend(timing.map(|timing| ResultLapTiming {
            lap: timing.lap + before,
            ..timing
        }));
        let stops = pit_stops(measured, (None, stint)).into_iter();
        row.pit_stops.extend(stops.map(|stop| ResultPitStop {
            lap: stop.lap + before,
            ..stop
        }));
        let from = seconds(stints.get(stint).map_or(Duration::ZERO, |stint| stint.from));
        row.tires = join_tires(row.tires, tires_of(race, stint, false), before, || {
            let fitted = race.tires_at_start(stint)?;
            Some((from, tire_kind(fitted)))
        });
        row.levels = join_levels(row.levels, levels_of(race, stint));
        row.lap_times.extend(laps);
    }
    row
}

/// `tires` with those of the next stint, `more`, whose laps come after
/// `before` others. `fitted` says when that stint began and on which tires:
/// other ones than the last before count as a change.
fn join_tires(
    tires: Option<ResultTires>,
    more: Option<ResultTires>,
    before: usize,
    fitted: impl FnOnce() -> Option<(f64, TireKind)>,
) -> Option<ResultTires> {
    let Some(mut tires) = tires else {
        return more;
    };
    let more = more?;
    let last = tires.changes.last().map_or(TireKind::Slick, |c| c.tires);
    if let Some((at_s, fitted)) = fitted().filter(|(_, fitted)| *fitted != last) {
        tires.changes.push(ResultTireChange {
            lap: before,
            at_s,
            tires: fitted,
        });
    }
    let changes = more.changes.into_iter().map(|change| ResultTireChange {
        lap: change.lap + before,
        ..change
    });
    tires.changes.extend(changes);
    tires.penalty_s += more.penalty_s;
    tires.worn_laps += more.worn_laps;
    tires.wrong_type_laps += more.wrong_type_laps;
    Some(tires)
}

/// `levels` with those of the next stint, `more`.
fn join_levels(levels: Option<ResultLevels>, more: Option<ResultLevels>) -> Option<ResultLevels> {
    let (Some(mut levels), Some(more)) = (levels.clone(), more.clone()) else {
        return levels.or(more);
    };
    levels.laps.extend(more.laps);
    levels.refuels.extend(more.refuels);
    Some(levels)
}

/// The result of a qualifying of `qualifiers`: the laps of all their runs,
/// one run after the other, or only those of run `only`.
pub fn qualifying_result(
    info: &RunInfo,
    qualifying: &Qualifying,
    qualifiers: &Qualifiers,
    only: Option<usize>,
    length: ResultLength,
    measured: Measurements,
) -> RaceResult {
    let several = qualifying.run_count() > 1;
    let standings = match only {
        Some(run) => qualifying.run_standings(run),
        None => qualifying.standings(),
    };
    let rows = standings
        .into_iter()
        .map(|s| {
            let mut drives = qualifying.drives(s.participant);
            drives.retain(|drive| only.is_none_or(|run| drive.run == run));
            let mut row = Row {
                knocked_out: None,
                lane: Some(s.lane),
                entry: qualifiers.entry(s.participant).cloned(),
                laps: s.laps,
                time: None,
                best_lap: s.best_lap,
                penalty: Duration::ZERO,
                finished: s.finished,
                heats: None,
                lap_times: Vec::new(),
                off_pace: Vec::new(),
                timed: Vec::new(),
                laps_deducted: s.struck_laps,
                disqualified: s.disqualified,
                timing: Vec::new(),
                pit_stops: Vec::new(),
                driver_changes: Vec::new(),
                lap_drivers: Vec::new(),
                tires: None,
                levels: None,
                reaction: None,
                start_gap: None,
                metre_lap: None,
                runs: Vec::new(),
            };
            for drive in drives {
                let lap_times = qualifying.lap_times_in(s.participant, drive.run);
                let timed = qualifying.raw_laps_in(s.participant, drive.run);
                if several {
                    row.runs.push(ResultRun {
                        run: drive.run + 1,
                        lane: drive.lane + 1,
                        laps: lap_times.len(),
                        timed_laps: timed.len(),
                        car: None,
                        without_car: false,
                    });
                }
                // Laps count on over the runs.
                let before = row.timed.len();
                let place = qualifiers.place(drive);
                let timing = lap_timing(measured.timing, place).into_iter();
                row.timing.extend(timing.map(|timing| ResultLapTiming {
                    lap: timing.lap + before,
                    ..timing
                }));
                let stops = pit_stops(measured, place).into_iter();
                row.pit_stops.extend(stops.map(|stop| ResultPitStop {
                    lap: stop.lap + before,
                    ..stop
                }));
                let reaction = reaction_of(measured, place);
                row.reaction = row.reaction.into_iter().chain(reaction).min();
                row.lap_times.extend(lap_times);
                row.timed.extend(timed);
            }
            row
        })
        .collect();
    result(info, ResultKind::Qualifying, None, Some(length), rows)
}

pub fn race_result(
    info: &RunInfo,
    race: &Race,
    lanes: &[LaneEntry],
    measured: Measurements,
) -> RaceResult {
    let rows = race
        .standings()
        .into_iter()
        .map(|s| {
            let (driver_changes, lap_drivers) = crew(
                measured,
                lanes.get(s.lane),
                s.lane,
                &race.lap_clocks(s.lane),
            );
            Row {
                runs: Vec::new(),
                knocked_out: s.knocked_out,
                lane: Some(s.lane),
                entry: lane_entry(lanes, s.lane),
                laps: s.laps,
                time: race.total_time(s.lane),
                best_lap: s.best_lap,
                penalty: s.penalty,
                finished: s.finished,
                heats: None,
                lap_times: race.laps(s.lane),
                off_pace: race.laps_off_pace(s.lane),
                timed: race.raw_laps(s.lane),
                laps_deducted: s.laps_deducted,
                disqualified: s.disqualified,
                timing: lap_timing(measured.timing, (None, s.lane)),
                pit_stops: pit_stops(measured, (None, s.lane)),
                driver_changes,
                lap_drivers,
                tires: tires_of(race, s.lane, true),
                levels: levels_of(race, s.lane),
                reaction: reaction_of(measured, (None, s.lane)),
                start_gap: measured.start_gaps.get(s.lane).copied(),
                metre_lap: s.metre_lap.map(u64::from),
            }
        })
        .collect();
    // A knock-out race has no length: it lasts until one is left.
    let length = race
        .rules()
        .knockout
        .is_none()
        .then(|| length_of(race.rules().mode));
    let result = ranked(
        result(info, ResultKind::Race, None, length, rows),
        race.rules().ranking,
        race.rules().knockout.is_some(),
    );
    with_race(result, Some(race))
}

/// `result` with the ranking of the race it is of; `knockout` for a
/// knock-out race.
fn ranked(result: RaceResult, ranking: Ranking, knockout: bool) -> RaceResult {
    RaceResult {
        ranking: match ranking {
            _ if knockout => ResultRanking::Knockout,
            Ranking::Distance => ResultRanking::Distance,
            Ranking::Consistency => ResultRanking::Consistency,
        },
        ..result
    }
}

/// The result of heat `index` of `meeting`, which has been driven.
pub fn heat_result(
    info: &RunInfo,
    meeting: &Meeting,
    index: usize,
    entrants: &[EntrantDto],
    measured: Measurements,
) -> RaceResult {
    let mut results: Vec<_> = meeting
        .heat_results(index)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .collect();
    let race = meeting.heat_race_of(index);
    let ranking = meeting.rules().race.ranking;
    let knockout = race.is_some_and(|race| race.rules().knockout.is_some());
    // As the race places them, e.g. laps added by hand after laps driven;
    // the disqualified last.
    let places: Vec<usize> = race.map_or_else(Vec::new, |race| {
        let standings = race.standings();
        standings.iter().map(|standing| standing.lane).collect()
    });
    results.sort_by_key(|(seat, r)| {
        (
            r.disqualified,
            places.iter().position(|place| place == seat),
            Reverse(r.laps),
            Reverse(r.metre_lap.unwrap_or(0)),
            r.last_lap_completed,
            *seat,
        )
    });
    let rows = results
        .into_iter()
        .map(|(seat, r)| {
            let entry = entrant_entry(entrants, r.participant);
            let (driver_changes, lap_drivers) = match (&entry, race) {
                (Some(entry), Some(race)) => {
                    crew(measured, Some(entry), r.lane, &race.lap_clocks(seat))
                }
                _ => (Vec::new(), Vec::new()),
            };
            (seat, r, entry, driver_changes, lap_drivers)
        })
        .map(|(seat, r, entry, driver_changes, lap_drivers)| Row {
            runs: Vec::new(),
            knocked_out: race.and_then(|race| race.knocked_out(seat)),
            lane: Some(r.lane),
            entry,
            laps: r.laps,
            time: r.last_lap_completed,
            best_lap: r.best_lap,
            penalty: r.penalty,
            finished: r.finished,
            heats: None,
            lap_times: r.lap_times.clone(),
            off_pace: r.laps_off_pace.clone(),
            timed: meeting
                .heat_race_of(index)
                .map_or_else(Vec::new, |race| race.raw_laps(seat)),
            laps_deducted: r.laps_deducted,
            disqualified: r.disqualified,
            timing: lap_timing(measured.timing, (Some(index), r.lane)),
            pit_stops: pit_stops(measured, (Some(index), r.lane)),
            driver_changes,
            lap_drivers,
            tires: race.and_then(|race| tires_of(race, seat, true)),
            levels: race.and_then(|race| levels_of(race, seat)),
            reaction: reaction_of(measured, (Some(index), r.lane)),
            start_gap: None,
            metre_lap: r.metre_lap.map(u64::from),
        })
        .collect();
    let heat = meeting.heats().get(index).map(|heat| ResultHeat {
        number: index + 1,
        round: round(heat.round),
    });
    let length = (!knockout).then(|| length_of(meeting.rules().race.mode));
    let mut heat_result = with_race(
        ranked(
            result(info, ResultKind::Heat, heat, length, rows),
            ranking,
            knockout,
        ),
        race,
    );
    let after = standing_rows(
        meeting,
        entrants,
        &meeting.standings_after(index),
        Some(index),
    );
    heat_result.standings_after = result(info, ResultKind::Meeting, None, None, after).entries;
    heat_result
}

/// The heat of `meeting` under way, as its result so far, on track lanes.
pub fn running_heat_result(
    info: &RunInfo,
    meeting: &Meeting,
    entrants: &[EntrantDto],
    measured: Measurements,
) -> Option<RaceResult> {
    let index = meeting.current_heat()?;
    let race = meeting.heat_race()?;
    let heat = meeting.heats().get(index)?;
    let rows = race
        .standings()
        .into_iter()
        .map(|s| {
            let seat = heat.seats.get(s.lane);
            let lane = seat.map_or(s.lane, |seat| seat.lane);
            Row {
                runs: Vec::new(),
                knocked_out: s.knocked_out,
                lane: Some(lane),
                entry: seat.and_then(|seat| entrant_entry(entrants, seat.participant)),
                laps: s.laps,
                time: race.total_time(s.lane),
                best_lap: s.best_lap,
                penalty: s.penalty,
                finished: s.finished,
                heats: None,
                lap_times: race.laps(s.lane),
                off_pace: race.laps_off_pace(s.lane),
                timed: race.raw_laps(s.lane),
                laps_deducted: s.laps_deducted,
                disqualified: s.disqualified,
                timing: lap_timing(measured.timing, (Some(index), lane)),
                pit_stops: pit_stops(measured, (Some(index), lane)),
                driver_changes: Vec::new(),
                lap_drivers: Vec::new(),
                tires: tires_of(race, s.lane, true),
                levels: levels_of(race, s.lane),
                reaction: reaction_of(measured, (Some(index), lane)),
                start_gap: None,
                metre_lap: s.metre_lap.map(u64::from),
            }
        })
        .collect();
    let number = Some(ResultHeat {
        number: index + 1,
        round: round(heat.round),
    });
    let knockout = race.rules().knockout.is_some();
    let length = (!knockout).then(|| length_of(meeting.rules().race.mode));
    let result = ranked(
        result(info, ResultKind::Heat, number, length, rows),
        meeting.rules().race.ranking,
        knockout,
    );
    Some(with_race(result, Some(race)))
}

/// The overall result of `meeting`.
pub fn meeting_result(info: &RunInfo, meeting: &Meeting, entrants: &[EntrantDto]) -> RaceResult {
    let standings = meeting.standings();
    let rows = standing_rows(meeting, entrants, &standings, None);
    let length = Some(length_of(meeting.rules().race.mode));
    // Its order comes from heats and final, even a knock-out final.
    let mut result = ranked(
        result(info, ResultKind::Meeting, None, length, rows),
        meeting.rules().race.ranking,
        false,
    );
    result.metre_lap_end = (0..meeting.heats().len())
        .filter_map(|heat| meeting.heat_race_of(heat))
        .any(Race::ended_by_metre_lap);
    for (entry, standing) in result.entries.iter_mut().zip(&standings) {
        // The participants are numbered in the order of the start.
        entry.seed = Some(standing.participant.0 as usize + 1);
    }
    if let Some(bracket) = meeting.bracket() {
        result.ranking = ResultRanking::Bracket;
        for (entry, standing) in result.entries.iter_mut().zip(&standings) {
            entry.shared_place = standing
                .place
                .filter(|place| place.to > place.from)
                .map(Into::into);
        }
        result.bracket = Some(result_bracket(&bracket, entrants));
    }
    result
}

/// The tournament bracket as its overall result keeps it.
fn result_bracket(bracket: &BracketView, entrants: &[EntrantDto]) -> ResultBracket {
    let side = |side: &DuelSide| match side {
        DuelSide::Entrant(entrant) => ResultDuelSide::Entrant {
            driver: entrants
                .get(entrant.participant.0 as usize)
                .map_or(0, |e| e.driver.id),
            seed: entrant.seed + 1,
            laps: entrant.laps,
            time_s: (entrant.laps > 0).then(|| seconds(entrant.time)),
            disqualified: entrant.disqualified,
        },
        DuelSide::Bye => ResultDuelSide::Bye,
        DuelSide::Open => ResultDuelSide::Open,
    };
    ResultBracket {
        rounds: bracket.rounds,
        duels: bracket
            .duels
            .iter()
            .map(|duel| ResultDuel {
                round: duel.round + 1,
                third_place: duel.third_place,
                sides: duel.sides.iter().map(side).collect(),
                heats: duel
                    .runs
                    .map_or_else(Vec::new, |runs| runs.iter().map(|heat| heat + 1).collect()),
                winner: duel.winner,
            })
            .collect(),
    }
}

/// The standings of a race in heats as result rows: overall, or right
/// after heat `after`.
fn standing_rows(
    meeting: &Meeting,
    entrants: &[EntrantDto],
    standings: &[MeetingStanding],
    after: Option<usize>,
) -> Vec<Row> {
    let heats = meeting.heats();
    let until = after.map_or(heats.len(), |heat| heat + 1);
    let round = after
        .and_then(|heat| heats.get(heat))
        .map(|heat| heat.round);
    standings
        .iter()
        .map(|s| {
            // After a heat the figures are those of its round, overall a
            // finalist's those of the final and everyone else's those of
            // the heats.
            let counted = if let Some(round) = round {
                round
            } else if s.finalist {
                Round::Final
            } else if s.place.is_some() {
                Round::Bracket
            } else {
                Round::Heats
            };
            let penalty = (0..heats.len().min(until))
                .filter(|&i| heats[i].round == counted)
                .filter_map(|i| meeting.heat_results(i))
                .flatten()
                .filter(|r| r.participant == s.participant)
                .map(|r| r.penalty)
                .sum();
            Row {
                runs: Vec::new(),
                knocked_out: None,
                lane: None,
                entry: entrant_entry(entrants, s.participant),
                laps: s.laps,
                time: (s.laps > 0).then_some(s.time),
                best_lap: s.best_lap,
                penalty,
                finished: s.heats > 0,
                heats: Some(s.heats),
                lap_times: Vec::new(),
                off_pace: Vec::new(),
                timed: Vec::new(),
                laps_deducted: 0,
                disqualified: false,
                timing: Vec::new(),
                pit_stops: Vec::new(),
                driver_changes: Vec::new(),
                lap_drivers: Vec::new(),
                tires: None,
                levels: None,
                reaction: None,
                start_gap: None,
                metre_lap: s.metre_laps,
            }
        })
        .collect()
}

pub fn round(round: Round) -> ResultRound {
    match round {
        Round::Heats => ResultRound::Heats,
        Round::Final => ResultRound::Final,
        Round::Bracket => ResultRound::Bracket,
    }
}
