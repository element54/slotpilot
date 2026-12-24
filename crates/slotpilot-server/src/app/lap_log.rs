//! The lap log beside the run: the laps of the run under way are written
//! every few seconds in the background, those of a result with it, and the
//! results saved before there was a lap log are taken over while nothing
//! runs.

use slotpilot_store::{DbError, RaceResult};

use super::*;

/// About how many laps one step of taking over results writes, so the
/// database is never held for long.
const TAKE_OVER_LAPS: usize = 500;

/// How long taking over lets the database go between two steps.
const TAKE_OVER_PAUSE: Duration = Duration::from_millis(5);

impl App {
    /// Keeps new laps of the run under way (`laps`) until they are written
    /// ([`tend_lap_log`](Self::tend_lap_log)). Those of what `results`
    /// save or throw away go: the results bring them again.
    pub(super) fn keep_laps(&self, results: &[ResultChange], laps: Vec<LapBatch>) {
        let mut waiting = self.laps_waiting.lock_or_recover();
        forget_replaced(&mut waiting, results);
        waiting.extend(laps);
    }

    /// Writes the laps waiting; those that cannot be written wait on.
    pub fn write_laps(&self) {
        if let Err(error) = self.try_write_laps() {
            self.lap_log_fails(&error);
        }
    }

    fn try_write_laps(&self) -> Result<(), DbError> {
        // The database first, so that no result is saved between taking
        // the laps and writing them, which has them too.
        let db = self.roster.db();
        let mut waiting = self.laps_waiting.lock_or_recover();
        if waiting.is_empty() {
            return Ok(());
        }
        db.atomically(|db| waiting.iter().try_for_each(|batch| db.log_laps(batch)))?;
        waiting.clear();
        Ok(())
    }

    /// Writes the laps waiting and, while nothing runs, takes over the
    /// laps of results the lap log does not have: called every few seconds.
    pub fn tend_lap_log(&self) {
        let outcome = self
            .try_write_laps()
            .and_then(|()| self.take_over_results());
        match outcome {
            Ok(true) => {
                self.set_lap_log_failing(false);
            }
            Ok(false) => {}
            Err(error) => self.lap_log_fails(&error),
        }
        self.publish_status();
    }

    /// Whether the lap log now has the laps of every result.
    fn take_over_results(&self) -> Result<bool, DbError> {
        if !self.roster.db().results_to_take_over()? {
            return Ok(true);
        }
        let simulated = self.session().simulated_tracks();
        let simulated = |result: &RaceResult| {
            simulated.get(&result.track.id).is_some_and(|main| {
                let mut devices = result.events.iter().filter_map(|event| {
                    event.pass?;
                    event.device.as_ref()
                });
                devices.all(|device| device.id == *main)
            })
        };
        let begun = Instant::now();
        let (mut results, mut laps) = (0, 0);
        loop {
            if self.is_live() {
                return Ok(false);
            }
            let done = self
                .roster
                .db()
                .take_over_results(TAKE_OVER_LAPS, simulated)?;
            results += done.results;
            laps += done.laps;
            if !done.more {
                break;
            }
            std::thread::sleep(TAKE_OVER_PAUSE);
        }
        tracing::info!(
            "the lap log took over {laps} laps and passes of {results} results in {} ms",
            begun.elapsed().as_millis()
        );
        Ok(true)
    }

    /// The laps of runs that ended with a crash (or with the backup
    /// restored) and cannot go on count as thrown away.
    pub(super) fn discard_unfinished_laps(&self) {
        let run = self.session().interrupted_run().map(str::to_owned);
        if let Err(error) = self.roster.db().discard_unfinished_laps(run.as_deref()) {
            self.lap_log_fails(&error);
        }
    }

    /// The lap log could not be written: logged once, and race control is
    /// told with the next status.
    pub(super) fn lap_log_fails(&self, error: &DbError) {
        if self.set_lap_log_failing(true) {
            tracing::error!("cannot write the lap log, tried again until it works: {error}");
        } else {
            tracing::debug!("still cannot write the lap log: {error}");
        }
    }

    /// Notes whether the lap log fails, and answers whether that is new.
    fn set_lap_log_failing(&self, failing: bool) -> bool {
        let changed = self.lap_log_failing.swap(failing, Ordering::SeqCst) != failing;
        if changed && !failing {
            tracing::info!("the lap log is written again");
        }
        changed
    }
}

/// Takes the laps out of `waiting` that `results` bring again.
pub(crate) fn forget_replaced(waiting: &mut Vec<LapBatch>, results: &[ResultChange]) {
    for change in results {
        let (run, heat) = match change {
            ResultChange::Save { run, result, .. }
            | ResultChange::SaveIfMissing { run, result, .. } => {
                (run, Some(heat_index(result.heat)))
            }
            ResultChange::ForgetHeat { run, unsaved } => {
                (run, Some(heat_index(unsaved.result.heat)))
            }
            ResultChange::Forget { run, .. } => (run, None),
            ResultChange::Name { .. } => continue,
        };
        waiting.retain(|batch| {
            let of = batch.head.heat.map(|(number, _)| number - 1);
            batch.run != *run || heat.is_some_and(|heat| heat != of)
        });
    }
}
