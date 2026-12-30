//! What the lap log needs of the run under way beside its results: when
//! each lap ended, on which place, by which device, and the passes that did
//! not count. Noted as it happens, and again when the run is rebuilt from
//! its journal.

use slotpilot_store::lap_log::{
    DriveHead, DriveState, DrivenLap, LapBatch, LapNotes, LapStint, PassReason, UncountedPass,
    utc_millis,
};
use slotpilot_store::{ResultHeat, ResultRound};

use super::*;

/// How far the computer's clock and the race clock may drift apart before
/// the times of laps follow the computer's: commands know the time to the
/// second only.
const DRIFT_MS: i64 = 2_000;

/// Tells the computer's clock from the race clock: a time on the race clock
/// and what the computer's clock showed then.
#[derive(Default)]
pub(super) struct WallTime(Option<(Timestamp, i64)>);

impl WallTime {
    /// The race clock shows `at` as the computer's clock shows `utc`.
    pub fn anchor(&mut self, at: Timestamp, utc: &str) {
        let Some(utc) = utc_millis(utc) else { return };
        if self
            .utc_at(at)
            .is_none_or(|expected| (expected - utc).abs() >= DRIFT_MS)
        {
            self.0 = Some((at, utc));
        }
    }

    /// What the computer's clock showed at `at`, in Unix milliseconds.
    pub fn utc_at(&self, at: Timestamp) -> Option<i64> {
        let (since, utc) = self.0?;
        Some(utc + at.as_millis() as i64 - since.as_millis() as i64)
    }
}

/// The laps and passes of the run under way.
#[derive(Default)]
pub(super) struct LapNoter {
    /// By heat, in a race in heats, and by run in a qualifying of several.
    parts: BTreeMap<Option<usize>, Noted>,
    clock: WallTime,
    /// The last pass of each track lane.
    last_pass: HashMap<usize, Timestamp>,
}

/// The laps and passes of a run, or of a heat of it.
#[derive(Default)]
struct Noted {
    all: LapNotes,
    /// Those not handed over yet to be written while the run goes on.
    fresh: LapNotes,
    /// Some were handed over before.
    begun: bool,
}

/// Who drives on a lane, as a pass there finds it.
pub(super) struct OnLane {
    /// The number of their entry in the lap log.
    entry: usize,
    on: LaneEntry,
    /// Laps driven before the pass.
    laps: usize,
}

/// A pass at start/finish and what became of it.
pub(super) struct Passed<'a> {
    pub lane: usize,
    pub status: PassStatus,
    /// The lap time, if it counted.
    pub time: Option<Duration>,
    /// It counted a lap whose time says nothing about the driving.
    pub off_pace: bool,
    pub device: Option<&'a ResultDevice>,
    pub moment: &'a Moment,
}

impl LapNoter {
    /// The race clock shows `at` as the computer's clock shows `utc`.
    pub fn anchor(&mut self, at: Timestamp, utc: &str) {
        self.clock.anchor(at, utc);
    }

    /// Everything noted of heat (or run) `part`, or without one of all of
    /// them, driven on lanes of `lengths_mm`.
    pub fn of(&self, part: Option<usize>, lengths_mm: &[Option<u32>]) -> LapNotes {
        let mut notes = LapNotes {
            lane_lengths_mm: lengths_mm.to_vec(),
            ..LapNotes::default()
        };
        for (of, noted) in &self.parts {
            if part.is_none() || *of == part {
                join(&mut notes, noted.all.clone());
            }
        }
        notes
    }

    /// Forgets heat `heat`, which is driven again.
    pub fn drop_heat(&mut self, heat: usize) {
        self.parts.remove(&Some(heat));
    }

    /// Forgets run `run` of a qualifying, which is driven again. The laps
    /// handed over of the whole qualifying became the discarded ones, so
    /// those of its other runs are handed over anew.
    pub fn drop_run(&mut self, run: usize) {
        self.parts.remove(&Some(run));
        for noted in self.parts.values_mut() {
            noted.fresh = noted.all.clone();
            noted.begun = false;
        }
    }

    fn pass(&mut self, passed: &Passed, on: Option<OnLane>, place: Option<usize>) {
        let Passed {
            lane,
            status,
            time,
            off_pace,
            device,
            moment,
        } = *passed;
        let gap = self
            .last_pass
            .insert(lane, moment.at)
            .and_then(|before| moment.at.since(before));
        let ended_ms = self.clock.utc_at(moment.at);
        let device = device.map(|device| device.id.to_string());
        let clock_ms = Some(moment.elapsed_ms);
        let noted = self.parts.entry(part_of(moment)).or_default();
        if let (Some(time), Some(on)) = (time, on.as_ref()) {
            let lap = DrivenLap {
                number: on.laps + 1,
                time_ms: Some(saturating_millis(time)),
                clock_ms,
                ended_ms,
                place,
                device,
                penalised: status == PassStatus::Penalty,
                off_pace,
                driver: None,
            };
            for notes in [&mut noted.all, &mut noted.fresh] {
                stint(notes, lane, on).laps.push(lap.clone());
            }
        } else if let Some(reason) = PassReason::of(status) {
            let pass = UncountedPass {
                entry: on.map(|on| on.entry),
                lane: Some(lane + 1),
                at_ms: ended_ms,
                clock_ms,
                reason,
                device,
                gap_ms: gap.map(saturating_millis),
            };
            noted.fresh.passes.push(pass.clone());
            noted.all.passes.push(pass);
        }
    }

    /// What is new of the qualifying `run`, all its runs together; `None`
    /// if nothing is or its result has it.
    fn qualifying_batch(&mut self, run: &RunRecord, lengths: &[Option<u32>]) -> Option<LapBatch> {
        let mut notes = LapNotes::default();
        let mut begun = false;
        for noted in self.parts.values_mut() {
            join(&mut notes, std::mem::take(&mut noted.fresh));
            begun |= noted.begun;
        }
        if run.saved || notes == LapNotes::default() {
            return None;
        }
        self.parts.values_mut().for_each(|noted| noted.begun = true);
        notes.lane_lengths_mm = lengths.to_vec();
        Some(LapBatch {
            run: run.id.clone(),
            head: head(&run.info, "qualifying", None),
            first: !begun,
            notes,
        })
    }

    /// Notes who was at the controller for the lap noted last of `entry`.
    fn at_the_wheel(&mut self, part: Option<usize>, entry: usize, driver: Option<i64>) {
        let Some(noted) = self.parts.get_mut(&part) else {
            return;
        };
        for notes in [&mut noted.all, &mut noted.fresh] {
            let stint = notes.stints.iter_mut().find(|stint| stint.entry == entry);
            if let Some(lap) = stint.and_then(|stint| stint.laps.last_mut()) {
                lap.driver = driver;
            }
        }
    }
}

/// Which part of the run notes at `moment` belong to.
fn part_of(moment: &Moment) -> Option<usize> {
    moment.run.or(moment.heat)
}

/// Adds what `more` notes of another part of the run.
fn join(notes: &mut LapNotes, more: LapNotes) {
    notes.stints.extend(more.stints);
    notes.passes.extend(more.passes);
}

/// The stint of `on` on track lane `lane` in `notes`.
fn stint<'a>(notes: &'a mut LapNotes, lane: usize, on: &OnLane) -> &'a mut LapStint {
    let driver = on.on.driver.as_ref().map(|driver| driver.id);
    let stint = notes.stint(on.entry, Some(lane + 1), driver);
    stint.team = on.on.team.as_ref().and_then(|team| team.id);
    stint.car = on.on.car.as_ref().map(|car| car.id);
    stint.scale = on.on.car.as_ref().and_then(|car| car.scale);
    stint
}

impl Session {
    /// Whether the laps of a run begun now go into the lap log: not on the
    /// simulator, whose laps nobody drove.
    pub(super) fn logs_laps(&self) -> bool {
        self.track.main_device().connection.is_hardware()
    }

    /// Who drives on track lane `lane`, before a pass there is applied.
    pub(super) fn on_lane(&self, lane: usize) -> Option<OnLane> {
        let run = self.run.as_ref().filter(|run| run.logs_laps)?;
        let ((of, row), laps) = self.driving(lane)?;
        let on = match &self.heat {
            Some(Heat::Meeting { .. }) => self.team_entry(lane),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => qualifiers.entry_at(qualifying, (of, row)).cloned(),
            Some(Heat::Practice { .. }) => run.stints.get(row).map(|stint| stint.entry.clone()),
            _ => run.lanes.get(row).cloned(),
        };
        // The runs of a qualifying are one drive of the log: whoever drives
        // on a lane in another is another entry.
        let before = match &self.heat {
            Some(Heat::Qualifying { .. }) => of.unwrap_or(0) * self.track.lanes.len(),
            _ => 0,
        };
        Some(OnLane {
            entry: before + row + 1,
            on: on.unwrap_or_default(),
            laps,
        })
    }

    /// Notes a pass at start/finish for the lap log; `on` is who drove
    /// there.
    pub(super) fn note_pass(&mut self, passed: &Passed, on: Option<OnLane>) {
        if !self.run.as_ref().is_some_and(|run| run.logs_laps) {
            return;
        }
        if let Some(time) = passed.time.filter(|_| !passed.off_pace) {
            self.usual_lap(passed.lane, time);
        }
        let heat = passed.moment.heat;
        let entry = on.as_ref().map(|on| on.entry);
        let counted = passed.time.is_some() && on.is_some();
        let place = counted
            .then_some(heat)
            .and_then(|heat| self.place_of(passed.lane, heat));
        // Drivers do not change in qualifying.
        let driver = on
            .as_ref()
            .filter(|_| counted && !matches!(self.heat, Some(Heat::Qualifying { .. })))
            .map(|on| {
                let starting = on.on.driver.as_ref().map(|driver| driver.id);
                self.crews.current(self.crew_row(passed.lane), starting)
            });
        self.lap_notes.pass(passed, on, place);
        if let (Some(driver), Some(entry)) = (driver, entry) {
            self.lap_notes
                .at_the_wheel(part_of(passed.moment), entry, driver);
        }
    }

    /// The place of who drives on track lane `lane` right now, counting
    /// from 1; in qualifying over all runs.
    fn place_of(&self, lane: usize, heat: Option<usize>) -> Option<usize> {
        let at = match self.heat.as_ref()? {
            Heat::Practice { practice, .. } => {
                let everyone = practice.everyone();
                everyone.iter().position(|s| s.on_lane && s.lane == lane)
            }
            Heat::Qualifying { qualifying, .. } => {
                let seats = qualifying.seats(qualifying.latest_run()?);
                let seat = seats.iter().find(|seat| seat.lane == lane)?;
                let standings = qualifying.standings();
                standings
                    .iter()
                    .position(|s| s.participant == seat.participant)
            }
            Heat::Race { race, .. } => race.standings().iter().position(|s| s.lane == lane),
            Heat::Meeting { meeting, .. } => {
                let heat = heat?;
                let seats = &meeting.heats().get(heat)?.seats;
                let seat = seats.iter().position(|seat| seat.lane == lane)?;
                let race = meeting.heat_race_of(heat)?;
                race.standings().iter().position(|s| s.lane == seat)
            }
        };
        at.map(|at| at + 1)
    }

    /// What the lap log needs of heat `heat` of the run (of the run, if it
    /// has none); `None` if its laps do not go there.
    pub(super) fn laps_noted(&self, heat: Option<usize>) -> Option<Box<LapNotes>> {
        self.run.as_ref().filter(|run| run.logs_laps)?;
        let lengths = lane_lengths_mm(&self.track);
        Some(Box::new(self.lap_notes.of(heat, &lengths)))
    }

    /// The run (or heat) under way with its laps, for a run that will not
    /// be saved.
    pub(super) fn unsaved_laps(&self) -> Option<UnsavedLaps> {
        self.run.as_ref().filter(|run| run.logs_laps)?;
        let (_, result) = self.run_result()?;
        let laps = self.laps_noted(result.heat.map(|heat| heat.number - 1))?;
        Some(UnsavedLaps {
            result: Box::new(result),
            laps,
        })
    }

    /// The laps and passes since the last call, to write while the run goes
    /// on; not of what is over, whose result has them. Call it after
    /// [`take_result_changes`](Self::take_result_changes).
    pub fn take_lap_batches(&mut self) -> Vec<LapBatch> {
        let lengths = lane_lengths_mm(&self.track);
        let Some(run) = self.run.as_ref().filter(|run| run.logs_laps) else {
            return Vec::new();
        };
        let mut batches = Vec::new();
        let qualifying = matches!(self.heat, Some(Heat::Qualifying { .. }));
        if qualifying {
            // One drive, whatever runs it has.
            batches.extend(self.lap_notes.qualifying_batch(run, &lengths));
            return batches;
        }
        for (&heat, noted) in &mut self.lap_notes.parts {
            if noted.fresh == LapNotes::default() {
                continue;
            }
            let mut notes = std::mem::take(&mut noted.fresh);
            let saved = match heat {
                Some(heat) => run.heats_saved.contains(&heat),
                None => run.saved,
            };
            if saved {
                continue;
            }
            notes.lane_lengths_mm.clone_from(&lengths);
            let info = heat.map_or_else(|| run.info.clone(), |heat| run.heat_info(heat));
            let round = match &self.heat {
                Some(Heat::Meeting { meeting, .. }) => heat
                    .and_then(|heat| meeting.heats().get(heat))
                    .map(|heat| results::round(heat.round)),
                _ => None,
            };
            batches.push(LapBatch {
                run: run.id.clone(),
                head: head(
                    &info,
                    match self.kind {
                        SessionKind::Practice => "practice",
                        SessionKind::Qualifying => "qualifying",
                        SessionKind::Race => "race",
                        SessionKind::Mini => "mini",
                    },
                    heat.map(|heat| (heat + 1, round.unwrap_or(ResultRound::Heats))),
                ),
                first: !std::mem::replace(&mut noted.begun, true),
                notes,
            });
        }
        batches
    }

    /// Run `run` of the qualifying under way with its laps, thrown away to
    /// be driven again.
    pub(super) fn unsaved_run(&self, run: usize) -> Option<UnsavedLaps> {
        self.run.as_ref().filter(|run| run.logs_laps)?;
        Some(UnsavedLaps {
            result: Box::new(self.qualifying_run_result(run)?),
            laps: self.laps_noted(Some(run))?,
        })
    }

    /// The id of the run a crash interrupted, while race control has not
    /// decided what becomes of it.
    pub fn interrupted_run(&self) -> Option<&str> {
        self.recovery.as_ref()?.run.as_deref()
    }

    /// The track profiles whose main device is the simulator, with its id.
    pub fn simulated_tracks(&self) -> HashMap<String, DeviceId> {
        self.tracks
            .iter()
            .filter(|track| !track.main_device().connection.is_hardware())
            .map(|track| (track.id.clone(), track.main_device().id))
            .collect()
    }
}

/// The head of the drive of `info`, a run of `kind`, in heat `heat`.
fn head(info: &RunInfo, kind: &'static str, heat: Option<(usize, ResultRound)>) -> DriveHead {
    DriveHead {
        heat,
        kind,
        started_ms: utc_millis(&info.started_at),
        track: (info.track.id.clone(), info.track.name.clone()),
        race_profile: (info.race_profile.id.clone(), info.race_profile.name.clone()),
    }
}

/// The length of each lane of `track`, in millimetres.
pub(crate) fn lane_lengths_mm(track: &TrackProfile) -> Vec<Option<u32>> {
    track
        .lanes
        .iter()
        .map(|lane| lane.length_cm.and_then(|length| length.checked_mul(10)))
        .collect()
}

/// What was driven of a run (or heat) that is not saved, for the lap log.
#[derive(Debug, Clone, PartialEq)]
pub struct UnsavedLaps {
    /// The result so far.
    pub result: Box<RaceResult>,
    pub laps: Box<LapNotes>,
}

impl UnsavedLaps {
    /// As the lap log takes them.
    pub fn parts(&self) -> (&RaceResult, &LapNotes) {
        (&self.result, &self.laps)
    }
}

/// What becomes of the laps of a run thrown away.
pub(super) fn thrown_away(discarded: bool) -> DriveState {
    if discarded {
        DriveState::Discarded
    } else {
        DriveState::Restarted
    }
}

/// The heat (counting from 0) `heat` names.
pub(crate) fn heat_index(heat: Option<ResultHeat>) -> Option<usize> {
    heat.map(|heat| heat.number - 1)
}
