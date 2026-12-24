//! The lap log beside the run: the laps of the run under way are written
//! every few seconds in the background, those of a result with it, and the
//! results saved before there was a lap log are taken over while nothing
//! runs.

use slotpilot_store::lap_log::{DriveState, FreeLaps, LapsDeleted};
use slotpilot_store::{Database, DbError, RaceResult};

use super::*;

/// About how many laps one step of taking over results writes, so the
/// database is never held for long.
const TAKE_OVER_LAPS: usize = 500;

/// About how many laps and passes one step of deleting takes.
const DELETE_ROWS: usize = 2_000;

/// How long taking over lets the database go between two steps.
const TAKE_OVER_PAUSE: Duration = Duration::from_millis(5);

impl App {
    /// Keeps new laps of the run under way (`laps`) until they are written
    /// ([`tend_lap_log`](Self::tend_lap_log)). Those of what `results`
    /// save or throw away go: the results bring them again. `free` was
    /// driven while nothing was measured.
    pub(super) fn keep_laps(
        &self,
        results: &[ResultChange],
        laps: Vec<LapBatch>,
        free: Option<FreeLaps>,
    ) {
        let mut waiting = self.laps_waiting.lock_or_recover();
        waiting.retain(
            |waiting| !matches!(waiting, LapsWaiting::Batch(batch) if is_replaced(batch, results)),
        );
        waiting.extend(laps.into_iter().map(LapsWaiting::Batch));
        waiting.extend(free.map(LapsWaiting::Free));
    }

    /// Keeps `laps`, which could not be written with the result they are
    /// of, until they can.
    pub(super) fn keep_failed(&self, laps: LapsWaiting) {
        self.laps_waiting.lock_or_recover().push(laps);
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
        db.atomically(|db| waiting.iter().try_for_each(|laps| laps.write(db)))?;
        waiting.clear();
        Ok(())
    }

    /// Writes the laps waiting and, while nothing runs, takes over the
    /// laps of results the lap log does not have: called every few seconds.
    pub fn tend_lap_log(&self) {
        let outcome = self
            .try_write_laps()
            .and_then(|()| self.take_over_results(false));
        match outcome {
            Ok(true) => {
                self.set_lap_log_failing(false);
            }
            Ok(false) => {}
            Err(error) => self.lap_log_fails(&error),
        }
        self.publish_status();
    }

    /// Whether the lap log now has the laps of every result: it waits while
    /// a run is under way, unless this is `urgent`.
    fn take_over_results(&self, urgent: bool) -> Result<bool, DbError> {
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
            if !urgent && self.is_live() {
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

    /// Deletes the laps from `from` to before `to` (Unix milliseconds) for
    /// good, in small steps. What still waits to be written or taken over
    /// goes into the log first, or it would come back later.
    pub fn delete_laps(&self, from: i64, to: i64) -> Result<LapsDeleted, DbError> {
        self.try_write_laps()?;
        self.take_over_results(true)?;
        let mut deleted = LapsDeleted::default();
        loop {
            let step = self.roster.db().delete_laps(from, to, DELETE_ROWS)?;
            let Some(step) = step else {
                break;
            };
            deleted += step;
            std::thread::sleep(TAKE_OVER_PAUSE);
        }
        tracing::info!(
            "deleted {} laps of {} runs and of free driving, and {} passes from the lap log",
            deleted.laps,
            deleted.runs,
            deleted.passes
        );
        Ok(deleted)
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

/// How long the track counts as being tested after the page for testing it
/// asked for its levels, which it does several times a second.
const TESTED_FOR: Duration = Duration::from_secs(3);

impl App {
    /// Whether free driving goes into the lap log.
    pub fn free_driving_counts(&self) -> Result<bool, DbError> {
        self.roster.db().free_driving_counts()
    }

    pub fn set_free_driving_counts(&self, count: bool) -> Result<(), DbError> {
        self.roster.db().set_free_driving_counts(count)?;
        self.session().count_free_driving(count);
        Ok(())
    }

    /// Reads from the database whether free driving goes into the lap log.
    pub(super) fn load_free_driving(&self) {
        let count = self.free_driving_counts().unwrap_or_else(|error| {
            tracing::error!("cannot read whether free driving counts: {error}");
            true
        });
        self.session().count_free_driving(count);
    }

    /// Someone tests the track's sensors or relays now, so what passes the
    /// sensors is no free driving.
    pub fn track_is_tested(&self) {
        *self.track_tested.lock_or_recover() = Some(Instant::now());
        self.session().testing_wiring(true);
    }

    /// Whether the track was tested a moment ago.
    pub(super) fn is_track_tested(&self) -> bool {
        let tested = *self.track_tested.lock_or_recover();
        tested.is_some_and(|at| at.elapsed() < TESTED_FOR)
    }
}

/// Laps on their way into the lap log.
pub(super) enum LapsWaiting {
    /// Of a run under way.
    Batch(LapBatch),
    /// Driven while nothing was measured.
    Free(FreeLaps),
    /// Of a run thrown away, when the log could not be written.
    Run {
        run: String,
        state: DriveState,
        due: Vec<RaceResult>,
        unsaved: Option<UnsavedLaps>,
    },
    /// Of a heat thrown away, when the log could not be written.
    Heat { run: String, unsaved: UnsavedLaps },
}

impl LapsWaiting {
    fn write(&self, db: &Database) -> Result<(), DbError> {
        match self {
            Self::Batch(batch) => db.log_laps(batch),
            Self::Free(laps) => db.log_free_laps(laps),
            Self::Run {
                run,
                state,
                due,
                unsaved,
            } => db.keep_thrown_away(run, *state, due, unsaved.as_ref().map(UnsavedLaps::parts)),
            Self::Heat { run, unsaved } => {
                db.discard_heat_laps(run, &unsaved.result, &unsaved.laps)
            }
        }
    }
}

/// Whether `results` bring the laps of `batch` again.
pub(crate) fn is_replaced(batch: &LapBatch, results: &[ResultChange]) -> bool {
    let of = batch.head.heat.map(|(number, _)| number - 1);
    results.iter().any(|change| match change {
        ResultChange::Save { run, result, .. }
        | ResultChange::SaveIfMissing { run, result, .. } => {
            batch.run == *run && heat_index(result.heat) == of
        }
        ResultChange::ForgetHeat { run, unsaved } => {
            batch.run == *run && heat_index(unsaved.result.heat) == of
        }
        ResultChange::Forget { run, .. } => batch.run == *run,
        ResultChange::Name { .. } => false,
    })
}
