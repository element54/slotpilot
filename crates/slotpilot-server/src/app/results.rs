//! Saved results: saving those of the session, the series they go to,
//! and the track record.

use super::*;

impl App {
    /// The run under way, or just over, as its result so far with its race
    /// events, and the run's id; `None` in setup.
    /// The id of the run the session holds, under way or just over.
    pub fn run_id(&self) -> Option<String> {
        self.session().run_id()
    }

    pub fn run_result(&self) -> Option<(String, slotpilot_store::RaceResult)> {
        self.session().run_result()
    }

    /// The results to save or delete, with those a replay of the journal
    /// rebuilt to be saved only where missing or out of date: saved if
    /// their run has none of their kind and heat, or one whose penalties or
    /// corrections differ (the only changes that save a result again: one
    /// journaled before the service stopped but not saved; the journal is
    /// written first, so the rebuilt one is never older), else left out.
    /// Only those are compared, since a replay may time events a
    /// millisecond apart from the run.
    pub(super) fn missing_results(&self, changes: Vec<ResultChange>) -> Vec<ResultChange> {
        if !changes
            .iter()
            .any(|change| matches!(change, ResultChange::SaveIfMissing { .. }))
        {
            return changes;
        }
        let db = self.roster.db();
        changes
            .into_iter()
            .filter_map(|change| {
                let ResultChange::SaveIfMissing { run, result, laps } = change else {
                    return Some(change);
                };
                match db.run_results(&run) {
                    Ok(saved) => {
                        let stored = saved.iter().find(|saved| {
                            saved.result.kind == result.kind && saved.result.heat == result.heat
                        });
                        match stored {
                            None => tracing::warn!("saving a result of run {run} that was lost"),
                            Some(stored)
                                if changes_after_saving(&stored.result)
                                    != changes_after_saving(&result) =>
                            {
                                tracing::warn!(
                                    "saving a result of run {run} again whose change was lost"
                                );
                            }
                            Some(_) => return None,
                        }
                        Some(ResultChange::Save { run, result, laps })
                    }
                    Err(error) => {
                        tracing::error!("cannot read the results of run {run}: {error}");
                        None
                    }
                }
            })
            .collect()
    }

    /// Saves finished results and deletes those of runs thrown away. A
    /// result that counts for a series goes to the series and round race
    /// control chose (`series`); the choice that follows, if it changed,
    /// is answered.
    pub(super) fn store_results(
        &self,
        changes: Vec<ResultChange>,
        mut series: Option<SeriesChoice>,
        evening_runs: &[String],
    ) -> Option<Option<SeriesChoice>> {
        if changes.is_empty() {
            return None;
        }
        let before = series;
        let db = self.roster.db();
        let mut failed = Vec::new();
        // Whether the lap log got the laps of them all.
        let mut logged = Ok(());
        for change in changes {
            let outcome = match &change {
                ResultChange::Save { run, result, laps } => {
                    if matches!(result.kind, ResultKind::Race | ResultKind::Meeting) {
                        self.race_ended.store(true, Ordering::SeqCst);
                    }
                    let saved = db.save_run_result(run, result, laps.as_deref());
                    saved.map(|saved| {
                        logged = saved.laps.and(std::mem::replace(&mut logged, Ok(())));
                        let id = saved.id;
                        // A run of an evening goes to a series only as its
                        // final race or the qualifying before it.
                        if let Some(choice) = series
                            && !evening_runs.contains(run)
                        {
                            series = crate::series_api::assign_chosen(&db, choice, id, result);
                        }
                    })
                }
                ResultChange::Forget {
                    run,
                    state,
                    unsaved,
                } => {
                    let parts = unsaved.as_ref().map(UnsavedLaps::parts);
                    db.forget_run(run, *state, parts).map(|forgotten| {
                        if let Err(error) = forgotten.laps {
                            logged = Err(error);
                            self.keep_failed(LapsWaiting::Run {
                                run: run.clone(),
                                state: *state,
                                due: forgotten.due,
                                unsaved: unsaved.clone().filter(|_| forgotten.under_way_due),
                            });
                        }
                    })
                }
                ResultChange::ForgetHeat { run, unsaved } => {
                    let laps = db.discard_heat_laps(run, &unsaved.result, &unsaved.laps);
                    if let Err(error) = laps {
                        logged = Err(error);
                        self.keep_failed(LapsWaiting::Heat {
                            run: run.clone(),
                            unsaved: unsaved.clone(),
                        });
                    }
                    Ok(())
                }
                ResultChange::Name { run, name } => match db.set_run_name(run, Some(name)) {
                    Ok(_) => Ok(()),
                    Err(error) => {
                        tracing::error!("cannot name run {run}: {error:?}");
                        Ok(())
                    }
                },
                // Resolved before by `missing_results`.
                ResultChange::SaveIfMissing { .. } => Ok(()),
            };
            if let Err(error) = outcome {
                tracing::error!("cannot save a result: {error}");
                if let ResultChange::Save { run, result, .. } = change {
                    failed.push((run, heat_index(result.heat)));
                }
            }
        }
        drop(db);
        if let Err(error) = logged {
            self.lap_log_fails(&error);
        }
        if !failed.is_empty() {
            // Tried again at the next publish while the run is here.
            let mut session = self.session();
            for (run, heat) in failed {
                session.result_not_saved(&run, heat);
            }
        }
        (series != before).then_some(series)
    }

    /// Assigns saved result `result` to a round of `series`, as
    /// [`slotpilot_store::Database::assign_result`] does: the place a race
    /// evening uses to assign its final and the qualifying before it.
    pub fn assign_to_series(
        &self,
        series: slotpilot_store::SeriesId,
        round: Option<slotpilot_store::RoundId>,
        result: slotpilot_store::ResultId,
    ) -> Result<slotpilot_store::RoundId, slotpilot_store::SeriesError> {
        let round = self.roster.db().assign_result(series, round, result)?;
        self.publish();
        Ok(round)
    }

    /// The series and round the results saved go to, if chosen.
    pub fn series_choice(&self) -> Option<SeriesChoice> {
        self.session().series_choice()
    }

    /// Chooses the series and round the results saved go to, or none.
    pub fn set_series_choice(&self, choice: Option<SeriesChoice>) {
        self.session().set_series_choice(choice);
        self.publish();
    }

    /// The table of the series the run on the winner screen counts for,
    /// worked out again only when the run or the results changed.
    pub(super) fn podium_series(&self) -> Option<PodiumSeriesDto> {
        let run = self.session().run_id()?;
        let db = self.roster.db();
        let stamp = db.results_stamp();
        let mut kept = self.podium_series.lock_or_recover();
        if let Some((held, held_stamp, table)) = kept.as_ref()
            && *held == run
            && *held_stamp == stamp
        {
            return table.clone();
        }
        let table = crate::series_api::podium_series(&db, &run);
        *kept = Some((run, stamp, table.clone()));
        table
    }

    /// The fastest lap saved on the track profile `track`, in ms, read
    /// again only when the saved results changed.
    fn saved_track_record(&self, track: &str) -> Option<u64> {
        let db = self.roster.db();
        let stamp = db.results_stamp();
        let mut kept = self.saved_record.lock_or_recover();
        if let Some((held, held_stamp, record)) = kept.as_ref()
            && held == track
            && *held_stamp == stamp
        {
            return *record;
        }
        let record = match db.results() {
            Ok(results) => slotpilot_store::track_record(&results, track)
                .map(|seconds| (seconds * 1_000.0).round() as u64),
            Err(error) => {
                tracing::error!("cannot read the results for the track record: {error}");
                return None;
            }
        };
        *kept = Some((track.to_owned(), stamp, record));
        record
    }

    /// The track record the race views show with `snapshot`: the fastest
    /// lap saved on its track, or a faster one of the run it shows until
    /// that is over and saved itself. Worked out anew each time, so a
    /// record lap corrected away, a run thrown away or a result deleted
    /// leaves none behind. None without a lap saved, as nothing is a
    /// record then.
    pub(super) fn shown_track_record(&self, snapshot: &Snapshot) -> Option<u64> {
        let saved = self.saved_track_record(&snapshot.track.id)?;
        if snapshot.state == RaceStatus::Over {
            return Some(saved);
        }
        let driven = snapshot
            .standings
            .iter()
            .filter(|standing| !standing.disqualified)
            .filter_map(|standing| standing.best_lap_ms);
        Some(driven.fold(saved, u64::min))
    }

    /// Tells the session the track record of the chosen track profile if
    /// it asks: after a result was saved or another track chosen.
    pub(super) fn look_up_track_record(&self) {
        let Some(track) = self.session().wants_track_record().map(str::to_owned) else {
            return;
        };
        let record = self.saved_track_record(&track);
        self.session().set_track_record(&track, record);
    }
}

/// What saves a result again once saved: its penalties by id with their
/// status, and its corrections by id with whether each is revoked.
type ChangesAfterSaving = (
    Vec<(usize, slotpilot_store::ResultPenaltyStatus)>,
    Vec<(usize, bool)>,
);

/// The [`ChangesAfterSaving`] of `result`.
fn changes_after_saving(result: &slotpilot_store::RaceResult) -> ChangesAfterSaving {
    (
        result
            .penalties
            .iter()
            .map(|penalty| (penalty.id, penalty.status))
            .collect(),
        result
            .corrections
            .iter()
            .map(|correction| (correction.id, correction.revoked))
            .collect(),
    )
}
