//! The run as a result: what to save or delete, the result so far,
//! and track records.

use super::*;

impl Session {
    /// The chosen track profile, if the service should look up its track
    /// record: it changed, or results changed since the last look.
    pub fn wants_track_record(&self) -> Option<&str> {
        match &self.track_record {
            Some((track, _)) if *track == self.track.id => None,
            _ => Some(&self.track.id),
        }
    }

    /// The fastest lap saved on the track profile `track`, in ms; a lap of
    /// the run under way that beats it is announced as a track record.
    pub fn set_track_record(&mut self, track: &str, record_ms: Option<u64>) {
        self.track_record = Some((track.to_owned(), record_ms));
    }

    /// The track record of the chosen track profile as last set, in ms.
    pub fn track_record_ms(&self) -> Option<u64> {
        match &self.track_record {
            Some((track, record)) if *track == self.track.id => *record,
            _ => None,
        }
    }

    /// Announces a track record if the fastest lap of the run under way
    /// beats the one saved. Not without a lap saved before, so the first
    /// lap on a new track is no record. A replay holds the laps against
    /// the record from before the run, as its journal has it, so a run
    /// continued after a crash keeps the record it beat and does not
    /// announce it again.
    pub(super) fn check_track_record(&mut self, at: Timestamp) {
        let Some((track, Some(record))) = &self.track_record else {
            return;
        };
        let unknown = self.replay.as_ref().is_some_and(|r| !r.track_record);
        if *track != self.track.id || unknown {
            return;
        }
        // What is saved may lack a record of this run, e.g. of an earlier
        // group of a qualifying.
        let beaten = self.run.as_ref().and_then(|run| run.record.as_ref());
        let record = beaten.map_or(*record, |beaten| beaten.time_ms.min(*record));
        let best = self
            .snapshot_at(at)
            .standings
            .iter()
            .filter_map(|standing| standing.best_lap_ms.map(|time| (time, standing.lane)))
            .min();
        if let Some((time_ms, lane)) = best.filter(|(time, _)| *time < record) {
            self.track_record = Some((self.track.id.clone(), Some(time_ms)));
            let driver = self.entry_of_row(lane).and_then(|entry| entry.driver);
            // Its row is another driver's in the next run.
            let qualifying = self.heat.as_ref().and_then(Heat::qualifying);
            let by_run = qualifying.is_some_and(|(_, qualifiers)| qualifiers.by_run());
            let part = self.part_under_way();
            if let Some(run) = &mut self.run {
                let previous_ms = run.record.as_ref().map_or(record, |r| r.previous_ms);
                if let Some(part) = part
                    && run.record_of.as_ref().is_none_or(|(of, _)| *of != part)
                {
                    run.record_of = Some((part, run.record.clone()));
                }
                run.record = Some(RecordBeatenDto {
                    lane: (!by_run).then_some(lane),
                    driver,
                    time_ms,
                    previous_ms,
                });
            }
            self.say(AnnouncementDto::TrackRecord { lane, time_ms }, at);
        }
    }

    /// The heat of a race in heats, or the run of a qualifying of several,
    /// driven now or last.
    fn part_under_way(&self) -> Option<usize> {
        match self.heat.as_ref()? {
            Heat::Meeting { meeting, .. } => latest_heat(meeting),
            Heat::Qualifying { qualifying, .. } => numbered(qualifying, latest_run(qualifying)),
            Heat::Practice { .. } | Heat::Race { .. } => None,
        }
    }

    /// Heat (or run) `part` was thrown away, and with it a track record
    /// beaten there: the one from before it stands again.
    pub(super) fn drop_record(&mut self, part: usize) {
        let Some(run) = &mut self.run else {
            return;
        };
        let Some((_, before)) = run.record_of.take_if(|(of, _)| *of == part) else {
            return;
        };
        let dropped = std::mem::replace(&mut run.record, before);
        let stands = run.record.as_ref().map(|record| record.time_ms);
        if let Some(time) = stands.or(dropped.map(|record| record.previous_ms)) {
            self.track_record = Some((self.track.id.clone(), Some(time)));
        }
    }

    /// The results to save or delete since the last call, oldest first.
    /// Every run, and every heat of a race in heats, is saved once, when
    /// it is over.
    pub fn take_result_changes(&mut self) -> Vec<ResultChange> {
        self.collect_results();
        if !self.result_changes.is_empty() {
            self.track_record = None;
        }
        std::mem::take(&mut self.result_changes)
    }

    pub(super) fn collect_results(&mut self) {
        let penalties = self.result_penalties_by_heat();
        let corrections = self.result_corrections_by_heat();
        let (Some(run), Some(heat)) = (&mut self.run, &self.heat) else {
            return;
        };
        let of = heat.qualifying();
        let log = &self.log;
        let past_crews = &self.past_crews;
        let timing = results::Measurements {
            timing: &self.timing,
            pits: &self.pits,
            crews: &self.crews,
            reactions: &self.reactions,
            start_gaps: &self.start_gaps,
        };
        let lap_notes = &self.lap_notes;
        let lengths = lap_notes::lane_lengths_mm(&self.track);
        let logs_laps = run.logs_laps;
        let mut save = |mut result: RaceResult, heat: Option<usize>| {
            result.events = log.events(heat);
            result.penalties = result_penalties(&result, &penalties, heat, of);
            result.corrections = result_corrections(&result, &corrections, heat, of);
            self.result_changes.push(ResultChange::Save {
                run: run.id.clone(),
                result: Box::new(result),
                laps: logs_laps.then(|| Box::new(lap_notes.of(heat, &lengths))),
            });
        };
        match heat {
            Heat::Practice { practice, .. } if practice.is_over() && !run.saved => {
                save(
                    results::practice_result(&run.info, practice, &run.stints, run.length, timing),
                    None,
                );
                run.saved = true;
            }
            Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            } if qualifying.is_over() && !run.saved => {
                if let Some(length) = run.length {
                    save(
                        results::qualifying_result(
                            &run.info, qualifying, qualifiers, None, length, timing,
                        ),
                        None,
                    );
                }
                run.saved = true;
            }
            Heat::Race { race, .. } if race.is_over() && !run.saved => {
                save(
                    results::race_result(&run.info, race, &run.lanes, timing),
                    None,
                );
                run.saved = true;
            }
            Heat::Meeting {
                meeting, entrants, ..
            } => {
                for index in 0..meeting.heats().len() {
                    if !meeting.heat_driven(index) || run.heats_saved.contains(&index) {
                        continue;
                    }
                    let info = run.heat_info(index);
                    let measured = results::Measurements {
                        crews: past_crews.get(&index).unwrap_or(timing.crews),
                        ..timing
                    };
                    save(
                        results::heat_result(&info, meeting, index, entrants, measured),
                        Some(index),
                    );
                    run.heats_saved.push(index);
                }
                if meeting.is_over() && !run.saved {
                    let mut result = results::meeting_result(&run.info, meeting, entrants);
                    // Its heats have the race events.
                    result.events = Vec::new();
                    self.result_changes.push(ResultChange::Save {
                        run: run.id.clone(),
                        result: Box::new(result),
                        laps: None,
                    });
                    run.saved = true;
                }
            }
            _ => {}
        }
    }

    /// The run under way, or just over, as a result so far with its race
    /// events, and its id; for a race in heats the heat under way or driven
    /// last. `None` in setup.
    /// The id of the run under way or just over, whose results may still
    /// change here.
    pub fn run_id(&self) -> Option<String> {
        self.run.as_ref().map(|run| run.id.clone())
    }

    pub fn run_result(&self) -> Option<(String, RaceResult)> {
        let (run, heat) = (self.run.as_ref()?, self.heat.as_ref()?);
        let of = heat.qualifying();
        let (mut result, heat) = match heat {
            Heat::Practice { practice, .. } => (
                results::practice_result(
                    &run.info,
                    practice,
                    &run.stints,
                    run.length,
                    self.measurements(),
                ),
                None,
            ),
            Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            } => (
                results::qualifying_result(
                    &run.info,
                    qualifying,
                    qualifiers,
                    None,
                    run.length?,
                    self.measurements(),
                ),
                None,
            ),
            Heat::Race { race, .. } => (
                results::race_result(&run.info, race, &run.lanes, self.measurements()),
                None,
            ),
            Heat::Meeting {
                meeting, entrants, ..
            } => {
                let index = latest_heat(meeting)?;
                let info = run.heat_info(index);
                let result = if meeting.heat_driven(index) {
                    let measured = results::Measurements {
                        crews: self.crews_of(Some(index)),
                        ..self.measurements()
                    };
                    results::heat_result(&info, meeting, index, entrants, measured)
                } else {
                    results::running_heat_result(&info, meeting, entrants, self.measurements())?
                };
                (result, Some(index))
            }
        };
        result.events = self.log.events(heat);
        result.penalties = result_penalties(&result, &self.result_penalties_by_heat(), heat, of);
        result.corrections =
            result_corrections(&result, &self.result_corrections_by_heat(), heat, of);
        Some((run.id.clone(), result))
    }

    /// Run `run` of the qualifying alone as a result so far, for the lap
    /// log.
    pub(super) fn qualifying_run_result(&self, run: usize) -> Option<RaceResult> {
        let record = self.run.as_ref()?;
        let of = self.heat.as_ref()?.qualifying();
        let (qualifying, qualifiers) = of?;
        let mut result = results::qualifying_result(
            &record.heat_info(run),
            qualifying,
            qualifiers,
            Some(run),
            record.length?,
            self.measurements(),
        );
        let number = Some(run + 1);
        result.events = self.log.events(None);
        result.events.retain(|event| event.run == number);
        result.penalties = result_penalties(&result, &self.result_penalties_by_heat(), None, of);
        result.penalties.retain(|penalty| penalty.run == number);
        result.corrections =
            result_corrections(&result, &self.result_corrections_by_heat(), None, of);
        result
            .corrections
            .retain(|correction| correction.run == number);
        Some(result)
    }

    /// The penalties of the run as results keep them, but for whom they
    /// are: by heat (in a race in heats), with the standings row and
    /// track lane.
    pub(super) fn result_penalties_by_heat(&self) -> Vec<(PenaltyView, ResultPenalty)> {
        let replacement_ms = saturating_millis(self.profile().rules.stop_and_go.replacement);
        self.penalty_views()
            .into_iter()
            .map(|view| {
                let meta = self.penalty_meta.get(&(view.heat, view.record.id.0));
                let penalty = ResultPenalty {
                    run: view.run.map(|run| run + 1),
                    id: view.record.id.0,
                    lane: Some(view.lane + 1),
                    driver: None,
                    penalty: match view.record.penalty {
                        Penalty::Time(time) => ResultPenaltyKind::Time {
                            time_ms: saturating_millis(time),
                        },
                        Penalty::Laps(laps) => ResultPenaltyKind::Laps { laps },
                        Penalty::StopAndGo => ResultPenaltyKind::StopAndGo { replacement_ms },
                        Penalty::Disqualified => ResultPenaltyKind::Disqualified {},
                    },
                    status: result_penalty_status(view.record.status),
                    lap: view.record.lap,
                    at_s: meta.map(|meta| meta.at_ms as f64 / 1_000.0),
                    name: meta.and_then(|meta| meta.name.clone()),
                    source: meta.map_or(PenaltySource::RaceControl, |meta| meta.source),
                };
                (view, penalty)
            })
            .collect()
    }

    /// The corrections of the run as results keep them, but for whom they
    /// are: by heat (in a race in heats), with the standings row and
    /// track lane.
    fn result_corrections_by_heat(&self) -> Vec<(CorrectionView, ResultCorrection)> {
        self.correction_views()
            .into_iter()
            .map(|view| {
                let at_ms = self.correction_at.get(&(view.heat, view.record.id.0));
                let correction = ResultCorrection {
                    run: view.run.map(|run| run + 1),
                    id: view.record.id.0,
                    lane: Some(view.lane + 1),
                    driver: None,
                    correction: result_correction_kind(view.record.correction),
                    revoked: view.record.revoked,
                    at_s: at_ms.map(|&ms| results::seconds(Duration::from_millis(ms))),
                };
                (view, correction)
            })
            .collect()
    }

    /// Asks to delete what was saved of the run under way, unless it is
    /// over; `always` also when it is over (race control discards it). The
    /// start order and the best laps a finished qualifying gave go with it;
    /// those of the one before do not come back.
    pub(super) fn forget_run(&mut self, always: bool) {
        let forgotten = always || !self.is_over();
        let unsaved = forgotten.then(|| self.unsaved_laps()).flatten();
        if let Some(run) = self.run.take()
            && forgotten
        {
            if always && self.qualifying_run.as_ref() == Some(&run.id) {
                self.qualifying_result = None;
                self.qualifying_best.clear();
                self.qualifying_run = None;
            }
            self.result_changes.push(ResultChange::Forget {
                run: run.id,
                state: thrown_away(always),
                unsaved,
            });
        }
    }

    /// The service could not save the result of `run`, of heat `heat` (in
    /// a race in heats, counting from 0) or of the whole run: if the run is
    /// still here, it is handed over again at the next look.
    pub fn result_not_saved(&mut self, run: &str, heat: Option<usize>) {
        if self.run.as_ref().is_some_and(|record| record.id == run) {
            self.save_again(heat);
        }
    }

    /// A penalty changed what was saved of the run, of heat `heat` in a
    /// race in heats: it is saved again, replacing the earlier result, with
    /// every heat after it, as their standings count it too.
    pub(super) fn save_again(&mut self, heat: Option<usize>) {
        let Some(run) = &mut self.run else {
            return;
        };
        if let Some(heat) = heat {
            run.heats_saved.retain(|&saved| saved < heat);
        }
        run.saved = false;
    }

    /// What the run measured besides lap times, for its results.
    pub(super) fn measurements(&self) -> results::Measurements<'_> {
        results::Measurements {
            timing: &self.timing,
            pits: &self.pits,
            crews: &self.crews,
            reactions: &self.reactions,
            start_gaps: &self.start_gaps,
        }
    }
}

/// The penalties of heat `heat` (`None`: the whole run) for `result`,
/// each with the driver it is for; `of` in a qualifying, whose runs are all
/// in one result.
fn result_penalties(
    result: &RaceResult,
    penalties: &[(PenaltyView, ResultPenalty)],
    heat: Option<usize>,
    of: Option<(&Qualifying, &Qualifiers)>,
) -> Vec<ResultPenalty> {
    penalties
        .iter()
        .filter(|(view, _)| of.is_some() || view.heat == heat)
        .map(|(view, penalty)| ResultPenalty {
            driver: result_driver(result, (view.heat, view.row), penalty.lane, of),
            ..penalty.clone()
        })
        .collect()
}

/// The corrections of `result` (heat `heat` of a race in heats) with the
/// driver each is for; `of` in a qualifying, as for penalties.
fn result_corrections(
    result: &RaceResult,
    corrections: &[(CorrectionView, ResultCorrection)],
    heat: Option<usize>,
    of: Option<(&Qualifying, &Qualifiers)>,
) -> Vec<ResultCorrection> {
    corrections
        .iter()
        .filter(|(view, _)| of.is_some() || view.heat == heat)
        .map(|(view, correction)| ResultCorrection {
            driver: result_driver(result, (view.heat, view.row), correction.lane, of),
            ..correction.clone()
        })
        .collect()
}

/// The driver at `place` of the standings on `lane` (counting from 1) in
/// `result`. In qualifying several may have driven on the lane: the place
/// says who, by `of`.
fn result_driver(
    result: &RaceResult,
    place: Place,
    lane: Option<usize>,
    of: Option<(&Qualifying, &Qualifiers)>,
) -> Option<ResultDriver> {
    if let Some((qualifying, qualifiers)) = of {
        qualifiers
            .entry_at(qualifying, place)
            .and_then(|entry| entry.driver.as_ref())
            .map(ResultDriver::from)
    } else {
        result
            .entries
            .iter()
            .find(|entry| entry.lane == lane)
            .and_then(|entry| entry.driver.clone())
    }
}

/// The results a replay of the journal saved, as results to save where
/// missing: the last of each run, kind and heat (a penalty or correction
/// saves one again), in the order they came. Deletions were done before.
pub(super) fn rebuilt_results(changes: Vec<ResultChange>) -> Vec<ResultChange> {
    let mut rebuilt: Vec<ResultChange> = Vec::new();
    for change in changes {
        let (run, result, laps) = match change {
            ResultChange::Save { run, result, laps }
            | ResultChange::SaveIfMissing { run, result, laps } => (run, result, laps),
            // Written once however often it is asked for.
            ResultChange::ForgetHeat { .. } => {
                rebuilt.push(change);
                continue;
            }
            ResultChange::Forget { .. } | ResultChange::Name { .. } => continue,
        };
        rebuilt.retain(|earlier| {
            !matches!(earlier, ResultChange::SaveIfMissing { run: of, result: saved, .. }
                if *of == run && saved.kind == result.kind && saved.heat == result.heat)
        });
        rebuilt.push(ResultChange::SaveIfMissing { run, result, laps });
    }
    rebuilt
}
