//! Replays of saved runs on the race views: what the views would have
//! shown at any moment of a run, worked out from its saved result alone.
//!
//! A saved result keeps every pass at start/finish with what became of it
//! and the race clock (its `events`), the laps as timed and as corrected,
//! the penalties and the pit stops, but not the profiles it was driven
//! with. So a replay does not race the run again; it reads the result:
//! the laps counted at their passes, pauses where the run was paused
//! (for as long as they lasted, also where the race clock stood still),
//! the race events as announcements, and once the run is over the figures
//! of the result exactly as saved, with the winner screen (or a heat's
//! finish screen). Results without events (older ones) still replay their
//! laps from the times saved; there is then nothing to announce. The
//! weather comes from the result's phases of rain and the changes
//! announced, the start lights from their events: a run that had them
//! begins a second before its countdown. Fuel and tires come from the
//! levels results keep since they were saved (their gauges as they were
//! at the start and after every lap, with the fuel taken in rising and
//! new tires from their change on); older results show neither.
//!
//! Every run of a result is a part of the replay: a run alone is one part,
//! the overall result of a race in heats has its heats one after another,
//! each followed by its finish screen, and the overall winner screen at the
//! end. So has the result of a qualifying whose drivers took turns its runs
//! (groups, or one driver each). The time of the replay runs as the run did, from the start of its
//! first part. [`ReplayPlayer`] plays a replay at a speed, paused or not,
//! and jumps.

use std::collections::BTreeSet;
use std::time::Instant;

use slotpilot_cc::Lanes;
use slotpilot_store::{
    LaneRotationFile, MAX_QUALIFYING_RUNS, MeetingFormatFile, PassStatus, RaceResult, ResultDriver,
    ResultEntry, ResultEvent, ResultEventKind, ResultGauges, ResultKind, ResultLength, ResultLevel,
    ResultLevels, ResultPenaltyKind, ResultPenaltyStatus, ResultRanking, ResultRound, SavedResult,
    TireKind,
};

use crate::podium::{self, Known as PodiumKnown};
use crate::protocol::{
    AnnouncementDto, CarRef, ConsumptionDto, DriverRef, EntrantDto, ErrorCode, FuelDto, GapDto,
    HeatDto, LaneDto, MeetingDto, MeetingStandingDto, Mode, PenaltyDto, PodiumDto, PodiumRanking,
    PracticeDto, PracticeStandingDto, ProfileRef, QualifyingDto, QualifyingPlanDto,
    QualifyingRunDto, QualifyingSeatDto, QualifyingStandingDto, RECENT_LAPS, RaceStatus,
    RankingDto, RefuelDto, ReplayDto, ReplayScope, RoundDto, RoundStandingsDto, SeatDto,
    SessionKind, Snapshot, StandingDto, StartLightsDto, StartModeDto, StartOrder, TeamRef,
    ThirstDto, TireRulesDto, TiresDto, TrackDto, WeatherComingDto, WeatherDto, lap_number,
};

/// The speeds a replay plays at.
pub const SPEEDS: [u32; 4] = [1, 2, 4, 8];

/// How long the views wait between the runs of a qualifying one at a time.
const BETWEEN_RUNS_MS: u64 = 5_000;
/// How long a heat's finish screen shows before the next heat.
const HEAT_SCREEN_MS: u64 = 10_000;
/// How long the winner screen (or the end of practice) shows at the end.
const END_SCREEN_MS: u64 = 20_000;

/// Lane colours for a track profile that is gone.
const LANE_COLORS: [&str; 8] = [
    "#3b82f6", "#ef4444", "#22c55e", "#eab308", "#a855f7", "#f97316", "#06b6d4", "#ec4899",
];

/// A lane of the track profile the run was driven on, if it is still there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownLane {
    pub name: Option<String>,
    pub color: String,
    pub length_cm: Option<u32>,
}

/// What a replay shows beside the result: the track's lanes as the result
/// keeps them, else as the track profile has them now, its logo, and the
/// drivers, cars and teams with their photos and melodies. Anything missing
/// is shown from the result.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub lanes: Vec<KnownLane>,
    pub logo: Option<String>,
    pub drivers: Vec<DriverRef>,
    pub cars: Vec<CarRef>,
    pub teams: Vec<TeamRef>,
    /// Whether the result came with a data import: who has no driver then
    /// is unknown. The replay sets it.
    pub imported: bool,
}

impl Known {
    /// The driver of a result as the drivers list has them now; the year
    /// of birth shows if it did at the run.
    fn driver(&self, driver: &ResultDriver) -> DriverRef {
        podium::known_driver(&self.drivers, driver)
    }

    fn car(&self, entry: &ResultEntry) -> Option<CarRef> {
        let car = entry.car.as_ref()?;
        Some(
            self.cars
                .iter()
                .find(|known| known.id == car.id)
                .cloned()
                .unwrap_or_else(|| CarRef {
                    id: car.id,
                    name: car.name.clone(),
                    scale: entry.scale,
                    photo: None,
                }),
        )
    }

    fn team(&self, entry: &ResultEntry) -> Option<TeamRef> {
        let team = entry.team.as_ref()?;
        Some(
            team.id
                .and_then(|id| self.teams.iter().find(|known| known.id == Some(id)))
                .cloned()
                .unwrap_or_else(|| TeamRef {
                    id: team.id,
                    name: team.name.clone(),
                    short_name: team.short_name.clone(),
                    spoken_name: None,
                    melody: None,
                }),
        )
    }

    /// The entry's driver or team as it was planned; `None` without a
    /// driver.
    fn entrant(&self, entry: &ResultEntry) -> Option<EntrantDto> {
        let drivers = entry.drivers.iter();
        Some(EntrantDto {
            driver: self.driver(entry.driver.as_ref()?),
            car: self.car(entry),
            team: self.team(entry),
            drivers: drivers.map(|driver| self.driver(driver)).collect(),
        })
    }

    fn podium(&self, ranking: PodiumRanking, result: &RaceResult) -> PodiumDto {
        let mut podium = podium::podium(
            ranking,
            result,
            PodiumKnown {
                drivers: &self.drivers,
                cars: &self.cars,
                teams: &self.teams,
            },
            None,
        );
        for entry in &mut podium.entries {
            entry.driver_unknown = self.imported && entry.driver.is_none();
        }
        podium
    }
}

/// The ids of every driver, car and team in `results`, to look them up
/// for [`Known`].
pub fn people_of<'a>(
    results: impl IntoIterator<Item = &'a RaceResult>,
) -> (BTreeSet<i64>, BTreeSet<i64>, BTreeSet<i64>) {
    let mut drivers = BTreeSet::new();
    let mut cars = BTreeSet::new();
    let mut teams = BTreeSet::new();
    for result in results {
        for entry in &result.entries {
            drivers.extend(entry.driver.iter().map(|driver| driver.id));
            drivers.extend(entry.drivers.iter().map(|driver| driver.id));
            let stints = entry.runs.iter().filter_map(|run| run.car.as_ref());
            cars.extend(entry.car.iter().chain(stints).map(|car| car.id));
            teams.extend(entry.team.as_ref().and_then(|team| team.id));
        }
    }
    (drivers, cars, teams)
}

/// A saved run as the race views replay it.
#[derive(Debug, Clone)]
pub struct Replay {
    result: i64,
    /// The name race control gave the run, if any.
    name: Option<String>,
    /// The first part (run, heat); a replay has at least one.
    first: Part,
    /// The parts after the first, in order.
    rest: Vec<Part>,
    /// The overall result of a race in heats: when its winner screen
    /// begins, and the screen.
    finale: Option<(u64, PodiumDto)>,
    /// The race in heats the parts are heats of.
    meeting: Option<MeetingContext>,
    /// The qualifying by turns the parts are runs of.
    turns: Option<TurnsContext>,
    known: Known,
    length_ms: u64,
    /// Every announcement, by the time of the replay.
    cues: Vec<(u64, AnnouncementDto)>,
}

impl Replay {
    /// The replay of `chosen`, one of `run`, the results of its run (the
    /// heats and overall result of a race in heats; `chosen` alone else).
    /// `None` when there is nothing to play: an overall result without its
    /// heats (imported, or its heats deleted).
    pub fn new(chosen: &SavedResult, run: &[SavedResult], known: Known) -> Option<Self> {
        let known = Known {
            imported: chosen.past.is_some(),
            ..known
        };
        let mut heats: Vec<&RaceResult> = run
            .iter()
            .map(|saved| &saved.result)
            .filter(|result| result.kind == ResultKind::Heat)
            .collect();
        heats.sort_by_key(|result| result.heat.map_or(0, |heat| heat.number));
        let overall = run
            .iter()
            .map(|saved| &saved.result)
            .find(|result| result.kind == ResultKind::Meeting);
        let meeting = match chosen.result.kind {
            ResultKind::Heat | ResultKind::Meeting if !heats.is_empty() => {
                Some(MeetingContext::new(&heats, overall, &known))
            }
            _ => None,
        };
        let turns = TurnsContext::of(&chosen.result, &known);
        let runs: Vec<(usize, RaceResult)> = turns.as_ref().map_or_else(Vec::new, |turns| {
            let runs = turns.driven.iter();
            runs.map(|&run| (run, chosen.result.of_run(run + 1)))
                .collect()
        });
        let played: Vec<(Option<usize>, &RaceResult)> = match chosen.result.kind {
            ResultKind::Meeting => heats
                .iter()
                .copied()
                .enumerate()
                .map(|(index, heat)| (Some(index), heat))
                .collect(),
            ResultKind::Heat => {
                let index = heats
                    .iter()
                    .position(|heat| heat.heat == chosen.result.heat)
                    .unwrap_or(0);
                vec![(Some(index), &chosen.result)]
            }
            _ if turns.is_some() => runs.iter().map(|(run, of)| (Some(*run), of)).collect(),
            _ => vec![(None, &chosen.result)],
        };
        let finale_wanted = chosen.result.kind == ResultKind::Meeting || turns.is_some();
        let one_by_one = turns.as_ref().is_some_and(|turns| turns.lane.is_some());
        let mut parts = Vec::new();
        let mut start = 0;
        let count = played.len();
        for (number, (heat, result)) in played.into_iter().enumerate() {
            let last = number + 1 == count;
            let screen = if one_by_one && !last {
                BETWEEN_RUNS_MS
            } else if heat.is_some() && !(last && finale_wanted) {
                HEAT_SCREEN_MS
            } else if finale_wanted {
                0
            } else {
                END_SCREEN_MS
            };
            let part = Part::new(result, start, heat, screen, &known);
            start = part.start + part.run_ms + part.screen_ms;
            parts.push(part);
        }
        let finale = finale_wanted.then(|| {
            if turns.is_some() {
                let podium = known.podium(PodiumRanking::Qualifying, &chosen.result);
                return (start, podium);
            }
            let podium = overall.map_or_else(
                || PodiumDto {
                    ranking: PodiumRanking::Race,
                    entries: Vec::new(),
                    track_record: None,
                    series: None,
                },
                |overall| known.podium(PodiumRanking::Race, overall),
            );
            (start, podium)
        });
        let length_ms = start + if finale.is_some() { END_SCREEN_MS } else { 0 };
        let mut cues: Vec<(u64, AnnouncementDto)> = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let last = index + 1 == parts.len();
            for (at, cue) in &part.cues {
                cues.push((part.start + at, cue.clone()));
            }
            let end = part.start + part.run_ms;
            if let (Some(turns), Some(run)) = (&turns, part.heat) {
                let standings = turns.standings(&parts[..=index], part.run_ms, true);
                if let Some(cue) = turns.run_over(run, &standings) {
                    cues.push((end, cue));
                }
                if last {
                    let winner = turns.leader(&turns.at_the_end);
                    cues.push((end, AnnouncementDto::MeetingOver { winner }));
                }
                continue;
            }
            match (part.heat, &meeting) {
                (Some(_), Some(_)) if last && finale_wanted => {
                    let winner = overall
                        .and_then(|overall| overall.entries.first())
                        .filter(|entry| !entry.disqualified)
                        .and_then(|entry| entry.driver.as_ref())
                        .map(|driver| known.driver(driver));
                    cues.push((end, AnnouncementDto::MeetingOver { winner }));
                }
                (Some(_), _) => {
                    let number = part.result.heat.map_or(index + 1, |heat| heat.number);
                    cues.push((end, AnnouncementDto::HeatOver { heat: number }));
                }
                (None, _) => {
                    if let Some(cue) = part.end_cue() {
                        cues.push((end, cue));
                    }
                }
            }
        }
        cues.sort_by_key(|(at, _)| *at);
        let mut parts = parts.into_iter();
        let first = parts.next()?;
        Some(Replay {
            result: chosen.id.0,
            name: chosen.name.clone(),
            first,
            rest: parts.collect(),
            finale,
            meeting,
            turns,
            known,
            length_ms,
            cues,
        })
    }

    /// How long the replay lasts, end screens included, in ms.
    pub fn length_ms(&self) -> u64 {
        self.length_ms
    }

    /// The id of the result replayed.
    pub fn result(&self) -> i64 {
        self.result
    }

    /// The name of the run played back, if it has one.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Where each part (run, heat) begins, in ms of the replay.
    pub fn part_starts(&self) -> Vec<u64> {
        std::iter::once(&self.first)
            .chain(&self.rest)
            .map(|part| part.start)
            .collect()
    }

    /// The announcements due after `from` up to `to` (both ms of the
    /// replay), in order.
    pub fn cues(&self, from: u64, to: u64) -> Vec<AnnouncementDto> {
        self.cues
            .iter()
            .filter(|(at, _)| *at > from && *at <= to)
            .map(|(_, cue)| cue.clone())
            .collect()
    }

    /// What the race views show at `at_ms` of the replay.
    pub fn snapshot(&self, at_ms: u64) -> Snapshot {
        let at_ms = at_ms.min(self.length_ms);
        if let Some((start, podium)) = &self.finale
            && at_ms >= *start
        {
            let last = self.rest.last().unwrap_or(&self.first);
            let mut snapshot = last.snapshot(last.run_ms, self);
            snapshot.state = RaceStatus::Over;
            snapshot.podium = Some(podium.clone());
            snapshot.heat_podium = None;
            if let Some(meeting) = snapshot.meeting.as_mut() {
                meeting.current_heat = None;
                for heat in &mut meeting.heats {
                    heat.driven = true;
                }
            }
            if let (Some(turns), Some(run)) = (&self.turns, last.heat) {
                let standings = turns.at_the_end.clone();
                snapshot.qualifying.plan = Some(turns.dto(run, None, true, standings));
            }
            return snapshot;
        }
        let parts: Vec<&Part> = std::iter::once(&self.first).chain(&self.rest).collect();
        let index = parts
            .iter()
            .rposition(|part| part.start <= at_ms)
            .unwrap_or(0);
        let part = parts[index];
        let time = at_ms.saturating_sub(part.start);
        let mut snapshot = part.snapshot(time, self);
        if let (Some(turns), Some(run)) = (&self.turns, part.heat) {
            let over = time >= part.run_ms;
            let current = if over {
                parts.get(index + 1).and_then(|part| part.heat)
            } else {
                Some(run)
            };
            let standings = turns.standings(parts[..=index].iter().copied(), time, over);
            snapshot.qualifying.plan = Some(turns.dto(run, current, over, standings));
        }
        snapshot
    }
}

/// The race in heats a replay's heats belong to, for the views' tables
/// and the finish screen of a heat.
#[derive(Debug, Clone)]
struct MeetingContext {
    format: MeetingFormatFile,
    entrants: Vec<EntrantDto>,
    /// The heats in driving order: round, seats, and the standings of the
    /// round right after it.
    heats: Vec<(RoundDto, Vec<SeatDto>, Vec<MeetingStandingDto>)>,
}

impl MeetingContext {
    fn new(heats: &[&RaceResult], overall: Option<&RaceResult>, known: &Known) -> Self {
        let mut entrants: Vec<EntrantDto> = Vec::new();
        let sources = overall.into_iter().chain(heats.iter().copied());
        for result in sources {
            for entry in &result.entries {
                let Some(driver) = &entry.driver else {
                    continue;
                };
                if entrants.iter().any(|known| known.driver.id == driver.id) {
                    continue;
                }
                entrants.extend(known.entrant(entry));
            }
        }
        let finals = heats.iter().any(|heat| {
            heat.heat
                .is_some_and(|heat| heat.round == ResultRound::Final)
        });
        let format = if finals {
            MeetingFormatFile::HeatsAndFinal {
                seeding: slotpilot_store::GroupSeedingFile::Consecutive,
                heat_rotation: None,
                finalists: None,
                final_rotation: None,
            }
        } else {
            MeetingFormatFile::Rotation {
                rotation: LaneRotationFile::Sequential,
            }
        };
        let heats = heats
            .iter()
            .map(|heat| {
                let round = match heat.heat.map(|heat| heat.round) {
                    Some(ResultRound::Final) => RoundDto::Final,
                    Some(ResultRound::Bracket) => RoundDto::Bracket,
                    _ => RoundDto::Heats,
                };
                let seats = heat
                    .entries
                    .iter()
                    .filter_map(|entry| {
                        Some(SeatDto {
                            lane: entry.lane? - 1,
                            driver: entry.driver.as_ref()?.id,
                            fuel: None,
                            tires: None,
                            metre_lap: None,
                            position: None,
                            starts_within_lap: false,
                            start_position: None,
                        })
                    })
                    .collect();
                let standings = heat
                    .standings_after
                    .iter()
                    .filter_map(|entry| {
                        Some(MeetingStandingDto {
                            driver: entry.driver.as_ref()?.id,
                            laps: entry.laps,
                            time_ms: entry.time_s.map_or(0, millis),
                            best_lap_ms: entry.best_lap_s.map(millis),
                            finalist: round == RoundDto::Final,
                            heats: entry.heats.unwrap_or(0),
                            consistency: None,
                            place: None,
                            metre_laps: entry.metre_lap,
                        })
                    })
                    .collect();
                (round, seats, standings)
            })
            .collect();
        MeetingContext {
            format,
            entrants,
            heats,
        }
    }

    /// The race in heats as the views see it during heat `shown`, before
    /// it is over or after.
    fn dto(&self, shown: usize, over: bool) -> MeetingDto {
        let after = if over {
            Some(shown)
        } else {
            shown.checked_sub(1)
        };
        let round = self.heats.get(shown).map_or(RoundDto::Heats, |heat| heat.0);
        let standings = after
            .and_then(|index| self.heats.get(index))
            .filter(|heat| heat.0 == round || over)
            .map(|heat| heat.2.clone())
            .unwrap_or_default();
        let next = shown + 1;
        MeetingDto {
            open_metre_laps: Vec::new(),
            format: self.format,
            order: StartOrder::Manual,
            qualifying_result: false,
            entrants: self.entrants.clone(),
            heats: self
                .heats
                .iter()
                .enumerate()
                .map(|(index, (round, seats, _))| HeatDto {
                    round: *round,
                    seats: seats.clone(),
                    driven: index < shown || (over && index == shown),
                })
                .collect(),
            current_heat: if over {
                (next < self.heats.len()).then_some(next)
            } else {
                Some(shown)
            },
            shown_heat: Some(shown),
            standings: standings.clone(),
            rounds: vec![RoundStandingsDto { round, standings }],
            bracket: None,
        }
    }
}

/// The qualifying by turns a replay's runs belong to: who drove when, for
/// the views' plan of the runs and the standings over all of them.
#[derive(Debug, Clone)]
struct TurnsContext {
    entrants: Vec<EntrantDto>,
    /// Who drove on which lane in each run.
    runs: Vec<Vec<QualifyingSeatDto>>,
    /// The runs driven, by index.
    driven: Vec<usize>,
    /// The lane all drove on one after another; `None` for groups.
    lane: Option<usize>,
    /// The standings of the result.
    at_the_end: Vec<QualifyingStandingDto>,
}

impl TurnsContext {
    /// Of `result`, unless it is of one run, does not say its runs (as those
    /// saved up to 0.3.0) or numbers them beyond [`MAX_QUALIFYING_RUNS`], or
    /// everyone went one after another but had a lane of their own on the
    /// views.
    fn of(result: &RaceResult, known: &Known) -> Option<Self> {
        let mut driven = result.runs_driven();
        // Lists are as long as the highest number of a run says, which a
        // result of another installation may have put anywhere.
        let numbers =
            (result.entries.iter()).flat_map(|entry| entry.runs.iter().map(|run| run.run));
        let known_runs = 1..=MAX_QUALIFYING_RUNS;
        if result.kind != ResultKind::Qualifying
            || driven.is_empty()
            || !(driven.iter().copied().chain(numbers)).all(|run| known_runs.contains(&run))
        {
            return None;
        }
        driven.iter_mut().for_each(|run| *run -= 1);
        let seats = result.entries.iter().flat_map(|entry| {
            let driver = entry.driver.as_ref().map(|driver| driver.id);
            entry.runs.iter().map(move |drive| (drive, driver))
        });
        let mut runs: Vec<Vec<QualifyingSeatDto>> = Vec::new();
        for (drive, driver) in seats {
            if runs.len() < drive.run {
                runs.resize(drive.run, Vec::new());
            }
            runs[drive.run - 1].push(QualifyingSeatDto {
                lane: drive.lane - 1,
                // Whoever takes turns is a driver.
                driver: driver?,
            });
        }
        for seats in &mut runs {
            seats.sort_by_key(|seat| seat.lane);
        }
        let lane = runs.first().and_then(|seats| seats.first())?.lane;
        let one_by_one = (runs.iter()).all(|seats| seats.len() == 1 && seats[0].lane == lane);
        let lanes = known.lanes.len();
        if one_by_one && (lanes == 0 || result.entries.len() <= lanes) {
            return None;
        }
        let entry_of = |id: i64| {
            let mut entries = result.entries.iter();
            entries.find(|entry| entry.driver.as_ref().is_some_and(|driver| driver.id == id))
        };
        let mut entrants: Vec<EntrantDto> = Vec::new();
        for seat in runs.iter().flatten() {
            if entrants.iter().any(|known| known.driver.id == seat.driver) {
                continue;
            }
            entrants.extend(entry_of(seat.driver).and_then(|entry| known.entrant(entry)));
        }
        let at_the_end = result.entries.iter().filter_map(|entry| {
            Some(QualifyingStandingDto {
                driver: entry.driver.as_ref()?.id,
                laps: entry.laps,
                best_lap_ms: entry.best_lap_s.map(millis),
                lane: entry.best_lap_s.and(entry.lane).map(|lane| lane - 1),
                finished: entry.finished,
                laps_deducted: entry.laps_deducted,
                disqualified: entry.disqualified,
            })
        });
        Some(TurnsContext {
            entrants,
            driven,
            lane: one_by_one.then_some(lane),
            at_the_end: at_the_end.collect(),
            runs,
        })
    }

    /// Where everyone stands over the runs of `parts` at `time` of the last
    /// of them, or once it is `over`.
    fn standings<'a>(
        &self,
        parts: impl IntoIterator<Item = &'a Part>,
        time: u64,
        over: bool,
    ) -> Vec<QualifyingStandingDto> {
        struct Held {
            dto: QualifyingStandingDto,
            /// Runs driven to their end, and the run of the best lap.
            finished: usize,
            best_in: usize,
        }
        let mut held: Vec<Held> = (self.entrants.iter())
            .map(|entrant| Held {
                dto: QualifyingStandingDto {
                    driver: entrant.driver.id,
                    laps: 0,
                    best_lap_ms: None,
                    lane: None,
                    finished: false,
                    laps_deducted: 0,
                    disqualified: false,
                },
                finished: 0,
                best_in: 0,
            })
            .collect();
        let mut parts = parts.into_iter().enumerate().peekable();
        while let Some((number, part)) = parts.next() {
            let now = parts.peek().is_none() && !over;
            let standings = if now {
                part.standings(time, false)
            } else {
                part.standings(part.run_ms, true)
            };
            for standing in standings {
                let row = part.rows.iter().find(|row| row.lane == standing.lane);
                let driver = row.and_then(|row| part.result.entries[row.entry].driver.as_ref());
                let Some(held) = driver
                    .and_then(|driver| held.iter_mut().find(|held| held.dto.driver == driver.id))
                else {
                    continue;
                };
                held.dto.laps += standing.laps;
                held.dto.laps_deducted += standing.laps_deducted;
                held.dto.disqualified = standing.disqualified;
                held.finished += usize::from(standing.finished);
                let best = standing.best_lap_ms;
                if best.is_some_and(|best| held.dto.best_lap_ms.is_none_or(|held| best < held)) {
                    held.dto.best_lap_ms = best;
                    held.dto.lane = Some(standing.lane);
                    held.best_in = number;
                }
            }
        }
        for held in &mut held {
            let runs = self.runs.iter().flatten();
            let to_drive = runs.filter(|seat| seat.driver == held.dto.driver).count();
            held.dto.finished = held.finished == to_drive;
        }
        held.sort_by_key(|held| {
            let best = held.dto.best_lap_ms;
            (held.dto.disqualified, best.is_none(), best, held.best_in)
        });
        held.into_iter().map(|held| held.dto).collect()
    }

    /// Who is first of `standings`, with a time.
    fn leader(&self, standings: &[QualifyingStandingDto]) -> Option<DriverRef> {
        let first = standings.first()?;
        if first.disqualified || first.best_lap_ms.is_none() {
            return None;
        }
        let mut entrants = self.entrants.iter();
        let first = entrants.find(|entrant| entrant.driver.id == first.driver)?;
        Some(first.driver.clone())
    }

    /// What is announced at the end of run `run`, after which `standings`
    /// are.
    fn run_over(&self, run: usize, standings: &[QualifyingStandingDto]) -> Option<AnnouncementDto> {
        let Some(lane) = self.lane else {
            return Some(AnnouncementDto::QualifyingGroupOver {
                group: run + 1,
                leader: self.leader(standings),
            });
        };
        let driver = self.runs.get(run)?.first()?.driver;
        let place = standings.iter().position(|s| s.driver == driver)?;
        Some(AnnouncementDto::QualifyingRunOver {
            lane,
            position: place + 1,
        })
    }

    /// The plan as the views see it with run `shown` on the lanes, before
    /// it is over or after.
    fn dto(
        &self,
        shown: usize,
        current: Option<usize>,
        over: bool,
        standings: Vec<QualifyingStandingDto>,
    ) -> QualifyingPlanDto {
        let runs = self.runs.iter().enumerate();
        QualifyingPlanDto {
            entrants: self.entrants.clone(),
            runs: runs
                .map(|(run, seats)| QualifyingRunDto {
                    seats: seats.clone(),
                    driven: self.driven.contains(&run) && (run < shown || (over && run == shown)),
                })
                .collect(),
            current_run: current,
            shown_run: Some(shown),
            standings,
        }
    }
}

/// One run of a replay.
#[derive(Debug, Clone)]
struct Part {
    /// When it begins, in ms of the replay; times below are from there.
    start: u64,
    result: RaceResult,
    kind: SessionKind,
    /// The heat of a race in heats or the run of a qualifying by turns it
    /// is, counting from 0.
    heat: Option<usize>,
    /// The lanes shown: the track's, or one per entry in a qualifying
    /// one at a time.
    lanes: Vec<KnownLane>,
    rows: Vec<Row>,
    segments: Vec<Segment>,
    /// When the run is over.
    run_ms: u64,
    /// How long its end screen shows.
    screen_ms: u64,
    cues: Vec<(u64, AnnouncementDto)>,
    /// The countdowns of the start lights, in order.
    countdowns: Vec<Countdown>,
    /// Whether the run had start lights.
    has_lights: bool,
    /// The weather, in a run with rain.
    weather: Option<PartWeather>,
    /// Of a practice whose drivers changed the result as saved, with one
    /// entry for everyone; `result` then has one for each of their stints,
    /// of which each lane shows the one under way.
    whole: Option<RaceResult>,
}

/// The weather of a run on its race clock (ms).
#[derive(Debug, Clone, Default)]
struct PartWeather {
    /// Phases of rain: from and, unless it rained until the end, to.
    rain: Vec<(u64, Option<u64>)>,
    /// Changes announced: when, when due, and whether rain comes.
    warnings: Vec<(u64, u64, bool)>,
}

impl PartWeather {
    /// The weather at race clock `clock`.
    fn at(&self, clock: u64) -> WeatherDto {
        let rain = self
            .rain
            .iter()
            .any(|&(from, to)| from <= clock && to.is_none_or(|to| clock < to));
        let coming = self
            .warnings
            .iter()
            .rev()
            .find(|&&(at, due, _)| at <= clock && clock < due)
            .map(|&(_, due, rain)| WeatherComingDto {
                rain,
                in_ms: due - clock,
            });
        WeatherDto { rain, coming }
    }
}

/// A run's own race clock: the whole run, or one participant's run in a
/// qualifying one at a time.
#[derive(Debug, Clone, Default)]
struct Segment {
    start: u64,
    end: u64,
    /// The race clock at the end, in ms.
    clock_end: u64,
    /// Where the race clock stood still during a pause: race clock and
    /// for how long, in ms.
    holds: Vec<(u64, u64)>,
    /// Pauses, from and to in ms of the part.
    pauses: Vec<(u64, u64)>,
}

impl Segment {
    /// The time in the part at race clock `clock` (ms); `after_hold`: after
    /// the race clock stood still there, e.g. for a resume.
    fn time_of(&self, clock: u64, after_hold: bool) -> u64 {
        let held: u64 = self
            .holds
            .iter()
            .filter(|(at, _)| *at < clock || (after_hold && *at == clock))
            .map(|(_, hold)| hold)
            .sum();
        self.start + clock + held
    }

    /// The race clock at `time` of the part.
    fn clock_at(&self, time: u64) -> u64 {
        let mut wall = time.saturating_sub(self.start);
        let mut clock = 0;
        for &(at, hold) in &self.holds {
            if wall <= at.saturating_sub(clock) {
                break;
            }
            // The pauses of a file may lie in any order.
            wall -= at.saturating_sub(clock);
            clock = clock.max(at);
            if wall <= hold {
                return clock.min(self.clock_end);
            }
            wall -= hold;
        }
        (clock + wall).min(self.clock_end)
    }

    /// Whether the race clock runs at `time` of the part: not before the
    /// run, while it stood still in a pause, nor after the end.
    fn clock_runs_at(&self, time: u64) -> bool {
        self.start <= time && self.clock_at(time) < self.clock_at(time + 1)
    }
}

/// An entry of a run and what it did when.
#[derive(Debug, Clone)]
struct Row {
    entry: usize,
    /// In a practice whose drivers changed, whose stint it is, by their
    /// entry in the result as saved; else as `entry`.
    owner: usize,
    /// From when and until when (`None`: the end) it is on its lane.
    from: u64,
    to: Option<u64>,
    /// The lane shown (counting from 0).
    lane: usize,
    segment: usize,
    laps: Vec<RowLap>,
    finish: Option<u64>,
    pits: Vec<u64>,
    penalties: Vec<(u64, ResultPenaltyKind)>,
    /// What its fuel and tire gauges did, if the result kept it.
    gauges: Option<RowGauges>,
}

impl Row {
    fn on_lane_at(&self, time: u64) -> bool {
        self.from <= time && self.to.is_none_or(|to| time < to)
    }
}

#[derive(Debug, Clone, Copy)]
struct RowLap {
    end: u64,
    time_ms: u64,
    /// Its time says nothing about the driving.
    off_pace: bool,
}

fn millis(seconds: f64) -> u64 {
    if seconds <= 0.0 {
        0
    } else {
        (seconds * 1_000.0).round() as u64
    }
}

fn counts(status: Option<PassStatus>) -> bool {
    matches!(
        status,
        Some(PassStatus::Lap | PassStatus::Finished | PassStatus::Penalty)
    )
}

/// The start lights' events of a run, each with whether it came before
/// the run's start (its race clock up to 0) rather than before a resume.
type LightsEvents<'a> = Vec<(&'a ResultEvent, bool)>;

fn is_lights(kind: ResultEventKind) -> bool {
    matches!(
        kind,
        ResultEventKind::Countdown | ResultEventKind::LightsOut | ResultEventKind::CountdownAborted
    )
}

/// The events of a result split into its runs (at every start after the
/// first, `by_start`; else one run), and apart from them the start lights'
/// events of each run. Other events before a start are left out.
fn split(
    events: &[ResultEvent],
    by_start: bool,
) -> (Vec<Vec<&ResultEvent>>, Vec<LightsEvents<'_>>) {
    let mut segments: Vec<Vec<&ResultEvent>> = vec![Vec::new()];
    let mut lights: Vec<LightsEvents<'_>> = vec![Vec::new()];
    // What waits for the next start or resume.
    let mut waiting: Vec<&ResultEvent> = Vec::new();
    let mut started = false;
    for event in events {
        if is_lights(event.kind) || event.at_s < 0.0 {
            waiting.push(event);
            continue;
        }
        match event.kind {
            ResultEventKind::Start => {
                if started && by_start {
                    segments.push(Vec::new());
                    lights.push(Vec::new());
                }
                let before = !started || by_start;
                started = true;
                let run = lights.last_mut().expect("one segment");
                run.extend(waiting.drain(..).map(|event| (event, before)));
            }
            ResultEventKind::Resume => {
                let run = lights.last_mut().expect("one segment");
                run.extend(waiting.drain(..).map(|event| (event, false)));
            }
            _ => {}
        }
        segments.last_mut().expect("one segment").push(event);
    }
    let run = lights.last_mut().expect("one segment");
    run.extend(waiting.drain(..).map(|event| (event, !started)));
    for run in &mut lights {
        run.retain(|(event, _)| is_lights(event.kind));
    }
    (segments, lights)
}

/// A countdown of the start lights in a part: its red lights from `begin`
/// (ms of the part), until the lights went out (`out`) or the countdown
/// was called off at `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Countdown {
    begin: u64,
    end: u64,
    out: bool,
}

/// How long a countdown lasts whose length the result does not say (one
/// before resuming while the race clock stood still): five red lights a
/// second apart and a hold of a second.
const STANDARD_COUNTDOWN_MS: u64 = 5_000;
/// How long before the first red light a replay begins.
const LEAD_MS: u64 = 1_000;
/// The longest countdown a replay shows before the start.
const MAX_LEAD_MS: u64 = 15_000;

/// What the fuel and tire gauges of an entry did, from its saved levels,
/// on the race clock (ms).
#[derive(Debug, Clone)]
struct RowGauges {
    fuel: Option<f64>,
    tires: Option<f64>,
    /// Whether it began on rain tires.
    rain: bool,
    /// In order; at the same moment fuel taken in and new tires before a
    /// lap, as the race does it.
    steps: Vec<(u64, Step)>,
}

#[derive(Debug, Clone, Copy)]
enum Step {
    /// Fuel rising evenly until `to` from `from_level` to `to_level`.
    Refuel {
        to: u64,
        from_level: f64,
        to_level: f64,
    },
    /// New tires: rain tires or slicks.
    Change { rain: bool },
    /// A lap completed: the levels it left and its pace by driving style.
    Lap {
        fuel: Option<f64>,
        tires: Option<f64>,
        pace: Option<f64>,
    },
}

impl Step {
    fn order(&self) -> u8 {
        match self {
            Step::Refuel { .. } => 0,
            Step::Change { .. } => 1,
            Step::Lap { .. } => 2,
        }
    }
}

/// What a gauge shows of the laps by driving style: the last lap's amount
/// and factor, and the amounts of the last judged laps.
#[derive(Debug, Default)]
struct UseSeen {
    last: Option<(f64, f64)>,
    judged: std::collections::VecDeque<f64>,
}

impl UseSeen {
    fn push(&mut self, amount: f64, pace: Option<f64>) {
        self.last = Some((amount, pace.unwrap_or(1.0)));
        if pace.is_some() {
            if self.judged.len() == slotpilot_core::ESTIMATED_FROM_LAPS {
                self.judged.pop_front();
            }
            self.judged.push_back(amount);
        }
    }

    /// The amount a lap is reckoned with: the average of the last judged
    /// laps by driving style, else `normal`.
    fn per_lap(&self, normal: f64, by_style: bool) -> f64 {
        let average = self.judged.iter().sum::<f64>() / self.judged.len().max(1) as f64;
        if by_style && !self.judged.is_empty() && average > 0.0 {
            average
        } else {
            normal
        }
    }

    fn consumption(&self, laps_left: u32, by_style: bool) -> Option<ConsumptionDto> {
        let (amount, factor) = self.last.filter(|_| by_style)?;
        Some(ConsumptionDto {
            last_lap_permille: (amount * 10.0).round().clamp(0.0, f64::from(u32::MAX)) as u32,
            thirst: if factor < 1.0 - 1e-9 {
                ThirstDto::Economical
            } else if factor > 1.0 + 1e-9 {
                ThirstDto::Thirsty
            } else {
                ThirstDto::Normal
            },
            laps_left,
        })
    }
}

impl RowGauges {
    /// From the levels kept; tires without wear (rain without tire wear)
    /// keep none, and stay at 100 % with only their changes.
    fn new(entry: &ResultEntry) -> Option<Self> {
        let no_levels = ResultLevels {
            start: ResultLevel {
                fuel: None,
                tires: None,
            },
            laps: Vec::new(),
            refuels: Vec::new(),
        };
        let levels = match (&entry.levels, &entry.tires) {
            (Some(levels), _) => levels,
            (None, Some(_)) => &no_levels,
            (None, None) => return None,
        };
        let mut steps: Vec<(u64, Step)> = Vec::new();
        for refuel in &levels.refuels {
            steps.push((
                millis(refuel.from_s),
                Step::Refuel {
                    to: millis(refuel.to_s),
                    from_level: refuel.from,
                    to_level: refuel.to,
                },
            ));
        }
        for change in entry.tires.iter().flat_map(|tires| &tires.changes) {
            steps.push((
                millis(change.at_s),
                Step::Change {
                    rain: change.tires == TireKind::Rain,
                },
            ));
        }
        for lap in &levels.laps {
            steps.push((
                millis(lap.at_s),
                Step::Lap {
                    fuel: lap.fuel,
                    tires: lap.tires,
                    pace: lap.pace,
                },
            ));
        }
        steps.sort_by_key(|(at, step)| (*at, step.order()));
        Some(RowGauges {
            fuel: levels.start.fuel,
            // Tires without levels: tires without wear.
            tires: levels.start.tires.or(entry.tires.as_ref().map(|_| 100.0)),
            rain: false,
            steps,
        })
    }

    /// Those of a stint that began at race clock `from` with a full tank
    /// and new tires, of the type last put on.
    fn anew_from(mut self, from: u64) -> Self {
        let before = self.steps.partition_point(|(at, _)| *at < from);
        for (_, step) in self.steps.drain(..before) {
            if let Step::Change { rain } = step {
                self.rain = rain;
            }
        }
        // Put on as the stint began: no change of tires.
        if let Some(index) = (self.steps.iter())
            .position(|(at, step)| *at == from && matches!(step, Step::Change { .. }))
            && let (_, Step::Change { rain }) = self.steps.remove(index)
        {
            self.rain = rain;
        }
        self.fuel = self.fuel.map(|_| 100.0);
        self.tires = self.tires.map(|_| 100.0);
        self
    }

    /// The tank and the tires at race clock `clock`, as the views showed
    /// them: levels as the last lap left them, fuel rising while it was
    /// taken in, new tires from their change on.
    fn at(&self, clock: u64, gauges: &ResultGauges) -> (Option<FuelDto>, Option<TiresDto>) {
        let mut fuel = self.fuel;
        let mut tires = self.tires;
        let mut rain = self.rain;
        let mut changes = 0;
        let mut refuelling = false;
        let mut fuel_use = UseSeen::default();
        let mut tire_use = UseSeen::default();
        for &(at, step) in &self.steps {
            if clock < at {
                break;
            }
            match step {
                Step::Refuel {
                    to,
                    from_level,
                    to_level,
                } => {
                    if clock >= to {
                        fuel = fuel.map(|_| to_level);
                    } else {
                        let share = (clock - at) as f64 / (to - at) as f64;
                        fuel = fuel.map(|_| from_level + (to_level - from_level) * share);
                        refuelling = true;
                    }
                }
                Step::Change { rain: wet } => {
                    tires = tires.map(|_| 100.0);
                    rain = wet;
                    changes += 1;
                }
                Step::Lap {
                    fuel: left,
                    tires: worn,
                    pace,
                } => {
                    if let (Some(before), Some(after)) = (fuel, left) {
                        fuel_use.push((before - after).max(0.0), pace);
                        fuel = Some(after);
                    }
                    if let (Some(before), Some(after)) = (tires, worn) {
                        tire_use.push((before - after).max(0.0), pace);
                        tires = Some(after);
                    }
                }
            }
        }
        let fuel = fuel.zip(gauges.fuel.as_ref()).map(|(level, rules)| {
            let per_lap = fuel_use.per_lap(rules.per_lap, rules.by_style);
            let laps_left = if per_lap > 0.0 {
                (level / per_lap - 1e-9).ceil().max(0.0) as u32
            } else {
                0
            };
            FuelDto {
                percent: level.clamp(0.0, 100.0).ceil() as u8,
                refuelling,
                low: level > 0.0 && level <= rules.low_level,
                empty: level <= 0.0,
                laps_left,
                low_level: rules.low_level.clamp(0.0, 100.0).round() as u8,
                consumption: fuel_use.consumption(laps_left, rules.by_style),
            }
        });
        let tires = tires.zip(gauges.tires.as_ref()).map(|(level, rules)| {
            let change_ms = millis(rules.change_s);
            let worn = rules.wear && level < rules.worn_level - 1e-9;
            let per_lap = tire_use.per_lap(rules.per_lap, rules.by_style);
            let laps_left = if worn || per_lap <= 0.0 {
                0
            } else {
                ((level - rules.worn_level) / per_lap + 1e-9)
                    .floor()
                    .max(0.0)
                    .min(f64::from(u32::MAX - 1)) as u32
                    + 1
            };
            TiresDto {
                percent: level.clamp(0.0, 100.0).ceil() as u8,
                rain,
                worn,
                // Standing for new tires: from the change time before
                // they came.
                changing_ms: self.steps.iter().find_map(|&(at, step)| {
                    let begun = at.saturating_sub(change_ms);
                    (matches!(step, Step::Change { .. }) && begun <= clock && clock < at)
                        .then(|| clock - begun)
                }),
                changes,
                consumption: tire_use.consumption(laps_left, rules.by_style),
            }
        });
        (fuel, tires)
    }

    /// The reminder level a gauge showed at race clock `clock`, as
    /// announced: the lowest of `reminders` at or above the level.
    fn reminder_at(&self, clock: u64, gauges: &ResultGauges, fuel: bool) -> Option<u8> {
        let (tank, tires) = self.at(clock, gauges);
        let (percent, reminders) = if fuel {
            (tank?.percent, &gauges.fuel.as_ref()?.reminders)
        } else {
            (tires?.percent, &gauges.tires.as_ref()?.reminders)
        };
        reminders
            .iter()
            .copied()
            .filter(|reminder| percent <= *reminder)
            .min()
    }
}

/// Five-light start lights with nothing counting, `green` or `yellow`: a
/// saved result keeps no start mode, so a replay shows every countdown as
/// five-light start lights.
fn f1_lights(green: bool, yellow: bool) -> StartLightsDto {
    StartLightsDto {
        mode: StartModeDto::F1,
        counting: false,
        step: 0,
        red: 0,
        green,
        yellow,
        ambers: 0,
        false_starts: Vec::new(),
        false_start_rows: Vec::new(),
    }
}

/// How far apart the red lights come on, and how many there are.
const LIGHT_INTERVAL_MS: u64 = slotpilot_core::start_lights::LIGHT_INTERVAL.as_millis() as u64;
const RED_LIGHTS: u8 = slotpilot_core::start_lights::RED_LIGHTS;
/// How long the green light shows after the start.
const GREEN_MS: u64 = slotpilot_core::start_lights::GREEN_FOR.as_millis() as u64;

/// Milliseconds of a race clock that may be negative (before the start).
fn signed_millis(seconds: f64) -> i64 {
    (seconds * 1_000.0).round() as i64
}

/// From when and until when, in seconds of the race clock, each stint of a
/// practice whose drivers changed lasted, by the entries of `stints`, its
/// result by stint.
fn stint_times(stints: &RaceResult) -> Vec<(f64, Option<f64>)> {
    use ResultEventKind as K;
    let of = |entry: &ResultEntry| {
        let run = entry.runs.first().map(|run| run.run);
        let on_lane = || {
            let events = stints.events.iter();
            events.filter(|event| event.lane == entry.lane)
        };
        let from = on_lane().rfind(|event| match event.kind {
            K::PutOnLane => event.run == run,
            K::TakenOffLane => entry.driver.is_none() && event.run < run,
            _ => false,
        });
        let to = on_lane().find(|event| match event.kind {
            K::PutOnLane => event.run > run,
            K::TakenOffLane => event.run == run,
            _ => false,
        });
        (from.map_or(0.0, |event| event.at_s), to.map(|to| to.at_s))
    };
    stints.entries.iter().map(of).collect()
}

impl Part {
    fn new(
        result: &RaceResult,
        start: u64,
        heat: Option<usize>,
        screen_ms: u64,
        known: &Known,
    ) -> Self {
        let kind = match result.kind {
            ResultKind::Practice => SessionKind::Practice,
            ResultKind::Qualifying => SessionKind::Qualifying,
            _ if result.mini => SessionKind::Mini,
            _ => SessionKind::Race,
        };
        let stints = result.by_stint();
        let whole = stints.is_some().then(|| result.clone());
        let result = stints.as_ref().unwrap_or(result);
        let times = stints.as_ref().map(stint_times);
        // Whose stint, and in which of them, an event of a practice whose
        // drivers changed belongs to.
        let same_stint = |event: &ResultEvent, entry: &ResultEntry| {
            times.is_none() || event.run == entry.runs.first().map(|run| run.run)
        };
        let by_events = result
            .events
            .iter()
            .any(|event| event.kind == ResultEventKind::Pass && counts(event.pass));
        let (groups, lights) = split(&result.events, by_events);
        // A qualifying one at a time drives every run on one lane: each
        // entry gets a lane of its own on the views.
        let entry_lanes: Vec<Option<usize>> = result.entries.iter().map(|e| e.lane).collect();
        let unique = entry_lanes.iter().all(Option::is_some)
            && (times.is_some()
                || entry_lanes.iter().collect::<BTreeSet<_>>().len() == entry_lanes.len());
        let lane_info = |lane: usize| {
            known.lanes.get(lane).cloned().unwrap_or_else(|| KnownLane {
                name: None,
                color: LANE_COLORS[lane % LANE_COLORS.len()].to_owned(),
                length_cm: None,
            })
        };
        let lanes: Vec<KnownLane> = if unique {
            let most = entry_lanes.iter().flatten().max().copied().unwrap_or(0);
            (0..most.max(known.lanes.len())).map(lane_info).collect()
        } else {
            entry_lanes
                .iter()
                .map(|lane| lane_info(lane.map_or(0, |lane| lane - 1)))
                .collect()
        };
        // Which entry drove which run: as the result says, else by lane,
        // else (one at a time) by the first lap's time, else in order.
        let mut segment_of: Vec<Option<usize>> = vec![None; result.entries.len()];
        for (index, entry) in result.entries.iter().enumerate() {
            if times.is_some() {
                segment_of[index] = Some(0);
                continue;
            }
            let run = entry.runs.first().map(|drive| drive.run);
            segment_of[index] = run.and_then(|run| {
                let mut groups = groups.iter();
                groups.position(|events| events.iter().any(|event| event.run == Some(run)))
            });
        }
        if segment_of.iter().any(Option::is_some) {
            // It says so.
        } else if unique {
            for (index, entry) in result.entries.iter().enumerate() {
                segment_of[index] = groups
                    .iter()
                    .position(|events| {
                        events
                            .iter()
                            .any(|e| e.kind == ResultEventKind::Pass && e.lane == entry.lane)
                    })
                    .or(Some(0));
            }
        } else {
            for (number, events) in groups.iter().enumerate() {
                let passes: Vec<&&ResultEvent> = events
                    .iter()
                    .filter(|e| e.kind == ResultEventKind::Pass && e.pass.is_some())
                    .collect();
                let Some(lane) = passes.first().and_then(|e| e.lane) else {
                    continue;
                };
                let first_lap = passes.iter().position(|e| counts(e.pass)).map(|index| {
                    let end = passes[index].at_s;
                    let before = index.checked_sub(1).map_or(0.0, |i| passes[i].at_s);
                    millis(end - before)
                });
                let free = |index: &usize| {
                    segment_of[*index].is_none() && result.entries[*index].lane == Some(lane)
                };
                let candidates: Vec<usize> = (0..result.entries.len()).filter(free).collect();
                let matching = candidates.iter().copied().find(|&index| {
                    let entry = &result.entries[index];
                    let saved = entry
                        .timed_laps
                        .first()
                        .map(|lap| lap.time_s)
                        .or(entry.lap_times_s.first().copied())
                        .map(millis);
                    first_lap.is_some()
                        && saved
                            .zip(first_lap)
                            .is_some_and(|(a, b)| a.abs_diff(b) <= 2)
                });
                if let Some(index) = matching.or(candidates.first().copied()) {
                    segment_of[index] = Some(number);
                }
            }
        }
        // The race clock of each run, with its pauses; a run with start
        // lights begins a little before its countdown.
        let mut segments: Vec<Segment> = Vec::new();
        let mut begin = 0;
        for (number, events) in groups.iter().enumerate() {
            let lead = lights[number]
                .iter()
                .rev()
                .find(|(event, before)| *before && event.kind == ResultEventKind::Countdown)
                .map_or(0, |(event, _)| {
                    (signed_millis(-event.at_s).max(0) as u64 + LEAD_MS).min(MAX_LEAD_MS)
                });
            let run_start = if number == 0 {
                lead
            } else {
                begin + lead.saturating_sub(BETWEEN_RUNS_MS)
            };
            let mut holds = Vec::new();
            let mut paused: Vec<(u64, Option<u64>)> = Vec::new();
            for (index, event) in events.iter().enumerate() {
                if matches!(
                    event.kind,
                    ResultEventKind::Pause
                        | ResultEventKind::Chaos
                        | ResultEventKind::ConnectionLost
                ) {
                    // Chaos and a lost connection come with the pause they
                    // made; count it once.
                    if paused
                        .last()
                        .is_some_and(|(at, to)| to.is_none() && *at == millis(event.at_s))
                    {
                        continue;
                    }
                    let at = millis(event.at_s);
                    let resume = events[index + 1..]
                        .iter()
                        .find(|e| e.kind == ResultEventKind::Resume)
                        .map(|e| millis(e.at_s));
                    if let (Some(duration), Some(resume)) = (event.duration_s, resume) {
                        let hold = millis(duration).saturating_sub(resume.saturating_sub(at));
                        if hold > 0 {
                            holds.push((at, hold));
                        }
                    }
                    paused.push((at, resume));
                }
            }
            let laps_end = result
                .entries
                .iter()
                .enumerate()
                .filter(|(index, _)| segment_of[*index] == Some(number) || !by_events)
                .flat_map(|(_, entry)| {
                    entry
                        .timed_laps
                        .iter()
                        .map(|lap| millis(lap.end_s))
                        .chain(Some(millis(entry.lap_times_s.iter().sum())))
                })
                .max()
                .unwrap_or(0);
            let clock_end = events
                .iter()
                .find(|e| e.kind == ResultEventKind::End)
                .map(|e| millis(e.at_s))
                .unwrap_or_else(|| {
                    events
                        .iter()
                        .map(|e| millis(e.at_s))
                        .max()
                        .unwrap_or(0)
                        .max(if by_events { 0 } else { laps_end })
                });
            let mut segment = Segment {
                start: run_start,
                end: 0,
                clock_end,
                holds,
                pauses: Vec::new(),
            };
            segment.end = segment.time_of(clock_end, true);
            segment.pauses = paused
                .iter()
                .map(|&(at, to)| {
                    let from = segment.time_of(at, false);
                    let to = to.map_or(segment.end, |to| segment.time_of(to, true));
                    (from, to)
                })
                .collect();
            begin = segment.end + BETWEEN_RUNS_MS;
            segments.push(segment);
        }
        let run_ms = segments.last().map_or(0, |segment| segment.end);
        // The countdowns of the start lights.
        let mut countdowns = Vec::new();
        for (number, run) in lights.iter().enumerate() {
            let segment = &segments[number];
            // When a start lights' event came: before the start on the
            // run's clock, else at its race clock (after a pause there).
            let time = |event: &ResultEvent, before: bool| -> u64 {
                if before {
                    (segment.start as i64 + signed_millis(event.at_s)).max(0) as u64
                } else {
                    segment.time_of(millis(event.at_s), true)
                }
            };
            for (index, &(event, before)) in run.iter().enumerate() {
                if event.kind != ResultEventKind::Countdown {
                    continue;
                }
                let Some(&(ending, ending_before)) = run.get(index + 1) else {
                    continue;
                };
                let out = ending.kind == ResultEventKind::LightsOut;
                let end = time(ending, ending_before);
                let begin = if before {
                    time(event, true)
                } else if millis(ending.at_s) > millis(event.at_s) {
                    segment.time_of(millis(event.at_s), false)
                } else if out {
                    // The race clock stood still: as long as usual.
                    end.saturating_sub(STANDARD_COUNTDOWN_MS)
                        .max(segment.time_of(millis(event.at_s), false))
                } else {
                    continue;
                };
                countdowns.push(Countdown { begin, end, out });
            }
        }
        let has_lights = lights.iter().any(|run| !run.is_empty());
        // The weather: phases of rain and the changes announced, on the
        // race clock.
        let mut rain: Vec<(u64, Option<u64>)> = result
            .rain
            .iter()
            .map(|phase| (millis(phase.from_s), phase.to_s.map(millis)))
            .collect();
        if rain.is_empty() {
            for event in &result.events {
                match event.kind {
                    ResultEventKind::RainStart => rain.push((millis(event.at_s), None)),
                    ResultEventKind::RainEnd => {
                        if let Some(phase) = rain.last_mut().filter(|phase| phase.1.is_none()) {
                            phase.1 = Some(millis(event.at_s));
                        }
                    }
                    _ => {}
                }
            }
        }
        let warnings: Vec<(u64, u64, bool)> = result
            .events
            .iter()
            .filter(|event| event.kind == ResultEventKind::RainWarning && event.at_s >= 0.0)
            .map(|event| {
                let at = millis(event.at_s);
                let due = at + event.duration_s.map_or(0, millis);
                (at, due, event.tires == Some(TireKind::Rain))
            })
            .collect();
        let has_weather = !rain.is_empty()
            || !warnings.is_empty()
            || result.events.iter().any(|event| {
                matches!(
                    event.kind,
                    ResultEventKind::RainStart | ResultEventKind::RainEnd
                )
            });
        // Where each entry was shown and what it did when.
        let mut rows = Vec::new();
        for (index, entry) in result.entries.iter().enumerate() {
            let lane = if unique {
                entry.lane.map_or(index, |lane| lane - 1)
            } else {
                index
            };
            let segment_index = segment_of[index].unwrap_or(0);
            let segment = &segments[segment_index];
            let passes: Vec<&ResultEvent> = if by_events && segment_of[index].is_some() {
                groups[segment_index]
                    .iter()
                    .copied()
                    .filter(|e| e.kind == ResultEventKind::Pass && e.lane == entry.lane)
                    .filter(|e| same_stint(e, entry))
                    .collect()
            } else {
                Vec::new()
            };
            let counted: Vec<(usize, &ResultEvent)> = passes
                .iter()
                .enumerate()
                .filter(|(_, e)| counts(e.pass) || e.pass == Some(PassStatus::Started))
                .map(|(i, e)| (i, *e))
                .collect();
            let laps: Vec<RowLap> = if by_events {
                let mut laps = Vec::new();
                let mut before = 0.0;
                for (_, event) in &counted {
                    if counts(event.pass) {
                        let number = laps.len();
                        let (time_ms, off_pace) = if entry.timed_laps.len() == count_laps(&counted)
                        {
                            let lap = &entry.timed_laps[number];
                            (millis(lap.time_s), lap.off_pace)
                        } else if entry.lap_times_s.len() == count_laps(&counted) {
                            (millis(entry.lap_times_s[number]), entry.is_off_pace(number))
                        } else {
                            (millis(event.at_s - before), false)
                        };
                        laps.push(RowLap {
                            end: segment.time_of(millis(event.at_s), false),
                            time_ms,
                            off_pace,
                        });
                    }
                    before = event.at_s;
                }
                laps
            } else if !entry.timed_laps.is_empty() && result.kind != ResultKind::Qualifying {
                entry
                    .timed_laps
                    .iter()
                    .map(|lap| RowLap {
                        end: segment.time_of(millis(lap.end_s), false),
                        time_ms: millis(lap.time_s),
                        off_pace: lap.off_pace,
                    })
                    .collect()
            } else {
                let mut end = 0.0;
                entry
                    .lap_times_s
                    .iter()
                    .enumerate()
                    .map(|(index, time)| {
                        end += time;
                        RowLap {
                            end: segment.time_of(millis(end), false),
                            time_ms: millis(*time),
                            off_pace: entry.is_off_pace(index),
                        }
                    })
                    .collect()
            };
            let finish = entry.finished.then(|| {
                passes
                    .iter()
                    .find(|e| e.pass == Some(PassStatus::Finished))
                    .map(|e| segment.time_of(millis(e.at_s), false))
                    .or(laps.last().map(|lap| lap.end))
                    .unwrap_or(run_ms)
            });
            let run = entry.runs.first().map(|run| run.run);
            let owner = whole.as_ref().and_then(|whole| {
                let of = |e: &ResultEntry| e.runs.iter().any(|stint| Some(stint.run) == run);
                whole.entries.iter().position(of)
            });
            let (from_s, to_s) = times.as_ref().map_or((0.0, None), |times| times[index]);
            let at = |at_s: f64| segment.time_of(millis(at_s), false);
            // A stint does not say its own.
            let stops = match (&whole, owner) {
                (Some(whole), Some(owner)) => &whole.entries[owner].pit_stops,
                _ => &entry.pit_stops,
            };
            let pits = (stops.iter())
                .filter(|stop| from_s <= stop.at_s && to_s.is_none_or(|to| stop.at_s < to))
                .map(|stop| segment.time_of(millis(stop.at_s), false))
                .collect();
            let penalties = result
                .penalties
                .iter()
                .filter(|penalty| {
                    penalty.lane == entry.lane
                        && penalty.driver.as_ref().map(|d| d.id)
                            == entry.driver.as_ref().map(|d| d.id)
                        && penalty.status != ResultPenaltyStatus::Revoked
                })
                .filter_map(|penalty| {
                    let at = penalty
                        .at_s
                        .map_or(run_ms, |at| segment.time_of(millis(at), false));
                    let kind = match (penalty.penalty, penalty.status) {
                        (
                            ResultPenaltyKind::StopAndGo { replacement_ms },
                            ResultPenaltyStatus::Replaced,
                        ) => ResultPenaltyKind::Time {
                            time_ms: replacement_ms,
                        },
                        (ResultPenaltyKind::StopAndGo { .. }, _) => return None,
                        (kind, _) => kind,
                    };
                    Some((at, kind))
                })
                .collect();
            let gauges = RowGauges::new(entry);
            rows.push(Row {
                entry: index,
                owner: owner.unwrap_or(index),
                from: if from_s > 0.0 { at(from_s) } else { 0 },
                to: to_s.map(at),
                lane,
                segment: segment_index,
                laps,
                finish,
                pits,
                penalties,
                gauges: match from_s > 0.0 {
                    true => gauges.map(|gauges| gauges.anew_from(millis(from_s))),
                    false => gauges,
                },
            });
        }
        // What was announced, on the lanes shown.
        let mut cues = Vec::new();
        for (number, events) in groups.iter().enumerate() {
            let segment = &segments[number];
            let shown_row = |event: &ResultEvent| -> Option<&Row> {
                let lane = event.lane?;
                rows.iter().find(|row| {
                    let entry = &result.entries[row.entry];
                    entry.lane == Some(lane)
                        && (unique || row.segment == number)
                        && same_stint(event, entry)
                })
            };
            let last = number + 1 == groups.len();
            for event in events {
                let after_hold = event.kind == ResultEventKind::Resume;
                let at = segment.time_of(millis(event.at_s), after_hold);
                // A participant's run ends on the lane it was shown on.
                let row = if event.kind == ResultEventKind::End {
                    rows.iter().find(|row| row.segment == number)
                } else {
                    shown_row(event)
                };
                let entry = row.map(|row| &result.entries[row.entry]);
                let lane = row.map(|row| row.lane);
                let Some(mut cue) = cue_of(event, lane, entry, result, known, last, kind) else {
                    continue;
                };
                if let (AnnouncementDto::LapCompleted { lap, .. }, Some(row)) = (&mut cue, row) {
                    // Counted over all stints of who drives.
                    *lap += (rows.iter())
                        .filter(|r| r.owner == row.owner && r.from < row.from)
                        .map(|r| r.laps.len())
                        .sum::<usize>();
                }
                cues.push((at, cue));
            }
        }
        Part {
            start,
            result: result.clone(),
            kind,
            heat,
            lanes,
            rows,
            segments,
            run_ms,
            screen_ms,
            cues,
            countdowns,
            has_lights,
            weather: has_weather.then_some(PartWeather { rain, warnings }),
            whole,
        }
    }

    /// What lane `lane` shows at `time`: its entry, in a practice whose
    /// drivers changed the stint under way there.
    fn row_on(&self, lane: usize, time: u64) -> Option<&Row> {
        self.rows
            .iter()
            .rev()
            .find(|row| row.lane == lane && row.on_lane_at(time))
    }

    /// Where everyone who drove until `time` stands in a practice whose
    /// drivers changed; empty in any other run and until the first change.
    fn practice_standings(&self, time: u64, over: bool, known: &Known) -> Vec<PracticeStandingDto> {
        let Some(whole) = &self.whole else {
            return Vec::new();
        };
        // Also one who only left their lane.
        let changed =
            |row: &Row| (0 < row.from && row.from <= time) || row.to.is_some_and(|to| to <= time);
        if !self.rows.iter().any(changed) {
            return Vec::new();
        }
        let mut standings: Vec<(usize, PracticeStandingDto)> = Vec::new();
        for (owner, entry) in whole.entries.iter().enumerate() {
            let of_owner = |row: &&Row| row.owner == owner && row.from <= time;
            let Some(last) = self.rows.iter().rfind(of_owner) else {
                continue;
            };
            let laps: Vec<(usize, RowLap)> = (self.rows.iter().filter(of_owner))
                .flat_map(|row| row.laps.iter().map(|lap| (row.lane, *lap)))
                .filter(|(_, lap)| over || lap.end <= time)
                .collect();
            let stint = &self.result.entries[last.entry];
            if entry.driver.is_none() && laps.is_empty() {
                continue;
            }
            let best = laps.iter().min_by_key(|(_, lap)| lap.time_ms);
            let dto = PracticeStandingDto {
                driver: stint.driver.as_ref().map(|driver| known.driver(driver)),
                car: known.car(stint),
                team: known.team(stint),
                on_lane: last.on_lane_at(time).then_some(last.lane),
                laps: laps.len(),
                last_lap_ms: laps.last().map(|(_, lap)| lap.time_ms),
                best_lap_ms: best.map(|(_, lap)| lap.time_ms),
                lane: best.map_or(last.lane, |(lane, _)| *lane),
                finished: over && entry.finished,
            };
            standings.push((entry.position, dto));
        }
        standings.sort_by_key(|(position, dto)| match over {
            true => (*position, false, None),
            false => (0, dto.best_lap_ms.is_none(), dto.best_lap_ms),
        });
        standings.into_iter().map(|(_, dto)| dto).collect()
    }

    /// What the views announce at the end of the run, after its last run's
    /// end: the winner of a race or the pole of a qualifying.
    fn end_cue(&self) -> Option<AnnouncementDto> {
        let winner = self
            .result
            .entries
            .first()
            .filter(|entry| !entry.disqualified)
            .and_then(|entry| {
                self.rows
                    .iter()
                    .find(|row| std::ptr::eq(&self.result.entries[row.entry], entry))
            })
            .map(|row| row.lane);
        match self.kind {
            SessionKind::Practice => None,
            _ => Some(AnnouncementDto::RaceOver { winner }),
        }
    }

    fn snapshot(&self, time: u64, replay: &Replay) -> Snapshot {
        let over = time >= self.run_ms;
        let segment_index = self
            .segments
            .iter()
            .rposition(|segment| segment.start <= time)
            .unwrap_or(0);
        let segment = &self.segments[segment_index];
        let between = !over && time >= segment.end;
        // Before the first run began: its start lights count down.
        let waiting = time < segment.start;
        let paused = segment
            .pauses
            .iter()
            .any(|&(from, to)| from <= time && time < to);
        let state = if over {
            if self.heat.is_some() {
                RaceStatus::BetweenRuns
            } else {
                RaceStatus::Over
            }
        } else if between || (waiting && self.heat.is_some()) {
            RaceStatus::BetweenRuns
        } else if waiting {
            RaceStatus::Setup
        } else if paused {
            RaceStatus::Paused
        } else {
            RaceStatus::Running
        };
        let elapsed_ms = segment.clock_at(time);
        let standings = self.standings(time, over);
        let gauges = self.result.gauges.as_ref();
        let mode = match self.result.length {
            Some(ResultLength::Laps { laps }) => Mode::Laps { laps },
            Some(ResultLength::Time { duration_s }) => Mode::Time {
                duration_ms: millis(duration_s),
            },
            None => Mode::Laps { laps: 0 },
        };
        let known = &replay.known;
        let lanes = self
            .lanes
            .iter()
            .enumerate()
            .map(|(index, lane)| {
                let row = self.row_on(index, time);
                let entry = row.map(|row| &self.result.entries[row.entry]);
                let clock_s = row.map_or(0.0, |row| {
                    self.segments[row.segment].clock_at(time) as f64 / 1_000.0
                });
                let driver = entry.and_then(|entry| {
                    let id = entry.driver_at(clock_s)?;
                    let named = entry
                        .drivers
                        .iter()
                        .chain(entry.driver.as_ref())
                        .find(|driver| driver.id == id)?;
                    Some(known.driver(named))
                });
                let driver_unknown = known.imported && entry.is_some() && driver.is_none();
                let car = entry.and_then(|entry| known.car(entry));
                LaneDto {
                    name: lane.name.clone(),
                    color: lane.color.clone(),
                    scale: entry
                        .and_then(|entry| entry.scale)
                        .or(car.as_ref().and_then(|car| car.scale)),
                    driver,
                    car,
                    team: entry.and_then(|entry| known.team(entry)),
                    drivers: entry.map_or_else(Vec::new, |entry| {
                        entry
                            .drivers
                            .iter()
                            .map(|driver| known.driver(driver))
                            .collect()
                    }),
                    refuel: RefuelDto::None,
                    // A replay shows no countdowns to a lane's green.
                    green_in_ms: None,
                    length_cm: lane.length_cm,
                    driver_unknown,
                }
            })
            .collect();
        let run_rows = if over {
            Vec::new()
        } else {
            let wanted = if between {
                segment_index + 1
            } else {
                segment_index
            };
            self.rows
                .iter()
                .filter(|row| row.segment == wanted)
                .map(|row| row.lane)
                .collect()
        };
        let ranking = if self.kind == SessionKind::Qualifying {
            PodiumRanking::Qualifying
        } else {
            PodiumRanking::Race
        };
        let podium = (over && self.heat.is_none() && self.kind != SessionKind::Practice)
            .then(|| known.podium(ranking, &self.result));
        let heat_podium =
            (over && self.heat.is_some()).then(|| known.podium(ranking, &self.result));
        let meeting = self
            .heat
            .zip(replay.meeting.as_ref())
            .map(|(heat, meeting)| meeting.dto(heat, over));
        Snapshot {
            kind: self.kind,
            state,
            track: TrackDto {
                id: self.result.track.id.clone(),
                name: self.result.track.name.clone(),
                logo: known.logo.clone(),
                lanes,
                power_relays: false,
                chaos_buttons: false,
                shared_chaos: Vec::new(),
                marks_per_lap: self.result.marks_per_lap,
            },
            race_profile: ProfileRef {
                id: self.result.race_profile.id.clone(),
                name: self.result.race_profile.name.clone(),
            },
            mode,
            fuel: gauges.is_some_and(|gauges| gauges.fuel.is_some()),
            fuel_reminders: gauges
                .and_then(|gauges| gauges.fuel.as_ref())
                .map_or_else(Vec::new, |fuel| fuel.reminders.clone()),
            tires: gauges
                .and_then(|gauges| gauges.tires.as_ref())
                .map(|tires| TireRulesDto {
                    wear: tires.wear,
                    reminders: tires.reminders.clone(),
                    worn_level: if tires.wear {
                        tires.worn_level.clamp(0.0, 100.0).round() as u8
                    } else {
                        0
                    },
                    change_ms: millis(tires.change_s),
                }),
            weather: self.weather.as_ref().map(|weather| {
                if state == RaceStatus::Running || state == RaceStatus::Paused {
                    weather.at(elapsed_ms)
                } else {
                    WeatherDto {
                        rain: false,
                        coming: None,
                    }
                }
            }),
            knockout: None,
            elapsed_ms,
            race_clock_running: !over && segment.clock_runs_at(time),
            track_record_ms: None,
            standings,
            practice: PracticeDto {
                ranking: RankingDto::BestLap,
                time_limit_ms: match self.result.length {
                    Some(ResultLength::Time { duration_s }) => Some(millis(duration_s)),
                    _ => None,
                },
                standings: self.practice_standings(time, over, known),
            },
            qualifying: QualifyingDto {
                length: mode,
                lane: replay.turns.as_ref().and_then(|turns| turns.lane),
                run: if self.kind == SessionKind::Qualifying {
                    run_rows
                } else {
                    Vec::new()
                },
                plan: None,
            },
            meeting,
            start_lights: self.lights_at(time, state),
            track_power: matches!(
                state,
                RaceStatus::Running | RaceStatus::BetweenRuns | RaceStatus::Setup
            ),
            power_cut: Vec::new(),
            pursuit_without_qualifying: false,
            pursuit_preview: Vec::new(),
            ready: None,
            drivers_without_lane: Vec::new(),
            open_metre_lap_lanes: Vec::new(),
            chaos_switches: Vec::new(),
            sensor_bounce: Vec::new(),
            penalties: Vec::new(),
            corrections: Vec::new(),
            podium,
            heat_podium,
            series_choice: None,
            next_run_name: None,
            evening: None,
        }
    }

    /// The start lights at `time` in `state`, as the race views showed
    /// them: red ones counting down, green for a while after they went
    /// out, yellow during a pause but in practice; `None` without start
    /// lights and when none is on.
    fn lights_at(&self, time: u64, state: RaceStatus) -> Option<StartLightsDto> {
        if !self.has_lights {
            return None;
        }
        if let Some(countdown) = self
            .countdowns
            .iter()
            .find(|countdown| countdown.begin <= time && time < countdown.end)
        {
            let on = (time - countdown.begin) / LIGHT_INTERVAL_MS + 1;
            let red = on.min(u64::from(RED_LIGHTS)) as u8;
            return Some(StartLightsDto {
                counting: true,
                step: red,
                red,
                ..f1_lights(false, false)
            });
        }
        let green = state == RaceStatus::Running
            && self.countdowns.iter().any(|countdown| {
                countdown.out && countdown.end <= time && time < countdown.end + GREEN_MS
            });
        let yellow = state == RaceStatus::Paused && self.kind != SessionKind::Practice;
        (green || yellow).then(|| f1_lights(green, yellow))
    }

    /// The standings at `time`; once the run is over, the result's.
    fn standings(&self, time: u64, over: bool) -> Vec<StandingDto> {
        struct Now {
            lane: usize,
            position: usize,
            laps: usize,
            crossed: Option<u64>,
            penalty_ms: u64,
            disqualified: bool,
            best: Option<u64>,
            dto: StandingDto,
        }
        let mut now: Vec<Now> = self
            .rows
            .iter()
            .filter(|row| self.whole.is_none() || row.on_lane_at(time))
            .map(|row| {
                // In a practice whose drivers changed with all their stints.
                let entry = match &self.whole {
                    Some(whole) => &whole.entries[row.owner],
                    None => &self.result.entries[row.entry],
                };
                let own = || self.rows.iter().filter(|r| r.owner == row.owner);
                let driven: Vec<RowLap> = own()
                    .flat_map(|row| row.laps.iter().copied())
                    .filter(|lap| lap.end <= time)
                    .collect();
                // Each lap's time and whether it says nothing.
                let times: Vec<(u64, bool)> = if over {
                    let laps = entry.lap_times_s.iter().enumerate();
                    laps.map(|(index, time)| (millis(*time), entry.is_off_pace(index)))
                        .collect()
                } else {
                    let laps = driven.iter();
                    laps.map(|lap| (lap.time_ms, lap.off_pace)).collect()
                };
                let at_pace: Vec<u64> = (times.iter())
                    .filter(|(_, off_pace)| !off_pace)
                    .map(|&(time, _)| time)
                    .collect();
                let given: Vec<ResultPenaltyKind> = row
                    .penalties
                    .iter()
                    .filter(|(at, _)| *at <= time)
                    .map(|(_, kind)| *kind)
                    .collect();
                let mut penalty_ms = 0;
                let mut deducted = 0;
                let mut disqualified = false;
                for kind in &given {
                    match *kind {
                        ResultPenaltyKind::Time { time_ms } => penalty_ms += time_ms,
                        ResultPenaltyKind::Laps { laps } => {
                            deducted = usize::saturating_add(deducted, laps)
                        }
                        ResultPenaltyKind::StopAndGo { .. } => {}
                        ResultPenaltyKind::Disqualified {} => disqualified = true,
                    }
                }
                let (laps, deducted, penalty_ms, disqualified, best, finished) = if over {
                    (
                        entry.laps,
                        entry.laps_deducted,
                        millis(entry.penalty_s),
                        entry.disqualified,
                        entry.best_lap_s.map(millis),
                        entry.finished,
                    )
                } else {
                    // A qualifying strikes the best laps instead.
                    let (off, struck) = match self.kind {
                        SessionKind::Qualifying => (0, deducted),
                        _ => (deducted, 0),
                    };
                    let mut best_first = at_pace.clone();
                    best_first.sort_unstable();
                    (
                        driven.len().saturating_sub(off),
                        deducted,
                        penalty_ms,
                        disqualified,
                        best_first.get(struck).copied(),
                        row.finish.is_some_and(|at| at <= time),
                    )
                };
                let last = at_pace.last().copied();
                let previous_best = at_pace
                    .len()
                    .checked_sub(1)
                    .and_then(|n| at_pace[..n].iter().min().copied());
                let recent = &times[times.len().saturating_sub(RECENT_LAPS)..];
                let pit_stops = (own().flat_map(|row| &row.pits))
                    .filter(|at| **at <= time)
                    .count();
                let (fuel, tires) = match (&row.gauges, &self.result.gauges) {
                    (Some(levels), Some(gauges)) => {
                        levels.at(self.segments[row.segment].clock_at(time), gauges)
                    }
                    _ => (None, None),
                };
                Now {
                    lane: row.lane,
                    position: entry.position,
                    laps,
                    crossed: driven.last().map(|lap| lap.end),
                    penalty_ms,
                    disqualified,
                    best,
                    dto: StandingDto {
                        lane: row.lane,
                        laps,
                        last_lap_ms: last,
                        best_lap_ms: best,
                        finished: finished && !disqualified,
                        gap: None,
                        fuel,
                        tires,
                        penalty_ms,
                        recent_laps_ms: recent.iter().map(|&(time, _)| time).collect(),
                        timed_laps: times.len(),
                        laps_off_pace: (1..=times.len()).filter(|&lap| times[lap - 1].1).collect(),
                        best_lap_number: lap_number(&times, best),
                        previous_best_lap_ms: previous_best,
                        laps_deducted: deducted,
                        disqualified,
                        stop_and_go: None,
                        pit_stops,
                        pit_stops_open: None,
                        next_change: None,
                        consistency: None,
                        knocked_out: None,
                        in_danger: false,
                        // Entered once the time ran out.
                        metre_lap: entry
                            .metre_lap
                            .filter(|_| over)
                            .and_then(|marks| u32::try_from(marks).ok()),
                        best_sectors_ms: Vec::new(),
                        lap_clock: None,
                        // A replay shows no reaction times.
                        reaction_ms: None,
                        best_reaction: false,
                        reaction_at_ms: None,
                    },
                }
            })
            .collect();
        let by_best_lap = matches!(self.kind, SessionKind::Practice | SessionKind::Qualifying);
        let started = now.iter().any(|row| row.crossed.is_some());
        if over {
            now.sort_by_key(|row| row.position);
        } else if !started {
            now.sort_by_key(|row| row.lane);
        } else if by_best_lap {
            now.sort_by_key(|row| (row.disqualified, row.best.is_none(), row.best, row.lane));
        } else {
            now.sort_by_key(|row| {
                (
                    row.disqualified,
                    std::cmp::Reverse(row.laps),
                    row.crossed.map(|at| at + row.penalty_ms),
                    row.lane,
                )
            });
        }
        // Gaps to the leader, as in a race.
        if !by_best_lap && self.result.ranking == ResultRanking::Distance {
            let leader = now
                .first()
                .map(|row| (row.laps, row.crossed.map(|at| at + row.penalty_ms)));
            if let Some((leader_laps, leader_total)) = leader {
                for row in now.iter_mut().skip(1) {
                    if leader_laps == 0 || row.disqualified {
                        continue;
                    }
                    row.dto.gap = if row.laps < leader_laps {
                        Some(GapDto::Laps {
                            laps: leader_laps - row.laps,
                        })
                    } else {
                        row.crossed
                            .map(|at| at + row.penalty_ms)
                            .zip(leader_total)
                            .map(|(own, leader)| GapDto::Time {
                                ms: own.saturating_sub(leader),
                            })
                    };
                }
            }
        }
        now.into_iter().map(|row| row.dto).collect()
    }
}

fn count_laps(counted: &[(usize, &ResultEvent)]) -> usize {
    counted.iter().filter(|(_, e)| counts(e.pass)).count()
}

/// The announcement of a result's event, on the lane shown (`lane`).
fn cue_of(
    event: &ResultEvent,
    lane: Option<usize>,
    entry: Option<&ResultEntry>,
    result: &RaceResult,
    known: &Known,
    last: bool,
    kind: SessionKind,
) -> Option<AnnouncementDto> {
    use ResultEventKind as K;
    let time_ms = event.time_s.map(millis);
    Some(match event.kind {
        K::Start => AnnouncementDto::RaceStarted,
        K::Pause => AnnouncementDto::RacePaused,
        K::Chaos => {
            let lanes = event.every_lane().iter();
            AnnouncementDto::chaos_called(
                lanes
                    .filter_map(|lane| lane.checked_sub(1))
                    .collect::<Lanes>(),
            )
        }
        K::ConnectionLost => AnnouncementDto::ConnectionLost,
        K::Resume => AnnouncementDto::RaceResumed,
        K::TimeUp => AnnouncementDto::TimeUp,
        K::PersonalBest => AnnouncementDto::PersonalBest {
            lane: lane?,
            time_ms: time_ms?,
        },
        K::FastestLap => AnnouncementDto::FastestLap {
            lane: lane?,
            time_ms: time_ms?,
        },
        K::TrackRecord => AnnouncementDto::TrackRecord {
            lane: lane?,
            time_ms: time_ms?,
        },
        K::TopSpeed => AnnouncementDto::TopSpeed {
            lane: lane?,
            speed_mm_s: (event.speed_m_s? * 1_000.0).round() as u32,
            scale: entry.and_then(|entry| entry.scale),
        },
        K::LeadChange => AnnouncementDto::LeadChange { lane: lane? },
        K::FinalLap => AnnouncementDto::FinalLap { lane: lane? },
        K::Finished => AnnouncementDto::Finished {
            lane: lane?,
            position: event.position.or(entry.map(|entry| entry.position))?,
        },
        K::FuelLow | K::TiresLow => {
            // The level reached, from what the gauges kept.
            let fuel = event.kind == K::FuelLow;
            let percent = RowGauges::new(entry?)?.reminder_at(
                millis(event.at_s),
                result.gauges.as_ref()?,
                fuel,
            )?;
            let lane = lane?;
            if fuel {
                AnnouncementDto::FuelLow { lane, percent }
            } else {
                AnnouncementDto::TiresLow { lane, percent }
            }
        }
        K::FuelEmpty => AnnouncementDto::FuelEmpty { lane: lane? },
        K::PitStop => AnnouncementDto::PitStop {
            lane: lane?,
            stood_ms: event.duration_s.map(millis)?,
        },
        K::DriverChange => {
            let entry = entry?;
            let id = event.driver?;
            let driver = entry
                .drivers
                .iter()
                .chain(entry.driver.as_ref())
                .find(|d| d.id == id)?;
            AnnouncementDto::DriverChange {
                lane: lane?,
                driver: known.driver(driver),
            }
        }
        K::Penalty => {
            let penalty = result
                .penalties
                .iter()
                .find(|p| Some(p.id) == event.penalty)?;
            AnnouncementDto::Penalty {
                lane: lane?,
                penalty: match penalty.penalty {
                    ResultPenaltyKind::Time { time_ms } => PenaltyDto::Time { time_ms },
                    ResultPenaltyKind::Laps { laps } => PenaltyDto::Laps { laps },
                    ResultPenaltyKind::StopAndGo { .. } => PenaltyDto::StopAndGo,
                    ResultPenaltyKind::Disqualified {} => PenaltyDto::Disqualified,
                },
            }
        }
        K::StopAndGoServed => AnnouncementDto::StopAndGoServed { lane: lane? },
        K::KnockoutWarning => AnnouncementDto::KnockoutWarning { lane: lane? },
        K::KnockedOut => AnnouncementDto::KnockedOut { lane: lane? },
        K::RainWarning => {
            let in_ms = event.duration_s.map(millis)?;
            if event.tires == Some(TireKind::Rain) {
                AnnouncementDto::RainComing { in_ms }
            } else {
                AnnouncementDto::RainEnding { in_ms }
            }
        }
        K::RainStart => AnnouncementDto::RainStarted,
        K::RainEnd => AnnouncementDto::RainStopped,
        K::TiresWorn => AnnouncementDto::TiresWorn { lane: lane? },
        K::TireChange => AnnouncementDto::TiresChanged {
            lane: lane?,
            rain: event.tires == Some(TireKind::Rain),
        },
        K::Pass if counts(event.pass) => {
            let (entry, index) = (entry?, event.lap.checked_sub(1)?);
            let (time_s, off_pace) = (entry.timed_laps.get(index))
                .map(|lap| (lap.time_s, lap.off_pace))
                .or_else(|| {
                    let time = *entry.lap_times_s.get(index)?;
                    Some((time, entry.is_off_pace(index)))
                })?;
            if off_pace {
                // Not announced with its time in the run either.
                return None;
            }
            AnnouncementDto::LapCompleted {
                lane: lane?,
                lap: event.lap,
                time_ms: millis(time_s),
            }
        }
        // The end of a participant's run in a qualifying one at a time;
        // the end of the whole run is announced by the replay.
        K::End if !last && kind == SessionKind::Qualifying => AnnouncementDto::QualifyingRunOver {
            lane: lane?,
            position: entry?.position,
        },
        _ => return None,
    })
}

/// A replay as it is played: where it stands, how fast, and whether it
/// is paused.
#[derive(Debug, Clone)]
pub struct ReplayPlayer {
    replay: std::sync::Arc<Replay>,
    at_ms: u64,
    speed: u32,
    paused: bool,
    /// When `at_ms` was last moved on.
    moved: Instant,
}

/// What a control of a replay changes; whatever is `None` stays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReplayChange {
    pub speed: Option<u32>,
    pub paused: Option<bool>,
    pub at_ms: Option<u64>,
}

impl ReplayPlayer {
    /// Plays `replay` from its beginning at 1×.
    pub fn new(replay: std::sync::Arc<Replay>, now: Instant) -> Self {
        ReplayPlayer {
            replay,
            at_ms: 0,
            speed: 1,
            paused: false,
            moved: now,
        }
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Whether it has played to its end.
    pub fn at_end(&self) -> bool {
        self.at_ms >= self.replay.length_ms()
    }

    /// Moves on to `now` and gives the announcements passed on the way.
    /// At the end it stops there, paused.
    pub fn advance(&mut self, now: Instant) -> Vec<AnnouncementDto> {
        let passed = now.saturating_duration_since(self.moved);
        self.moved = now;
        if self.paused {
            return Vec::new();
        }
        let step = u64::try_from(passed.as_millis())
            .unwrap_or(u64::MAX)
            .saturating_mul(u64::from(self.speed));
        let from = self.at_ms;
        self.at_ms = from.saturating_add(step).min(self.replay.length_ms());
        if self.at_end() {
            self.paused = true;
        }
        self.replay.cues(from, self.at_ms)
    }

    /// Changes speed, pause and position; a jump says nothing of what it
    /// skips. `invalid` for a speed not in [`SPEEDS`].
    pub fn change(&mut self, change: ReplayChange, now: Instant) -> Result<(), ErrorCode> {
        if let Some(speed) = change.speed
            && !SPEEDS.contains(&speed)
        {
            return Err(ErrorCode::Invalid);
        }
        // What played until now counts at the old speed.
        let _ = self.advance(now);
        if let Some(speed) = change.speed {
            self.speed = speed;
        }
        if let Some(at_ms) = change.at_ms {
            self.at_ms = at_ms.min(self.replay.length_ms());
        }
        if let Some(paused) = change.paused {
            // Playing again from the end starts over.
            if !paused && self.at_end() {
                self.at_ms = 0;
            }
            self.paused = paused;
        }
        Ok(())
    }

    /// The replay as the race views get it.
    /// The replay message's content, with `events` since the last one.
    pub fn dto(&self, scope: ReplayScope, events: Vec<AnnouncementDto>) -> ReplayDto {
        ReplayDto {
            events,
            result: self.replay.result(),
            name: self.replay.name().map(str::to_owned),
            scope,
            at_ms: self.at_ms,
            length_ms: self.replay.length_ms(),
            speed: self.speed,
            paused: self.paused,
            parts: self.replay.part_starts(),
            snapshot: Box::new(self.replay.snapshot(self.at_ms)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use slotpilot_store::{
        RESULT_FORMAT, RESULT_VERSION, ResultDriver, ResultHeat, ResultId, ResultProfile,
        ResultTimedLap, ResultTrack,
    };

    use super::*;

    /// An entry on `lane` (from 1) that completed laps at these race clocks
    /// (s), in `position`.
    fn entry(position: usize, lane: usize, driver: i64, ends: &[f64]) -> ResultEntry {
        let mut before = 0.0;
        let timed: Vec<ResultTimedLap> = ends
            .iter()
            .map(|&end| {
                let lap = ResultTimedLap {
                    time_s: end - before,
                    end_s: end,
                    off_pace: false,
                };
                before = end;
                lap
            })
            .collect();
        ResultEntry {
            runs: Vec::new(),
            reaction_s: None,
            start_gap_s: None,
            metre_lap: None,
            levels: None,
            shared_place: None,
            knocked_out: None,
            tires: None,
            position,
            lane: Some(lane),
            driver: Some(ResultDriver {
                id: driver,
                name: format!("Driver {driver}"),
                short_name: "DRV".into(),
                birth_year: None,
            }),
            car: None,
            laps: ends.len(),
            time_s: ends.last().copied(),
            best_lap_s: timed.iter().map(|lap| lap.time_s).reduce(f64::min),
            penalty_s: 0.0,
            finished: true,
            heats: None,
            seed: None,
            lap_times_s: timed.iter().map(|lap| lap.time_s).collect(),
            timed_laps: timed,
            laps_off_pace: Vec::new(),
            named_best_lap_s: None,
            untimed_laps: 0,
            laps_deducted: 0,
            disqualified: false,
            lap_timing: Vec::new(),
            scale: None,
            pit_stops: Vec::new(),
            team: None,
            drivers: Vec::new(),
            driver_changes: Vec::new(),
            lap_drivers: Vec::new(),
        }
    }

    fn event(kind: ResultEventKind, at_s: f64, lane: Option<usize>) -> ResultEvent {
        ResultEvent {
            run: None,
            lanes: Vec::new(),
            kind,
            at_s,
            lap: 0,
            lane,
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
            by: None,
            tires: None,
        }
    }

    fn pass(at_s: f64, lane: usize, status: PassStatus, lap: usize) -> ResultEvent {
        ResultEvent {
            pass: Some(status),
            lap,
            ..event(ResultEventKind::Pass, at_s, Some(lane))
        }
    }

    /// The passes of an entry's laps, the last one finishing.
    fn passes_of(entry: &ResultEntry) -> Vec<ResultEvent> {
        let lane = entry.lane.unwrap();
        let count = entry.timed_laps.len();
        entry
            .timed_laps
            .iter()
            .enumerate()
            .map(|(index, lap)| {
                let status = if index + 1 == count {
                    PassStatus::Finished
                } else {
                    PassStatus::Lap
                };
                pass(lap.end_s, lane, status, index + 1)
            })
            .collect()
    }

    fn result(
        kind: ResultKind,
        entries: Vec<ResultEntry>,
        mut events: Vec<ResultEvent>,
    ) -> RaceResult {
        events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        RaceResult {
            gauges: None,
            metre_lap_end: false,
            marks_per_lap: None,
            bracket: None,
            rain: Vec::new(),
            format: RESULT_FORMAT.into(),
            version: RESULT_VERSION,
            kind,
            heat: None,
            started_at: String::new(),
            ended_at: String::new(),
            track: ResultTrack::named("club", "Club"),
            race_profile: ResultProfile {
                id: "gp".into(),
                name: "GP".into(),
            },
            mini: false,
            length: Some(ResultLength::Laps { laps: 3 }),
            entries,
            events,
            penalties: Vec::new(),
            corrections: Vec::new(),
            standings_after: Vec::new(),
            ranking: ResultRanking::Distance,
        }
    }

    /// Every number of a result in turn at its extremes, as a file of
    /// another installation saved before files were checked for it may have
    /// them: the replay and the podium are made all the same. Reading holds
    /// a number to its bounds, so the lowest and the highest are enough, of
    /// one item in a list for each kind it has.
    #[test]
    fn no_number_of_a_saved_result_brings_its_replay_down() {
        use serde_json::{Value, json};
        use std::collections::BTreeMap;
        /// The JSON pointers of the numbers, by where they are.
        fn walk(value: &Value, at: &str, place: &str, found: &mut BTreeMap<String, String>) {
            match value {
                Value::Number(_) => {
                    found.entry(place.into()).or_insert(at.into());
                }
                Value::Array(items) => {
                    for (index, item) in items.iter().enumerate() {
                        let kind = |of: &Value| of["kind"].as_str().map(str::to_owned);
                        let kind = ["penalty", "correction"].map(|of| kind(&item[of]));
                        let [penalty, correction] = kind;
                        let kind = item["kind"].as_str().map(str::to_owned);
                        let kind = kind.or(penalty).or(correction).unwrap_or_default();
                        walk(
                            item,
                            &format!("{at}/{index}"),
                            &format!("{place}/{kind}"),
                            found,
                        );
                    }
                }
                Value::Object(fields) => {
                    for (name, field) in fields {
                        walk(
                            field,
                            &format!("{at}/{name}"),
                            &format!("{place}/{name}"),
                            found,
                        );
                    }
                }
                _ => {}
            }
        }
        let whole: Value = serde_json::from_str(include_str!(
            "../../slotpilot-store/tests/data/every-number.result.json"
        ))
        .unwrap();
        let mut failed = Vec::new();
        for kind in ["race", "qualifying", "practice", "heat"] {
            let mut whole = whole.clone();
            whole["kind"] = json!(kind);
            if kind != "heat" {
                // Only a heat has them.
                whole["standings_after"] = json!([]);
            }
            let mut places = BTreeMap::new();
            walk(&whole, "", "", &mut places);
            for (place, pointer) in places {
                // A heat is played as a race; only its race in heats is more.
                let as_a_race = ["/events", "/penalties", "/corrections", "/gauges"];
                if kind == "heat" && as_a_race.iter().any(|part| place.starts_with(part)) {
                    continue;
                }
                let was = whole.pointer(&pointer).cloned().unwrap();
                let mut with = |value: Value| {
                    *whole.pointer_mut(&pointer).unwrap() = value;
                    slotpilot_store::read_document(&whole.to_string()).ok()
                };
                // The first its type takes.
                let lowest = [json!(i64::MIN), json!(0)].into_iter().find_map(&mut with);
                let highest = [json!(u64::MAX), json!(i64::MAX), json!(u32::MAX)];
                let highest = highest.into_iter().find_map(&mut with);
                *whole.pointer_mut(&pointer).unwrap() = was;
                for (end, result) in [("lowest", lowest), ("highest", highest)] {
                    let Some(result) = result else { continue };
                    let saved = saved(1, "run", result);
                    let shown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let nobody = crate::podium::Known {
                            drivers: &[],
                            cars: &[],
                            teams: &[],
                        };
                        crate::podium::podium(PodiumRanking::Race, &saved.result, nobody, None);
                        let run = [saved.clone()];
                        let replay = Replay::new(&saved, &run, Known::default()).unwrap();
                        let end = replay.length_ms();
                        for at in [0, 9_000, 14_000, end / 2, end, u64::MAX] {
                            replay.snapshot(at);
                        }
                        replay.cues(0, u64::MAX);
                    }));
                    if shown.is_err() {
                        failed.push(format!("{kind} {place} = {end}"));
                    }
                }
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }

    /// A race of three laps on two lanes: lane 1 wins in 12 s, lane 2
    /// follows in 13.5 s.
    fn race() -> RaceResult {
        let entries = vec![
            entry(1, 1, 7, &[4.0, 8.0, 12.0]),
            entry(2, 2, 8, &[4.5, 9.0, 13.5]),
        ];
        let mut events = vec![event(ResultEventKind::Start, 0.0, None)];
        events.extend(entries.iter().flat_map(passes_of));
        events.push(ResultEvent {
            time_s: Some(4.0),
            ..event(ResultEventKind::FastestLap, 8.0, Some(1))
        });
        events.push(event(ResultEventKind::End, 13.5, None));
        result(ResultKind::Race, entries, events)
    }

    fn saved(id: i64, run: &str, result: RaceResult) -> SavedResult {
        SavedResult {
            id: ResultId(id),
            run: run.into(),
            result,
            certificate: None,
            imported: false,
            past: None,
            name: None,
        }
    }

    fn replay_of(result: RaceResult) -> Replay {
        let saved = saved(1, "run", result);
        Replay::new(&saved, std::slice::from_ref(&saved), Known::default()).unwrap()
    }

    /// The replay of a race whose second lane has no driver, brought by a
    /// data import (`past`) or driven here.
    fn replay_without_driver(past: bool) -> Replay {
        let mut result = race();
        result.entries[1].driver = None;
        let mut saved = saved(1, "run", result);
        saved.past = past.then_some(slotpilot_store::results::Past {
            import: 1,
            records_from_ms: None,
        });
        Replay::new(&saved, std::slice::from_ref(&saved), Known::default()).unwrap()
    }

    #[test]
    fn only_an_imported_result_says_that_a_driver_is_unknown() {
        for past in [false, true] {
            let replay = replay_without_driver(past);
            let at = |ms| replay.snapshot(ms);
            let lanes: Vec<bool> = at(5_000)
                .track
                .lanes
                .iter()
                .map(|lane| lane.driver_unknown)
                .collect();
            assert_eq!(lanes, [false, past]);
            let podium = at(replay.length_ms - 1).podium.unwrap();
            let entries: Vec<bool> = podium
                .entries
                .iter()
                .map(|entry| entry.driver_unknown)
                .collect();
            assert_eq!(entries, [false, past]);
        }
    }

    fn laps(snapshot: &Snapshot) -> Vec<(usize, usize)> {
        snapshot
            .standings
            .iter()
            .map(|standing| (standing.lane, standing.laps))
            .collect()
    }

    #[test]
    fn a_chaos_button_is_announced_with_every_lane_it_was_for() {
        // `lanes` is missing in results of one lane, as in older ones.
        for (lane, lanes, called) in [
            (Some(1), vec![1, 2], Lanes::from([0, 1])),
            (Some(2), vec![], Lanes::from(1)),
            (None, vec![], Lanes::NONE),
        ] {
            let mut race = race();
            race.events.push(ResultEvent {
                duration_s: Some(3.0),
                lanes,
                ..event(ResultEventKind::Chaos, 6.0, lane)
            });
            race.events.push(event(ResultEventKind::Resume, 9.0, None));
            race.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
            let chaos: Vec<_> = replay_of(race)
                .cues(0, 13_000)
                .into_iter()
                .filter(|cue| matches!(cue, AnnouncementDto::ChaosCalled { .. }))
                .collect();
            assert_eq!(chaos, [AnnouncementDto::chaos_called(called)]);
        }
    }

    #[test]
    fn a_race_is_shown_as_it_was_driven_then_as_saved() {
        let replay = replay_of(race());
        assert_eq!(replay.length_ms(), 13_500 + END_SCREEN_MS);
        let start = replay.snapshot(0);
        assert_eq!(start.state, RaceStatus::Running);
        assert_eq!(start.kind, SessionKind::Race);
        assert_eq!(laps(&start), [(0, 0), (1, 0)]);
        assert_eq!(start.track.lanes.len(), 2);
        assert_eq!(start.track.lanes[0].driver.as_ref().map(|d| d.id), Some(7));
        let mid = replay.snapshot(8_600);
        assert_eq!(mid.elapsed_ms, 8_600);
        assert!(start.race_clock_running && mid.race_clock_running);
        assert_eq!(laps(&mid), [(0, 2), (1, 1)]);
        assert_eq!(mid.standings[0].last_lap_ms, Some(4_000));
        assert_eq!(mid.standings[1].gap, Some(GapDto::Laps { laps: 1 }));
        let level = replay.snapshot(9_000);
        assert_eq!(level.standings[1].gap, Some(GapDto::Time { ms: 1_000 }));
        // Lane 1 finished, lane 2 still drives.
        let finishing = replay.snapshot(12_500);
        assert!(finishing.standings[0].finished);
        assert!(!finishing.standings[1].finished);
        assert_eq!(finishing.podium, None);
        let over = replay.snapshot(14_000);
        assert_eq!(over.state, RaceStatus::Over);
        assert_eq!(over.elapsed_ms, 13_500);
        assert!(!over.race_clock_running);
        let podium = over.podium.expect("the winner screen");
        assert_eq!(podium.ranking, PodiumRanking::Race);
        assert_eq!(podium.entries[0].driver.as_ref().map(|d| d.id), Some(7));
        assert_eq!(over.standings[1].recent_laps_ms, [4_500, 4_500, 4_500]);
        // Of equal laps the first is the best; before one there is none.
        assert_eq!(over.standings[1].best_lap_number, Some(1));
        assert_eq!(start.standings[1].best_lap_number, None);
    }

    #[test]
    fn a_lap_off_pace_counts_but_is_no_best_lap_and_is_not_called_out() {
        let mut race = race();
        // The first lap on lane 2, 4.5 s like the others, was begun in the
        // heat before and took 1 s here.
        let entry = &mut race.entries[1];
        entry.timed_laps[0].off_pace = true;
        entry.timed_laps[0].time_s = 1.0;
        entry.lap_times_s[0] = 1.0;
        entry.laps_off_pace = vec![1];
        let replay = replay_of(race);
        let first = &replay.snapshot(4_600).standings[1];
        assert_eq!((first.laps, first.last_lap_ms), (1, None));
        assert_eq!((first.best_lap_ms, first.best_lap_number), (None, None));
        assert_eq!(first.laps_off_pace, [1]);
        let over = &replay.snapshot(14_000).standings[1];
        assert_eq!(
            (over.best_lap_ms, over.best_lap_number),
            (Some(4_500), Some(2))
        );
        assert_eq!(over.previous_best_lap_ms, Some(4_500));
        assert_eq!(over.recent_laps_ms, [1_000, 4_500, 4_500]);
        let called: Vec<_> = replay
            .cues
            .iter()
            .filter_map(|(_, cue)| match *cue {
                AnnouncementDto::LapCompleted { lane: 1, lap, .. } => Some(lap),
                _ => None,
            })
            .collect();
        assert_eq!(called, [2, 3]);
    }

    #[test]
    fn a_run_with_start_lights_begins_with_their_countdown() {
        let mut race = race();
        race.events
            .push(event(ResultEventKind::Countdown, -6.25, None));
        race.events
            .push(event(ResultEventKind::LightsOut, 0.0, None));
        race.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        let replay = replay_of(race);
        // A second before the first red light.
        let lead = 7_250;
        assert_eq!(replay.length_ms(), lead + 13_500 + END_SCREEN_MS);
        let before = replay.snapshot(500);
        assert_eq!(before.state, RaceStatus::Setup);
        assert_eq!((before.start_lights.clone(), before.elapsed_ms), (None, 0));
        // The countdown is no race time.
        assert!(!before.race_clock_running);
        assert!(!replay.snapshot(6_900).race_clock_running);
        assert!(replay.snapshot(lead).race_clock_running);
        assert_eq!(laps(&before), [(0, 0), (1, 0)]);
        let red = |at: u64| replay.snapshot(at).start_lights.map(|lights| lights.red);
        assert_eq!(red(1_000), Some(1));
        assert_eq!(red(3_100), Some(3));
        assert_eq!(red(6_900), Some(5));
        let start = replay.snapshot(lead);
        assert_eq!(start.state, RaceStatus::Running);
        assert_eq!(start.start_lights, Some(f1_lights(true, false)));
        assert_eq!(replay.snapshot(lead + 3_000).start_lights, None);
        assert_eq!(laps(&replay.snapshot(lead + 8_600)), [(0, 2), (1, 1)]);
        assert!(
            replay
                .cues(lead - 1, lead)
                .contains(&AnnouncementDto::RaceStarted)
        );
        // Without start lights none show, and the run begins at once.
        let plain = replay_of(super::tests::race());
        assert_eq!(plain.snapshot(0).start_lights, None);
        assert_eq!(plain.snapshot(0).state, RaceStatus::Running);
    }

    #[test]
    fn a_countdown_to_resume_shows_before_the_pause_ends() {
        let mut race = race();
        // Paused for 10 s at 5 s; the race clock stood still, so the
        // countdown is shown as long as usual before the resume.
        race.events
            .push(event(ResultEventKind::Countdown, -6.0, None));
        race.events
            .push(event(ResultEventKind::LightsOut, 0.0, None));
        race.events.push(ResultEvent {
            duration_s: Some(10.0),
            ..event(ResultEventKind::Pause, 5.0, None)
        });
        race.events
            .push(event(ResultEventKind::Countdown, 5.0, None));
        race.events
            .push(event(ResultEventKind::LightsOut, 5.0, None));
        race.events.push(event(ResultEventKind::Resume, 5.0, None));
        race.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        let replay = replay_of(race);
        let lead = 7_000;
        let paused = replay.snapshot(lead + 7_000);
        assert_eq!(paused.state, RaceStatus::Paused);
        let yellow = paused.start_lights.unwrap();
        assert!(yellow.yellow && yellow.red == 0);
        let counting = replay.snapshot(lead + 12_100).start_lights.unwrap();
        assert_eq!((counting.red, counting.yellow), (3, false));
        let resumed = replay.snapshot(lead + 15_500);
        assert_eq!(resumed.state, RaceStatus::Running);
        assert!(resumed.start_lights.unwrap().green);
    }

    #[test]
    fn rain_and_the_changes_announced_show_as_they_came() {
        let mut race = race();
        race.rain = vec![slotpilot_store::ResultRain {
            from_s: 5.0,
            to_s: Some(9.0),
        }];
        race.events.push(ResultEvent {
            duration_s: Some(2.0),
            tires: Some(TireKind::Rain),
            ..event(ResultEventKind::RainWarning, 3.0, None)
        });
        race.events
            .push(event(ResultEventKind::RainStart, 5.0, None));
        race.events.push(ResultEvent {
            duration_s: Some(2.0),
            tires: Some(TireKind::Slick),
            ..event(ResultEventKind::RainWarning, 7.0, None)
        });
        race.events.push(event(ResultEventKind::RainEnd, 9.0, None));
        race.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        let replay = replay_of(race);
        let weather = |at: u64| replay.snapshot(at).weather.unwrap();
        assert_eq!(
            weather(2_000),
            WeatherDto {
                rain: false,
                coming: None
            }
        );
        assert_eq!(
            weather(4_000),
            WeatherDto {
                rain: false,
                coming: Some(WeatherComingDto {
                    rain: true,
                    in_ms: 1_000
                })
            }
        );
        assert_eq!(
            weather(6_000),
            WeatherDto {
                rain: true,
                coming: None
            }
        );
        assert_eq!(
            weather(8_500).coming,
            Some(WeatherComingDto {
                rain: false,
                in_ms: 500
            })
        );
        assert!(weather(8_500).rain);
        assert!(!weather(10_000).rain);
        // Over: dry, as the views show it after a run.
        assert!(!weather(replay.length_ms()).rain);
        assert_eq!(
            replay.cues(2_500, 3_500),
            [AnnouncementDto::RainComing { in_ms: 2_000 }]
        );
        assert!(
            replay
                .cues(4_500, 5_500)
                .contains(&AnnouncementDto::RainStarted)
        );
        assert!(
            replay
                .cues(6_500, 7_500)
                .contains(&AnnouncementDto::RainEnding { in_ms: 2_000 })
        );
        // A run without rain has no weather.
        assert_eq!(
            replay_of(super::tests::race()).snapshot(6_000).weather,
            None
        );
    }

    /// The race with the gauges of lane 1 kept: 10 % of fuel and 30 % of
    /// tires a lap, a stop after lap 2 with fuel from 9 s to 11 s and new
    /// slicks at 10 s after 2 s of standing.
    fn race_with_levels(by_style: bool) -> RaceResult {
        use slotpilot_store::{
            ResultFuelGauge, ResultLapLevel, ResultLevel, ResultLevels, ResultRefuel,
            ResultTireChange, ResultTireGauge, ResultTires,
        };
        let mut race = race();
        race.gauges = Some(ResultGauges {
            fuel: Some(ResultFuelGauge {
                per_lap: 10.0,
                low_level: 20.0,
                reminders: vec![80, 20],
                by_style,
            }),
            tires: Some(ResultTireGauge {
                per_lap: 30.0,
                worn_level: 20.0,
                reminders: vec![30],
                change_s: 2.0,
                by_style,
                wear: true,
            }),
        });
        let lap = |at_s: f64, fuel: f64, tires: f64, pace: Option<f64>| ResultLapLevel {
            at_s,
            fuel: Some(fuel),
            tires: Some(tires),
            pace,
        };
        let (first, second) = if by_style {
            (
                lap(4.0, 88.0, 64.0, Some(1.2)),
                lap(8.0, 80.0, 44.0, Some(0.8)),
            )
        } else {
            (lap(4.0, 90.0, 70.0, None), lap(8.0, 80.0, 40.0, None))
        };
        race.entries[0].levels = Some(ResultLevels {
            start: ResultLevel {
                fuel: Some(100.0),
                tires: Some(100.0),
            },
            laps: vec![first, second, lap(12.0, 90.0, 70.0, None)],
            refuels: vec![ResultRefuel {
                from_s: 9.0,
                to_s: 11.0,
                from: 80.0,
                to: 100.0,
            }],
        });
        race.entries[0].tires = Some(ResultTires {
            changes: vec![ResultTireChange {
                lap: 2,
                at_s: 10.0,
                tires: TireKind::Slick,
            }],
            penalty_s: 0.0,
            worn_laps: 0,
            wrong_type_laps: 0,
        });
        race.events.push(ResultEvent {
            lap: 2,
            ..event(ResultEventKind::FuelLow, 8.0, Some(1))
        });
        race.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        race
    }

    fn gauges_at(replay: &Replay, at: u64) -> (Option<FuelDto>, Option<TiresDto>) {
        let snapshot = replay.snapshot(at);
        let standing = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        (standing.fuel, standing.tires)
    }

    #[test]
    fn the_gauges_follow_the_levels_kept_and_fill_up_at_a_stop() {
        let replay = replay_of(race_with_levels(false));
        let snapshot = replay.snapshot(0);
        assert!(snapshot.fuel);
        assert_eq!(snapshot.fuel_reminders, [80, 20]);
        assert_eq!(
            snapshot.tires,
            Some(TireRulesDto {
                wear: true,
                reminders: vec![30],
                worn_level: 20,
                change_ms: 2_000
            })
        );
        let fuel = |at| gauges_at(&replay, at).0.unwrap();
        let tires = |at| gauges_at(&replay, at).1.unwrap();
        assert_eq!((fuel(0).percent, fuel(0).laps_left), (100, 10));
        assert_eq!((fuel(6_000).percent, tires(6_000).percent), (90, 70));
        // Standing after lap 2: no fuel yet, the tires being changed.
        let standing = fuel(8_500);
        assert_eq!((standing.percent, standing.refuelling), (80, false));
        assert_eq!(tires(8_500).percent, 40);
        assert_eq!(tires(8_500).changing_ms, Some(500));
        // Halfway through the fuel taken in; new slicks.
        let filling = fuel(10_000);
        assert_eq!((filling.percent, filling.refuelling), (90, true));
        let new = tires(10_000);
        assert_eq!(
            (new.percent, new.changes, new.rain, new.changing_ms),
            (100, 1, false, None)
        );
        let full = fuel(11_500);
        assert_eq!(
            (full.percent, full.refuelling, full.laps_left),
            (100, false, 10)
        );
        assert_eq!((fuel(12_500).percent, tires(12_500).percent), (90, 70));
        // Over: as the last lap left them.
        assert_eq!(fuel(replay.length_ms()).percent, 90);
        assert!(fuel(6_000).consumption.is_none());
        // Lane 2 kept nothing: no gauges.
        let snapshot = replay.snapshot(6_000);
        let other = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
        assert_eq!((other.fuel, other.tires), (None, None));
        // The reminder is announced with its level again.
        assert!(
            replay
                .cues(7_500, 8_500)
                .contains(&AnnouncementDto::FuelLow {
                    lane: 0,
                    percent: 80
                })
        );
    }

    #[test]
    fn by_driving_style_the_gauges_show_the_last_lap_and_the_laps_left() {
        let replay = replay_of(race_with_levels(true));
        let (fuel, tires) = gauges_at(&replay, 5_000);
        let used = fuel.unwrap().consumption.unwrap();
        assert_eq!(
            (used.last_lap_permille, used.thirst, used.laps_left),
            (120, ThirstDto::Thirsty, 8)
        );
        let worn = tires.unwrap().consumption.unwrap();
        assert_eq!(
            (worn.last_lap_permille, worn.thirst),
            (360, ThirstDto::Thirsty)
        );
        let (fuel, _) = gauges_at(&replay, 8_500);
        let used = fuel.unwrap().consumption.unwrap();
        // 80 % at the average of 12 % and 8 % a lap.
        assert_eq!(
            (used.last_lap_permille, used.thirst, used.laps_left),
            (80, ThirstDto::Economical, 8)
        );
    }

    #[test]
    fn tires_without_wear_replay_their_type_without_levels() {
        let mut race = race_with_levels(false);
        race.gauges = Some(ResultGauges {
            fuel: None,
            tires: race.gauges.and_then(|gauges| gauges.tires).map(|tires| {
                slotpilot_store::ResultTireGauge {
                    wear: false,
                    reminders: Vec::new(),
                    ..tires
                }
            }),
        });
        race.entries[0].levels = None;
        if let Some(tires) = &mut race.entries[0].tires {
            tires.changes[0].tires = TireKind::Rain;
        }
        let replay = replay_of(race);
        let rules = replay.snapshot(0).tires.unwrap();
        assert!(!rules.wear);
        assert_eq!(rules.worn_level, 0);
        let tires = |at| gauges_at(&replay, at).1.unwrap();
        assert_eq!((tires(6_000).percent, tires(6_000).rain), (100, false));
        assert_eq!(tires(9_000).changing_ms, Some(1_000));
        let after = tires(12_000);
        assert_eq!((after.percent, after.rain, after.worn), (100, true, false));
        assert_eq!(after.changes, 1);
    }

    #[test]
    fn a_result_saved_before_levels_were_kept_replays_without_gauges() {
        let replay = replay_of(race());
        let snapshot = replay.snapshot(6_000);
        assert!(!snapshot.fuel);
        assert_eq!(snapshot.tires, None);
        assert!(
            snapshot
                .standings
                .iter()
                .all(|s| s.fuel.is_none() && s.tires.is_none())
        );
        // Levels without the gauges they belong to show nothing either.
        let mut race = race_with_levels(false);
        race.gauges = None;
        let replay = replay_of(race);
        assert_eq!(gauges_at(&replay, 6_000), (None, None));
        assert!(
            replay
                .cues(0, replay.length_ms())
                .iter()
                .all(|cue| !matches!(cue, AnnouncementDto::FuelLow { .. }))
        );
    }

    #[test]
    fn announcements_come_at_their_time_and_the_end_names_the_winner() {
        let replay = replay_of(race());
        assert_eq!(replay.cues(0, 1_000), []);
        assert_eq!(
            replay.cues(7_000, 8_000),
            [
                AnnouncementDto::LapCompleted {
                    lane: 0,
                    lap: 2,
                    time_ms: 4_000
                },
                AnnouncementDto::FastestLap {
                    lane: 0,
                    time_ms: 4_000
                },
            ]
        );
        let end = replay.cues(13_000, 14_000);
        assert_eq!(
            end.last(),
            Some(&AnnouncementDto::RaceOver { winner: Some(0) })
        );
    }

    #[test]
    fn a_pause_lasts_as_long_as_it_did_while_the_clock_stood_still() {
        let mut race = race();
        // Paused for 10 s at 5 s of race time; the race clock stood still.
        race.events.push(ResultEvent {
            duration_s: Some(10.0),
            ..event(ResultEventKind::Pause, 5.0, None)
        });
        race.events.push(event(ResultEventKind::Resume, 5.0, None));
        race.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        let replay = replay_of(race);
        let paused = replay.snapshot(10_000);
        assert_eq!(paused.state, RaceStatus::Paused);
        assert_eq!(paused.elapsed_ms, 5_000);
        assert!(!paused.race_clock_running);
        assert_eq!(laps(&paused), [(0, 1), (1, 1)]);
        // The lap at 8 s of race time comes 10 s later.
        assert_eq!(laps(&replay.snapshot(17_900))[0], (0, 1));
        assert_eq!(laps(&replay.snapshot(18_000))[0], (0, 2));
        let resumed = replay.snapshot(15_500);
        assert_eq!(resumed.state, RaceStatus::Running);
        assert_eq!(resumed.elapsed_ms, 5_500);
        assert!(resumed.race_clock_running);
        assert_eq!(replay.length_ms(), 23_500 + END_SCREEN_MS);
    }

    #[test]
    fn pauses_out_of_order_do_not_break_the_race_clock() {
        let mut race = race();
        for at in [8.0, 5.0] {
            race.events.push(ResultEvent {
                duration_s: Some(1.0),
                ..event(ResultEventKind::Pause, at, None)
            });
            race.events.push(event(ResultEventKind::Resume, at, None));
        }
        let replay = replay_of(race);
        for at in (0..replay.length_ms()).step_by(500) {
            replay.snapshot(at);
        }
    }

    #[test]
    fn a_qualifying_with_a_run_beyond_any_number_plays_as_one() {
        let of_run = |position, driver, run| ResultEntry {
            runs: vec![slotpilot_store::ResultRun {
                run,
                lane: 1,
                laps: 1,
                timed_laps: 1,
                car: None,
                without_car: false,
            }],
            ..entry(position, 1, driver, &[4.0])
        };
        let start = |run| ResultEvent {
            run: Some(run),
            ..event(ResultEventKind::Start, 0.0, None)
        };
        for far in [10_000_000_000_000, usize::MAX, 0] {
            let entries = vec![of_run(1, 7, 1), of_run(2, 8, far)];
            let events = vec![start(1), start(far), event(ResultEventKind::End, 9.0, None)];
            let replay = replay_of(result(ResultKind::Qualifying, entries, events));
            assert!(replay.length_ms() < 60_000, "{far}");
            replay.snapshot(replay.length_ms());
        }
    }

    #[test]
    fn the_race_clock_runs_on_in_a_pause_that_did_not_stop_it() {
        let mut race = race();
        // Paused for 3 s at 5 s of race time, the race clock running on.
        race.events.push(ResultEvent {
            duration_s: Some(3.0),
            ..event(ResultEventKind::Pause, 5.0, None)
        });
        race.events.push(event(ResultEventKind::Resume, 8.0, None));
        race.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        let paused = replay_of(race).snapshot(6_000);
        assert_eq!(paused.state, RaceStatus::Paused);
        assert_eq!(paused.elapsed_ms, 6_000);
        assert!(paused.race_clock_running);
    }

    #[test]
    fn a_result_without_events_replays_its_saved_laps() {
        let mut race = race();
        race.events.clear();
        let replay = replay_of(race);
        assert_eq!(laps(&replay.snapshot(8_600)), [(0, 2), (1, 1)]);
        assert_eq!(replay.snapshot(13_600).state, RaceStatus::Over);
        // Nothing to say but the end.
        assert_eq!(
            replay.cues(0, replay.length_ms()),
            [AnnouncementDto::RaceOver { winner: Some(0) }]
        );
    }

    #[test]
    fn a_qualifying_one_at_a_time_shows_each_run_on_a_lane_of_its_own() {
        // Both drive on lane 2, one after the other; each run has its own
        // race clock from a flying start.
        let mut second = entry(1, 2, 8, &[3.9, 7.8]);
        let mut first = entry(2, 2, 7, &[4.2, 8.4]);
        for entry in [&mut first, &mut second] {
            entry.time_s = None;
        }
        let mut events = vec![event(ResultEventKind::Start, 0.0, None)];
        events.push(pass(0.0, 2, PassStatus::Started, 0));
        events.push(pass(4.2, 2, PassStatus::Lap, 1));
        events.push(pass(8.4, 2, PassStatus::Finished, 2));
        events.push(event(ResultEventKind::End, 9.0, None));
        events.push(event(ResultEventKind::Start, 0.0, None));
        events.push(pass(0.0, 2, PassStatus::Started, 0));
        events.push(pass(3.9, 2, PassStatus::Lap, 1));
        events.push(pass(7.8, 2, PassStatus::Finished, 2));
        events.push(event(ResultEventKind::End, 8.0, None));
        let mut qualifying = result(ResultKind::Qualifying, vec![second, first], Vec::new());
        qualifying.events = events;
        let replay = replay_of(qualifying);
        let during_first = replay.snapshot(5_000);
        assert_eq!(during_first.kind, SessionKind::Qualifying);
        assert_eq!(during_first.track.lanes.len(), 2);
        // The second entry of the result drove first, on lane 1 of the view.
        assert_eq!(during_first.qualifying.run, [1]);
        assert_eq!(
            during_first
                .standings
                .iter()
                .map(|s| (s.lane, s.laps, s.best_lap_ms))
                .collect::<Vec<_>>(),
            [(1, 1, Some(4_200)), (0, 0, None)]
        );
        let between = replay.snapshot(9_000 + BETWEEN_RUNS_MS / 2);
        assert_eq!(between.state, RaceStatus::BetweenRuns);
        assert_eq!(between.qualifying.run, [0]);
        let second_run = replay.snapshot(9_000 + BETWEEN_RUNS_MS + 4_000);
        assert_eq!(second_run.elapsed_ms, 4_000);
        assert_eq!(second_run.standings[0].lane, 0);
        assert_eq!(second_run.standings[0].best_lap_ms, Some(3_900));
        let over = replay.snapshot(replay.length_ms());
        let podium = over.podium.expect("the pole screen");
        assert_eq!(podium.ranking, PodiumRanking::Qualifying);
        assert!(
            replay
                .cues(0, replay.length_ms())
                .contains(&AnnouncementDto::QualifyingRunOver {
                    lane: 1,
                    position: 2
                })
        );
    }

    #[test]
    fn a_replay_shows_metre_laps_with_the_marks_per_lap_they_were_driven_with() {
        let mut driven = race();
        driven.entries[0].metre_lap = Some(47);
        driven.marks_per_lap = Some(1_200);
        let run = [saved(1, "race", driven)];
        let replay = Replay::new(&run[0], &run, Known::default()).unwrap();
        let over = replay.snapshot(replay.length_ms() - 1);
        assert_eq!(over.track.marks_per_lap, Some(1_200));
        assert_eq!(over.podium.unwrap().entries[0].metre_lap, Some(47));
        // A result saved before says nothing of them.
        let run = [saved(1, "race", race())];
        let replay = Replay::new(&run[0], &run, Known::default()).unwrap();
        assert_eq!(replay.snapshot(1_000).track.marks_per_lap, None);
    }

    /// A race in heats: two heats of two drivers on two lanes and its
    /// overall result.
    fn meeting() -> Vec<SavedResult> {
        let heat = |number: usize, ends: [&[f64]; 2], drivers: [i64; 2]| {
            let entries = vec![
                entry(1, 1, drivers[0], ends[0]),
                entry(2, 2, drivers[1], ends[1]),
            ];
            let mut events = vec![event(ResultEventKind::Start, 0.0, None)];
            events.extend(entries.iter().flat_map(passes_of));
            let end = ends[1].last().copied().unwrap();
            events.push(event(ResultEventKind::End, end, None));
            let mut heat = result(ResultKind::Heat, entries.clone(), events);
            heat.heat = Some(ResultHeat {
                number,
                round: ResultRound::Heats,
            });
            heat.standings_after = entries
                .iter()
                .map(|entry| ResultEntry {
                    reaction_s: None,
                    start_gap_s: None,
                    metre_lap: None,
                    lane: None,
                    heats: Some(number),
                    ..entry.clone()
                })
                .collect();
            heat
        };
        let first = heat(1, [&[4.0, 8.0], &[5.0, 10.0]], [7, 8]);
        let second = heat(2, [&[4.5, 9.0], &[5.5, 11.0]], [8, 7]);
        let mut overall = result(
            ResultKind::Meeting,
            vec![entry(1, 1, 8, &[]), entry(2, 2, 7, &[])],
            Vec::new(),
        );
        for entry in &mut overall.entries {
            entry.lane = None;
        }
        vec![
            saved(1, "meeting", first),
            saved(2, "meeting", second),
            saved(3, "meeting", overall),
        ]
    }

    #[test]
    fn the_overall_result_plays_its_heats_with_the_finish_screen_between() {
        let run = meeting();
        let replay = Replay::new(&run[2], &run, Known::default()).unwrap();
        assert_eq!(replay.part_starts(), [0, 10_000 + HEAT_SCREEN_MS]);
        assert_eq!(
            replay.length_ms(),
            10_000 + HEAT_SCREEN_MS + 11_000 + END_SCREEN_MS
        );
        let first = replay.snapshot(6_000);
        assert_eq!(first.state, RaceStatus::Running);
        let meeting = first.meeting.as_ref().expect("the race in heats");
        assert_eq!(meeting.shown_heat, Some(0));
        assert_eq!(meeting.heats.len(), 2);
        assert_eq!(meeting.entrants.len(), 2);
        let screen = replay.snapshot(12_000);
        assert_eq!(screen.state, RaceStatus::BetweenRuns);
        assert!(screen.heat_podium.is_some());
        assert_eq!(screen.podium, None);
        let meeting = screen.meeting.as_ref().unwrap();
        assert_eq!(meeting.current_heat, Some(1));
        assert_eq!(meeting.rounds[0].standings.len(), 2);
        let second = replay.snapshot(20_000 + 5_000);
        assert_eq!(second.meeting.as_ref().unwrap().shown_heat, Some(1));
        assert_eq!(laps(&second), [(0, 1), (1, 0)]);
        let finale = replay.snapshot(replay.length_ms() - 1);
        assert_eq!(finale.state, RaceStatus::Over);
        assert_eq!(finale.heat_podium, None);
        let podium = finale.podium.expect("the overall winner screen");
        assert_eq!(podium.entries[0].driver.as_ref().map(|d| d.id), Some(8));
        let cues = replay.cues(0, replay.length_ms());
        assert!(cues.contains(&AnnouncementDto::HeatOver { heat: 1 }));
        assert!(matches!(
            cues.last(),
            Some(AnnouncementDto::MeetingOver { winner: Some(driver) }) if driver.id == 8
        ));
    }

    #[test]
    fn an_overall_result_without_its_heats_has_nothing_to_play() {
        let run = meeting();
        assert!(Replay::new(&run[2], &run[2..], Known::default()).is_none());
    }

    #[test]
    fn a_heat_alone_ends_with_its_finish_screen() {
        let run = meeting();
        let replay = Replay::new(&run[1], &run, Known::default()).unwrap();
        assert_eq!(replay.part_starts(), [0]);
        assert_eq!(replay.length_ms(), 11_000 + HEAT_SCREEN_MS);
        let end = replay.snapshot(replay.length_ms());
        assert_eq!(end.state, RaceStatus::BetweenRuns);
        assert!(end.heat_podium.is_some());
        assert_eq!(end.meeting.unwrap().shown_heat, Some(1));
    }

    #[test]
    fn the_player_plays_at_its_speed_pauses_and_jumps_silently() {
        let at = Instant::now();
        let mut player = ReplayPlayer::new(Arc::new(replay_of(race())), at);
        assert!(player.advance(at + Duration::from_millis(1_000)).is_empty());
        assert_eq!(player.dto(ReplayScope::All, Vec::new()).at_ms, 1_000);
        player
            .change(
                ReplayChange {
                    speed: Some(8),
                    ..ReplayChange::default()
                },
                at + Duration::from_millis(1_000),
            )
            .unwrap();
        let cues = player.advance(at + Duration::from_millis(1_500));
        assert_eq!(player.dto(ReplayScope::All, Vec::new()).at_ms, 5_000);
        assert!(cues.contains(&AnnouncementDto::LapCompleted {
            lane: 0,
            lap: 1,
            time_ms: 4_000
        }));
        assert_eq!(
            player.change(
                ReplayChange {
                    speed: Some(3),
                    ..ReplayChange::default()
                },
                at
            ),
            Err(ErrorCode::Invalid)
        );
        // A jump says nothing of what it skips.
        let now = at + Duration::from_millis(1_500);
        player
            .change(
                ReplayChange {
                    at_ms: Some(13_000),
                    paused: Some(true),
                    ..ReplayChange::default()
                },
                now,
            )
            .unwrap();
        assert!(player.advance(now + Duration::from_secs(5)).is_empty());
        assert_eq!(player.dto(ReplayScope::Own, Vec::new()).at_ms, 13_000);
        player
            .change(
                ReplayChange {
                    paused: Some(false),
                    ..ReplayChange::default()
                },
                now,
            )
            .unwrap();
        player.advance(now + Duration::from_secs(60));
        assert!(player.at_end());
        assert!(player.paused());
    }

    #[test]
    fn the_replay_message_matches_the_specification() {
        let player = ReplayPlayer::new(Arc::new(replay_of(race())), Instant::now());
        let run = meeting();
        let heats = ReplayPlayer::new(
            Arc::new(Replay::new(&run[2], &run, Known::default()).unwrap()),
            Instant::now(),
        );
        // With gauges, rain and start lights.
        let mut full = race_with_levels(true);
        full.rain = vec![slotpilot_store::ResultRain {
            from_s: 5.0,
            to_s: None,
        }];
        full.events
            .push(event(ResultEventKind::Countdown, -5.5, None));
        full.events
            .push(event(ResultEventKind::LightsOut, 0.0, None));
        full.events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        let full = ReplayPlayer::new(Arc::new(replay_of(full)), Instant::now());
        for (player, at_ms) in [
            (&player, 6_000),
            (&player, 30_000),
            (&heats, 12_000),
            (&heats, 40_000),
            (&full, 2_000),
            (&full, 6_600),
            (&full, 16_000),
        ] {
            let mut player = player.clone();
            player
                .change(
                    ReplayChange {
                        at_ms: Some(at_ms),
                        ..ReplayChange::default()
                    },
                    Instant::now(),
                )
                .unwrap();
            let message = crate::app::to_json(&crate::protocol::ServerMessage::Replay {
                replay: Some(Box::new(player.dto(ReplayScope::All, Vec::new()))),
            });
            crate::openapi::assert_matches(
                serde_json::json!({"$ref": "#/components/schemas/ServerMessage"}),
                &serde_json::from_str(&message).unwrap(),
            );
        }
        crate::openapi::assert_matches(
            serde_json::json!({"$ref": "#/components/schemas/ServerMessage"}),
            &serde_json::json!({"type": "replay", "replay": null}),
        );
    }
}
