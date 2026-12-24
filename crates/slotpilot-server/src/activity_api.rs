//! The HTTP API for how much went on at the track,
//! `/api/statistics/activity`, for everyone: counted from the lap log and
//! the saved results (`slotpilot_store::activity`), filtered as the
//! statistics are.
//! What is counted is kept and put together anew once the results change,
//! and at most every [`MIN_AGE`] when only the lap log does, as it does
//! every few seconds while cars drive. Only numbers of the lap log come out,
//! never who drove when.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::middleware;
use slotpilot_core::LockExt;
use slotpilot_store::lap_log::{LAP_ROWS_STEP, LapPlace, LapSums, SumUp};
use slotpilot_store::{Activity, ActivityQuery, ActivitySource, LaneLengths, LocalTime, RunFacts};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only};
use crate::statistics_api::{FilterQuery, StatisticsState, filter_of};

/// How old the laps counted may be while only the lap log changes.
const MIN_AGE: Duration = Duration::from_secs(30);
/// How often the lap log is read again if it changed meanwhile.
const READ_AGAIN: usize = 3;

/// What is counted, and what it was put together from.
struct Kept {
    facts: Arc<Vec<RunFacts>>,
    laps_stamp: u64,
    since: Instant,
    source: Arc<ActivitySource>,
}

#[derive(Clone)]
pub struct ActivityState {
    statistics: StatisticsState,
    /// How long the lanes are today.
    lengths: Arc<dyn Fn() -> LaneLengths + Send + Sync>,
    kept: Arc<Mutex<Option<Kept>>>,
    /// Held while it is put together, so requests that come at once wait
    /// for one to do it.
    working: Arc<Mutex<()>>,
    min_age: Duration,
}

impl ActivityState {
    pub fn new(
        statistics: StatisticsState,
        lengths: Arc<dyn Fn() -> LaneLengths + Send + Sync>,
    ) -> Self {
        Self {
            statistics,
            lengths,
            kept: Arc::new(Mutex::new(None)),
            working: Arc::new(Mutex::new(())),
            min_age: MIN_AGE,
        }
    }

    /// How long the lanes are today.
    pub(crate) fn lengths(&self) -> LaneLengths {
        (self.lengths)()
    }

    /// The laps that ended in the minute beginning at `at`, in turn; none
    /// if they cannot be read.
    pub(crate) fn laps_in_minute(&self, at: i64) -> Vec<LapPlace> {
        let laps = self.statistics.db.lock_or_recover().laps_in_minute(at);
        laps.inspect_err(|error| tracing::error!("{error}"))
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn set_min_age(&mut self, min_age: Duration) {
        self.min_age = min_age;
    }

    /// What is counted: that kept, or put together anew.
    pub(crate) fn source(&self) -> Result<Arc<ActivitySource>, ApiError> {
        let facts = self.statistics.facts()?;
        if let Some(source) = self.kept_for(&facts) {
            return Ok(source);
        }
        let _working = self.working.lock_or_recover();
        // Another request may have done it meanwhile.
        if let Some(source) = self.kept_for(&facts) {
            return Ok(source);
        }
        let time = LocalTime::of_this_computer();
        let (laps, laps_stamp) = self.lap_sums(&time)?;
        let source = Arc::new(ActivitySource::new(facts.clone(), laps, &time));
        *self.kept.lock_or_recover() = Some(Kept {
            facts,
            laps_stamp,
            since: Instant::now(),
            source: source.clone(),
        });
        Ok(source)
    }

    fn kept_for(&self, facts: &Arc<Vec<RunFacts>>) -> Option<Arc<ActivitySource>> {
        let laps_stamp = self.laps_stamp();
        let kept = self.kept.lock_or_recover();
        let kept = kept.as_ref()?;
        let laps = kept.laps_stamp == laps_stamp || kept.since.elapsed() < self.min_age;
        (Arc::ptr_eq(&kept.facts, facts) && laps).then(|| kept.source.clone())
    }

    fn laps_stamp(&self) -> u64 {
        self.statistics.db.lock_or_recover().laps_stamp()
    }

    /// The lap log summed up, read in steps that let go of the database in
    /// between, and its stamp before. If it changes meanwhile, laps could be
    /// missed or read twice, so it is read again; if it changes each time,
    /// what was read last goes until [`MIN_AGE`] is over.
    fn lap_sums(&self, time: &LocalTime) -> Result<(LapSums, u64), ApiError> {
        let db = &self.statistics.db;
        let mut tries = 0;
        loop {
            tries += 1;
            let stamp = self.laps_stamp();
            let mut sums = SumUp::default();
            loop {
                let rows = db.lock_or_recover().lap_rows(sums.last(), LAP_ROWS_STEP);
                if !sums.add(rows.map_err(internal)?) {
                    break;
                }
            }
            let drives = db.lock_or_recover().lap_drives().map_err(internal)?;
            if self.laps_stamp() == stamp || tries == READ_AGAIN {
                return Ok((sums.finish(drives, time), stamp));
            }
        }
    }
}

pub fn router(state: ActivityState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<ActivityState> {
    OpenApiRouter::new().routes(routes!(activity))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// How much went on at the track
///
/// Laps, races, race days, drivers and the way driven in the period, the
/// same for the period before, the laps by month or year, the ten drivers
/// with the most laps, the most race days and the longest winning streaks,
/// and the most the track has seen.
///
/// The laps of the track are all in the lap log, by when they ended (to the
/// minute): also those of runs thrown away and those driven without a run,
/// but of a series only those of its runs. A driver has the laps the results
/// count, practice and qualifying included, by when the run began, as in
/// the statistics. A race day is a day with a race or a heat, by the
/// service's time zone. A streak goes over the races of more than one
/// starter a driver took part in. Results imported from another
/// installation and runs on the simulator are left out. While cars drive,
/// laps may be up to 30 seconds late.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/statistics/activity",
    tag = "statistics",
    operation_id = "getActivity",
    extensions(("x-stability" = json!("experimental"))),
    params(FilterQuery),
    responses(
        (status = OK, description = "The activity", body = Activity),
        (status = BAD_REQUEST, description = "An instant or period that is none (`bad_request`)"),
    )
)]
async fn activity(
    State(state): State<ActivityState>,
    query: Result<Query<FilterQuery>, QueryRejection>,
) -> ApiResult<Json<Activity>> {
    let filter = filter_of(query)?;
    let result = tokio::task::spawn_blocking(move || {
        let source = state.source()?;
        let (period, now) = (filter.period, filter.now);
        let filter = filter.resolve(&state.statistics.db.lock_or_recover())?;
        let query = ActivityQuery {
            filter,
            period,
            now,
        };
        let time = LocalTime::of_this_computer();
        Ok(Json(source.activity(&query, &state.lengths(), &time)))
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

#[cfg(test)]
mod tests;
