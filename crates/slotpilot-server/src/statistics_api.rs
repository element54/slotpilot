//! The HTTP API for the statistics of drivers, cars and saved teams under
//! `/api/statistics`, for everyone: worked out from the saved results
//! (`slotpilot_store::statistics`), filtered by period, track profile and
//! series.
//! What it takes from the results is kept until they change (the store's
//! `results_stamp`) or the threshold of the consistency rating does, so a
//! correction, a penalty or a deleted result shows at once.
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/statistics.ts`).

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::middleware;
use serde::Deserialize;
use slotpilot_core::LockExt;
use slotpilot_store::lap_log::{LAP_ROWS_STEP, LapDrives, SumUp, UsualLaps};
use slotpilot_store::{
    CarId, CarStatistics, Database, DriverId, DriverStatistics, Duel, LocalTime, Period, ResultCar,
    ResultDriver, RunFacts, SavedResult, SeriesId, SharedTracks, StatTeam, StatisticsFilter,
    StatisticsOverview, TeamId, TeamStatistics, car_statistics, driver_statistics, duel, overview,
    run_facts, team_statistics, utc_instant, with_practice,
};
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only};

/// How often the lap log is read again if it changed meanwhile.
const READ_AGAIN: usize = 3;

/// The facts of the saved results, and what they were worked out from.
struct Kept {
    stamp: u64,
    outlier_percent: u32,
    facts: Arc<Vec<RunFacts>>,
}

#[derive(Clone)]
pub struct StatisticsState {
    pub(crate) db: Arc<Mutex<Database>>,
    /// The track profiles, which the results count on.
    tracks: SharedTracks,
    kept: Arc<Mutex<Option<Kept>>>,
    /// Held while the facts are worked out, so requests that come at once
    /// (after a heat, from every display) wait for one to do it.
    working: Arc<Mutex<()>>,
    /// For the tests: how many requests asked for the facts.
    #[cfg(test)]
    asked: Arc<AtomicUsize>,
    /// For the tests: the stamps of the results the facts were worked out
    /// for, in turn.
    #[cfg(test)]
    worked_out: Arc<Mutex<Vec<u64>>>,
}

impl StatisticsState {
    pub fn new(db: Arc<Mutex<Database>>, tracks: SharedTracks) -> Self {
        StatisticsState {
            db,
            tracks,
            kept: Arc::new(Mutex::new(None)),
            working: Arc::new(Mutex::new(())),
            #[cfg(test)]
            asked: Arc::new(AtomicUsize::new(0)),
            #[cfg(test)]
            worked_out: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// The facts of the saved results as they are now: those kept if the
    /// results and the threshold are unchanged since, else worked out
    /// anew and kept. One request works them out while the others wait
    /// for its facts; the database is held only to read the stored rows,
    /// which are read and worked out after it is let go.
    pub(crate) fn facts(&self) -> Result<Arc<Vec<RunFacts>>, ApiError> {
        #[cfg(test)]
        self.asked.fetch_add(1, Ordering::SeqCst);
        {
            let db = self.db.lock_or_recover();
            if let Some(kept) = self.kept_for(&db)? {
                return Ok(kept);
            }
        }
        let _working = self.working.lock_or_recover();
        let (stamp, outlier_percent, rows, practice) = {
            let db = self.db.lock_or_recover();
            // Another request may have worked them out meanwhile.
            if let Some(kept) = self.kept_for(&db)? {
                return Ok(kept);
            }
            let stamp = db.results_stamp();
            let outlier_percent = db.consistency_outlier_percent().map_err(internal)?;
            (
                stamp,
                outlier_percent,
                db.unread_results().map_err(internal)?,
                db.past_practice().map_err(internal)?,
            )
        };
        let results = rows.read();
        // Only for best laps an import brought without a limit of their own.
        let usual = if results.iter().any(SavedResult::needs_usual_laps) {
            let (laps, drives, _) = self.read_laps()?;
            laps.usual(&drives)
        } else {
            UsualLaps::default()
        };
        let runs = run_facts(&results, outlier_percent, &usual, &self.tracks.now());
        let facts = Arc::new(with_practice(runs, practice));
        #[cfg(test)]
        self.worked_out.lock_or_recover().push(stamp);
        *self.kept.lock_or_recover() = Some(Kept {
            stamp,
            outlier_percent,
            facts: facts.clone(),
        });
        Ok(facts)
    }

    /// The lap log, read in steps that let go of the database in between,
    /// and its stamp before. If it changes meanwhile, laps could be missed
    /// or read twice, so it is read again, [`READ_AGAIN`] times at most.
    pub(crate) fn read_laps(&self) -> Result<(SumUp, LapDrives, u64), ApiError> {
        let laps_stamp = || self.db.lock_or_recover().laps_stamp();
        let mut tries = 0;
        loop {
            tries += 1;
            let stamp = laps_stamp();
            let mut sums = SumUp::default();
            loop {
                let rows = (self.db.lock_or_recover()).lap_rows(sums.last(), LAP_ROWS_STEP);
                if !sums.add(rows.map_err(internal)?) {
                    break;
                }
            }
            let drives = self.db.lock_or_recover().lap_drives().map_err(internal)?;
            if laps_stamp() == stamp || tries == READ_AGAIN {
                return Ok((sums, drives, stamp));
            }
        }
    }

    /// The facts kept, if they are those of the results in `db` as they
    /// are now.
    fn kept_for(&self, db: &Database) -> Result<Option<Arc<Vec<RunFacts>>>, ApiError> {
        let stamp = db.results_stamp();
        let outlier_percent = db.consistency_outlier_percent().map_err(internal)?;
        Ok(self
            .kept
            .lock_or_recover()
            .as_ref()
            .filter(|kept| kept.stamp == stamp && kept.outlier_percent == outlier_percent)
            .map(|kept| kept.facts.clone()))
    }
}

pub fn router(state: StatisticsState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<StatisticsState> {
    OpenApiRouter::new()
        .routes(routes!(statistics))
        .routes(routes!(driver))
        .routes(routes!(car))
        .routes(routes!(team))
        .routes(routes!(duel_of))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Which saved results count.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct FilterQuery {
    /// Only runs started in this period, by the calendar of the service's
    /// time zone; not together with `from` or `to`.
    #[serde(default)]
    #[param(inline)]
    period: Option<Period>,
    /// Only runs started at or after this instant, in UTC (RFC 3339 with
    /// `Z`, e.g. `2026-01-01T00:00:00Z`).
    #[serde(default)]
    from: Option<String>,
    /// Only runs started before this instant, in UTC.
    #[serde(default)]
    to: Option<String>,
    /// Only runs on the track of this id: that of a track profile, or as
    /// the overview's `tracks` give it for a track of another
    /// installation, `foreign:` and its UUID or, for results without one,
    /// its name.
    #[serde(default)]
    track: Option<String>,
    /// Only runs with a result assigned to the series of this id (an
    /// unknown series lets nothing through).
    #[serde(default)]
    series: Option<i64>,
}

/// The filter asked for, the series still to be looked up.
pub(crate) struct Filter {
    pub filter: StatisticsFilter,
    /// The period by name the filter has its instants of, if any.
    pub period: Option<Period>,
    /// The time it was asked for, in Unix seconds.
    pub now: i64,
    series: Option<i64>,
}

impl Filter {
    /// The filter with the runs of the series, if one was asked for.
    pub fn resolve(mut self, db: &Database) -> Result<StatisticsFilter, ApiError> {
        if let Some(series) = self.series {
            let runs = db.series_runs(SeriesId(series)).map_err(internal)?;
            self.filter.runs = Some(runs.into_iter().collect());
        }
        Ok(self.filter)
    }
}

impl FilterQuery {
    fn filter(self) -> Result<Filter, ApiError> {
        let instant = |text: Option<String>| match text.filter(|text| !text.is_empty()) {
            None => Ok(None),
            Some(text) => utc_instant(&text)
                .map(Some)
                .ok_or(ApiError::Code(ErrorCode::BadRequest)),
        };
        let (mut from, mut to) = (instant(self.from)?, instant(self.to)?);
        let now = now();
        if let Some(period) = self.period {
            if from.is_some() || to.is_some() {
                return Err(ApiError::Code(ErrorCode::BadRequest));
            }
            let (begins, ends) = period.instants(now, &LocalTime::of_this_computer());
            (from, to) = (Some(begins), ends);
        }
        Ok(Filter {
            filter: StatisticsFilter {
                from,
                to,
                track: self.track.filter(|track| !track.is_empty()),
                runs: None,
            },
            period: self.period,
            now,
            series: self.series,
        })
    }
}

/// The time in Unix seconds.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs() as i64)
}

pub(crate) fn filter_of(
    query: Result<Query<FilterQuery>, QueryRejection>,
) -> Result<Filter, ApiError> {
    let Ok(Query(query)) = query else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    query.filter()
}

fn id_of(path: Result<Path<i64>, PathRejection>) -> Result<i64, ApiError> {
    path.map(|Path(id)| id)
        .map_err(|_| ApiError::Code(ErrorCode::BadRequest))
}

/// Runs `work` with the facts of the saved results and what `look_up`
/// found in the database, where it may block. The database is held only
/// for `look_up` and the series of the filter, not for `work`.
async fn with_facts<K, T: Send + 'static>(
    state: StatisticsState,
    filter: Filter,
    look_up: impl FnOnce(&Database) -> Result<K, ApiError> + Send + 'static,
    work: impl FnOnce(&[RunFacts], &StatisticsFilter, K) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let result = tokio::task::spawn_blocking(move || {
        let facts = state.facts()?;
        let (filter, known) = {
            let db = state.db.lock_or_recover();
            (filter.resolve(&db)?, look_up(&db)?)
        };
        work(&facts, &filter, known)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// Statistics of every driver, car and team
///
/// The key figures of every driver, car and saved team with saved results
/// the filter lets through (races, wins, podiums, disqualifications, laps;
/// the best lap only with a track profile chosen), most wins first, and
/// every track profile with saved results. Races are races, mini races
/// and races in heats as a whole; a race of a single entry is no win; a
/// disqualified entry drove the race without a place, those behind move
/// up; a team's place counts for each of its drivers, apart as well. Laps
/// and best laps come from every kind of run, each lap for the driver who
/// drove it. Best laps of results from a data import that are too short to
/// be real ones are left out: shorter than the shortest lap time chosen with
/// it for the records, else than half the usual one of the track.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/statistics",
    tag = "statistics",
    operation_id = "getStatistics",
    extensions(("x-stability" = json!("experimental"))),
    params(FilterQuery),
    responses(
        (status = OK, description = "The statistics", body = StatisticsOverview),
        (status = BAD_REQUEST, description = "An instant or period that is none (`bad_request`)"),
    )
)]
async fn statistics(
    State(state): State<StatisticsState>,
    query: Result<Query<FilterQuery>, QueryRejection>,
) -> ApiResult<Json<StatisticsOverview>> {
    let filter = filter_of(query)?;
    with_facts(
        state,
        filter,
        |_| Ok(()),
        |facts, filter, ()| Ok(Json(overview(facts, filter))),
    )
    .await
}

/// Statistics of a driver
///
/// The key figures of a driver in the saved results the filter lets
/// through, their best lap on each track profile, the best lap of each run
/// on each lane (for its development), how evenly they lapped in each run
/// driven alone, the cars they drove and the saved teams they drove in. A
/// driver of the roster without results has none of it.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/statistics/drivers/{id}",
    tag = "statistics",
    operation_id = "getDriverStatistics",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The driver's id"), FilterQuery),
    responses(
        (status = OK, description = "The driver's statistics", body = DriverStatistics),
        (status = BAD_REQUEST, description = "An instant or period that is none (`bad_request`)"),
        (status = NOT_FOUND, description = "No driver of that id, in the roster or the \
                                            results (`unknown_driver`)"),
    )
)]
async fn driver(
    State(state): State<StatisticsState>,
    path: Result<Path<i64>, PathRejection>,
    query: Result<Query<FilterQuery>, QueryRejection>,
) -> ApiResult<Json<DriverStatistics>> {
    let id = id_of(path)?;
    let filter = filter_of(query)?;
    let look_up = move |db: &Database| {
        Ok(db
            .driver(DriverId(id))
            .map_err(internal)?
            .map(|driver| ResultDriver {
                id,
                name: driver.name.full(),
                short_name: driver.short_name,
                birth_year: None,
            }))
    };
    with_facts(state, filter, look_up, move |facts, filter, known| {
        driver_statistics(facts, filter, id, known)
            .map(Json)
            .ok_or(ApiError::Code(ErrorCode::UnknownDriver))
    })
    .await
}

/// Statistics of a car
///
/// The key figures of a car in the saved results the filter lets through,
/// its best lap on each track profile, the best lap of each run on each
/// lane, and who drove it.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/statistics/cars/{id}",
    tag = "statistics",
    operation_id = "getCarStatistics",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The car's id"), FilterQuery),
    responses(
        (status = OK, description = "The car's statistics", body = CarStatistics),
        (status = BAD_REQUEST, description = "An instant or period that is none (`bad_request`)"),
        (status = NOT_FOUND, description = "No car of that id, in the roster or the results \
                                            (`unknown_car`)"),
    )
)]
async fn car(
    State(state): State<StatisticsState>,
    path: Result<Path<i64>, PathRejection>,
    query: Result<Query<FilterQuery>, QueryRejection>,
) -> ApiResult<Json<CarStatistics>> {
    let id = id_of(path)?;
    let filter = filter_of(query)?;
    let look_up = move |db: &Database| {
        Ok(db
            .car(CarId(id))
            .map_err(internal)?
            .map(|car| ResultCar { id, name: car.name }))
    };
    with_facts(state, filter, look_up, move |facts, filter, known| {
        car_statistics(facts, filter, id, known)
            .map(Json)
            .ok_or(ApiError::Code(ErrorCode::UnknownCar))
    })
    .await
}

/// Statistics of a saved team
///
/// The key figures of a saved team in the saved results the filter lets
/// through, its best lap on each track profile, the best lap of each run
/// on each lane, and its drivers with their races and laps for it.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/statistics/teams/{id}",
    tag = "statistics",
    operation_id = "getTeamStatistics",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The team's id"), FilterQuery),
    responses(
        (status = OK, description = "The team's statistics", body = TeamStatistics),
        (status = BAD_REQUEST, description = "An instant or period that is none (`bad_request`)"),
        (status = NOT_FOUND, description = "No saved team of that id, in the roster or the \
                                            results (`unknown_team`)"),
    )
)]
async fn team(
    State(state): State<StatisticsState>,
    path: Result<Path<i64>, PathRejection>,
    query: Result<Query<FilterQuery>, QueryRejection>,
) -> ApiResult<Json<TeamStatistics>> {
    let id = id_of(path)?;
    let filter = filter_of(query)?;
    let look_up = move |db: &Database| {
        Ok(db.team(TeamId(id)).map_err(internal)?.map(|team| StatTeam {
            id,
            name: team.name,
            short_name: team.short_name,
        }))
    };
    with_facts(state, filter, look_up, move |facts, filter, known| {
        team_statistics(facts, filter, id, known)
            .map(Json)
            .ok_or(ApiError::Code(ErrorCode::UnknownTeam))
    })
    .await
}

/// Which two drivers to compare, and which saved results count.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct DuelQuery {
    /// The first driver's id.
    first: i64,
    /// The second driver's id.
    second: i64,
    #[serde(default)]
    #[param(inline)]
    period: Option<Period>,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    track: Option<String>,
    #[serde(default)]
    series: Option<i64>,
}

/// Duel record of two drivers
///
/// In how many races both drivers drove (each alone or in a team, but not
/// in the same team) the first came before the second and the other way
/// round, in the saved results the filter (`period`, `from`, `to`, `track`, `series` as
/// for the statistics) lets through. A disqualified driver comes after one placed;
/// equal places decide nothing.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/statistics/duel",
    tag = "statistics",
    operation_id = "getDuel",
    extensions(("x-stability" = json!("experimental"))),
    params(DuelQuery),
    responses(
        (status = OK, description = "The duel record", body = Duel),
        (status = BAD_REQUEST, description = "A driver missing, or an instant that is none \
                                              (`bad_request`)"),
    )
)]
async fn duel_of(
    State(state): State<StatisticsState>,
    query: Result<Query<DuelQuery>, QueryRejection>,
) -> ApiResult<Json<Duel>> {
    let Ok(Query(query)) = query else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    let (first, second) = (query.first, query.second);
    let filter = FilterQuery {
        period: query.period,
        from: query.from,
        to: query.to,
        track: query.track,
        series: query.series,
    }
    .filter()?;
    with_facts(
        state,
        filter,
        |_| Ok(()),
        move |facts, filter, ()| Ok(Json(duel(facts, filter, first, second))),
    )
    .await
}

#[cfg(test)]
pub(crate) mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};
    use slotpilot_store::lap_log::{FreeLap, FreeLaps};
    use slotpilot_store::{
        DriverInput, RESULT_FORMAT, RESULT_VERSION, RaceResult, ResultCar, ResultEntry, ResultKind,
        ResultLength, ResultProfile, ResultTrack,
    };

    use super::*;
    use crate::test_support;

    struct Fixture {
        service: Router,
        db: Arc<Mutex<Database>>,
    }

    fn fixture() -> Fixture {
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        Fixture {
            service: router(StatisticsState::new(db.clone(), SharedTracks::default()))
                .split_for_parts()
                .0,
            db,
        }
    }

    impl Fixture {
        async fn get(&self, path: &str) -> (StatusCode, Value) {
            let request = test_support::request(Method::GET, path, None)
                .body(Body::empty())
                .unwrap();
            let reply = test_support::send(&self.service, request).await;
            let body = serde_json::from_slice(&reply.bytes).unwrap_or(Value::Null);
            (reply.status, body)
        }

        fn save(&self, result: &RaceResult) -> i64 {
            self.db
                .lock()
                .unwrap()
                .save_result("run", result)
                .unwrap()
                .0
        }
    }

    fn entry(position: usize, id: i64, name: &str, laps: &[f64]) -> ResultEntry {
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
            lane: Some(position),
            driver: Some(ResultDriver {
                id,
                name: name.to_owned(),
                short_name: name[..3].to_uppercase(),
                birth_year: None,
            }),
            car: Some(ResultCar {
                id: position as i64 + 2,
                name: format!("GT{}", position + 2),
            }),
            laps: laps.len(),
            time_s: Some(laps.iter().sum()),
            best_lap_s: laps.iter().copied().min_by(f64::total_cmp),
            penalty_s: 0.0,
            finished: true,
            heats: None,
            seed: None,
            lap_times_s: laps.to_vec(),
            timed_laps: Vec::new(),
            laps_off_pace: Vec::new(),
            lap_timing: Vec::new(),
            scale: None,
            pit_stops: Vec::new(),
            disqualified: false,
            named_best_lap_s: None,
            untimed_laps: 0,
            laps_deducted: 0,
            team: None,
            drivers: Vec::new(),
            driver_changes: Vec::new(),
            lap_drivers: Vec::new(),
        }
    }

    /// A race on `Home` of Anna (7) before Ben (8).
    pub(crate) fn race(started_at: &str) -> RaceResult {
        RaceResult {
            gauges: None,
            metre_lap_end: false,
            marks_per_lap: None,
            bracket: None,
            rain: Vec::new(),
            format: RESULT_FORMAT.to_owned(),
            version: RESULT_VERSION,
            kind: ResultKind::Race,
            heat: None,
            started_at: started_at.to_owned(),
            ended_at: started_at.to_owned(),
            track: ResultTrack::named("home", "Home"),
            race_profile: ResultProfile {
                id: "laps".to_owned(),
                name: "Laps".to_owned(),
            },
            mini: false,
            length: Some(ResultLength::Laps { laps: 6 }),
            entries: vec![
                entry(1, 7, "Anna", &[4.5, 4.0, 4.1, 4.0, 4.1, 4.0]),
                entry(2, 8, "Ben", &[4.6, 4.2, 4.3, 4.2, 4.3, 4.2]),
            ],
            events: Vec::new(),
            penalties: Vec::new(),
            corrections: Vec::new(),
            standings_after: Vec::new(),
            ranking: Default::default(),
        }
    }

    #[tokio::test]
    async fn everyone_reads_the_statistics_as_the_results_change() {
        let f = fixture();
        let (status, body) = f.get("/api/statistics").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({"tracks": [], "drivers": [], "cars": [], "teams": []})
        );
        let id = f.save(&race("2026-03-01T18:00:00Z"));
        let (_, body) = f.get("/api/statistics").await;
        assert_eq!(body["drivers"][0]["driver"]["name"], "Anna");
        assert_eq!(body["drivers"][0]["figures"]["wins"], 1);
        assert_eq!(body["cars"][0]["figures"]["laps"], 6);
        assert_eq!(body["tracks"], json!([{"id": "home", "name": "Home"}]));

        // A penalty after the run counts at once.
        let mut changed = race("2026-03-01T18:00:00Z");
        changed.entries.swap(0, 1);
        changed.entries[0].position = 1;
        changed.entries[1].position = 2;
        f.db.lock()
            .unwrap()
            .update_result(slotpilot_store::ResultId(id), &changed)
            .unwrap();
        let (_, body) = f.get("/api/statistics").await;
        assert_eq!(body["drivers"][0]["driver"]["name"], "Ben");

        f.db.lock()
            .unwrap()
            .delete_result(slotpilot_store::ResultId(id))
            .unwrap();
        let (_, body) = f.get("/api/statistics").await;
        assert_eq!(body["drivers"], json!([]));
    }

    #[tokio::test]
    async fn a_new_threshold_for_outliers_rates_consistency_anew() {
        let f = fixture();
        let mut result = race("2026-03-01T18:00:00Z");
        result.entries[0].lap_times_s = vec![4.5, 4.0, 4.1, 4.0, 4.1, 4.0, 5.0];
        f.save(&result);
        let spread = |body: &Value| body["consistency"][0]["spread_s"].clone();
        let (_, body) = f.get("/api/statistics/drivers/7").await;
        assert_eq!(spread(&body), 0.360555);
        f.db.lock()
            .unwrap()
            .set_consistency_outlier_percent(10)
            .unwrap();
        let (_, body) = f.get("/api/statistics/drivers/7").await;
        assert_eq!(spread(&body), 0.04899);
    }

    #[tokio::test]
    async fn the_filter_takes_a_period_and_a_track() {
        let f = fixture();
        f.save(&race("2026-03-01T18:00:00Z"));
        f.save(&race("2026-04-01T18:00:00Z"));
        let wins = |body: &Value| body["drivers"][0]["figures"]["wins"].clone();
        let (_, body) = f
            .get("/api/statistics?from=2026-03-15T00:00:00.000Z&track=home")
            .await;
        assert_eq!(wins(&body), 1);
        assert_eq!(body["drivers"][0]["best_lap_s"], 4.0);
        let (_, body) = f.get("/api/statistics?to=2026-03-15T00:00:00Z").await;
        assert_eq!(wins(&body), 1);
        assert_eq!(body["drivers"][0]["best_lap_s"], Value::Null);
        let (_, body) = f.get("/api/statistics?from=&to=&track=").await;
        assert_eq!(wins(&body), 2);
        let (status, body) = f.get("/api/statistics?from=yesterday").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, test_support::problem_named("bad_request"));
    }

    #[tokio::test]
    async fn the_filter_takes_a_period_by_name() {
        let f = fixture();
        f.save(&race("2010-03-01T18:00:00Z"));
        let last_week = SystemTime::now() - std::time::Duration::from_secs(7 * 86_400);
        f.save(&race(&slotpilot_store::utc_timestamp(last_week)));
        let races = async |query: &str| {
            let (status, body) = f.get(&format!("/api/statistics?{query}")).await;
            assert_eq!(status, StatusCode::OK, "{query}");
            let rows = body["drivers"].as_array().unwrap();
            rows.first()
                .map_or(0, |row| row["figures"]["races"].as_i64().unwrap())
        };
        assert_eq!(races("track=home").await, 2);
        assert_eq!(races("period=last_12_months").await, 1);
        // Last week is in one of two periods next to each other.
        for (this, last) in [("this_month", "last_month"), ("this_year", "last_year")] {
            let this = races(&format!("period={this}&from=&to=")).await;
            let last = races(&format!("period={last}")).await;
            assert_eq!(this + last, 1);
        }
        let (_, body) = f
            .get("/api/statistics/duel?first=7&second=8&period=last_12_months")
            .await;
        assert_eq!(body["races"], 1);
        for wrong in [
            "period=yesterday",
            "period=this_year&from=2026-01-01T00:00:00Z",
            "period=this_year&to=2026-01-01T00:00:00Z",
        ] {
            let (status, body) = f.get(&format!("/api/statistics/drivers/7?{wrong}")).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
            assert_eq!(body, test_support::problem_named("bad_request"));
        }
    }

    #[tokio::test]
    async fn the_filter_takes_a_series() {
        let f = fixture();
        let series = {
            let db = f.db.lock().unwrap();
            let counted = db
                .save_result("first", &race("2026-03-01T18:00:00Z"))
                .unwrap();
            db.save_result("second", &race("2026-04-01T18:00:00Z"))
                .unwrap();
            let series = db
                .create_series(&slotpilot_store::SeriesInput {
                    name: "Cup".to_owned(),
                    scheme: slotpilot_store::PointsScheme::f1(),
                    ..slotpilot_store::SeriesInput::default()
                })
                .unwrap();
            db.assign_result(SeriesId(series.id), None, counted)
                .unwrap();
            series.id
        };
        let wins = |body: &Value| body["drivers"][0]["figures"]["wins"].clone();
        let (_, body) = f.get(&format!("/api/statistics?series={series}")).await;
        assert_eq!(wins(&body), 1);
        let (_, body) = f.get("/api/statistics?series=999").await;
        assert_eq!(body["drivers"], json!([]));
        let (_, body) = f
            .get(&format!(
                "/api/statistics/duel?first=7&second=8&series={series}"
            ))
            .await;
        assert!(body.is_object(), "{body}");
    }

    #[tokio::test]
    async fn drivers_cars_and_teams_have_statistics_of_their_own() {
        let f = fixture();
        f.save(&race("2026-03-01T18:00:00Z"));
        let (status, body) = f.get("/api/statistics/drivers/7").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["driver"]["name"], "Anna");
        assert_eq!(body["best_laps"][0]["time_s"], 4.0);
        assert_eq!(body["best_laps"][0]["kind"], "race");
        assert_eq!(body["best_laps"][0]["name"], Value::Null);
        assert_eq!(body["laps"][0]["lane"], 1);
        assert_eq!(body["consistency"][0]["spread_s"], 0.04899);
        assert_eq!(body["cars"][0]["car"]["name"], "GT3");

        let (_, body) = f.get("/api/statistics/cars/3").await;
        assert_eq!(body["figures"]["races"], 1);
        assert_eq!(body["drivers"][0]["driver"]["name"], "Anna");

        // Named later: the best lap names the run as the results do.
        f.db.lock()
            .unwrap()
            .set_run_name("run", Some("Club race"))
            .unwrap();
        let (_, body) = f.get("/api/statistics/cars/3").await;
        assert_eq!(body["best_laps"][0]["name"], "Club race");

        // Of the roster without results: nothing yet.
        let cleo =
            f.db.lock()
                .unwrap()
                .create_driver(&DriverInput {
                    first_name: "Cleo".to_owned(),
                    short_name: "CLE".to_owned(),
                    ..Default::default()
                })
                .unwrap();
        let (status, body) = f
            .get(&format!("/api/statistics/drivers/{}", cleo.id.0))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["driver"]["name"], "Cleo");
        assert_eq!(body["figures"]["races"], 0);

        for (path, code) in [
            ("/api/statistics/drivers/99", "unknown_driver"),
            ("/api/statistics/cars/99", "unknown_car"),
            ("/api/statistics/teams/99", "unknown_team"),
        ] {
            let (status, body) = f.get(path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
            assert_eq!(body, test_support::problem_named(code), "{path}");
        }
    }

    #[tokio::test]
    async fn reaction_times_count_by_the_filter() {
        let f = fixture();
        f.save(&race("2026-03-01T18:00:00Z"));
        let mut reacted = race("2026-04-01T18:00:00Z");
        reacted.entries[0].reaction_s = Some(0.25);
        f.save(&reacted);
        let mut later = race("2026-05-01T18:00:00Z");
        later.entries[0].reaction_s = Some(0.5);
        f.save(&later);
        let (_, body) = f.get("/api/statistics/drivers/7").await;
        let figures = &body["figures"];
        assert_eq!(figures["best_reaction_s"], 0.25);
        assert_eq!(figures["mean_reaction_s"], 0.375);
        // Only the figures, not what they are worked out from.
        assert_eq!(figures.as_object().unwrap().len(), 10, "{figures}");
        let (_, body) = f
            .get("/api/statistics?from=2026-04-15T00:00:00Z&track=home")
            .await;
        assert_eq!(body["drivers"][0]["figures"]["mean_reaction_s"], 0.5);
        assert_eq!(body["cars"][0]["figures"]["best_reaction_s"], 0.5);
        let (_, body) = f.get("/api/statistics/drivers/8").await;
        assert_eq!(body["figures"]["best_reaction_s"], Value::Null);
        assert_eq!(body["figures"]["mean_reaction_s"], Value::Null);
    }

    #[tokio::test]
    async fn two_drivers_compare_by_their_duel_record() {
        let f = fixture();
        f.save(&race("2026-03-01T18:00:00Z"));
        f.save(&race("2026-04-01T18:00:00Z"));
        let (status, body) = f.get("/api/statistics/duel?first=8&second=7").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({"races": 2, "first_ahead": 0, "second_ahead": 2})
        );
        let (_, body) = f
            .get("/api/statistics/duel?first=8&second=7&from=2026-03-15T00:00:00Z")
            .await;
        assert_eq!(body["races"], 1);
        let (status, _) = f.get("/api/statistics/duel?first=8").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn answers_match_the_specification() {
        let f = fixture();
        f.save(&race("2026-03-01T18:00:00Z"));
        let mut teams = race("2026-03-02T18:00:00Z");
        teams.entries[0].team = Some(slotpilot_store::ResultTeam {
            id: Some(4),
            name: "Red".to_owned(),
            short_name: "RED".to_owned(),
        });
        teams.entries[0].drivers = vec![
            teams.entries[0].driver.clone().unwrap(),
            ResultDriver {
                id: 9,
                name: "Dora".to_owned(),
                short_name: "DOR".to_owned(),
                birth_year: None,
            },
        ];
        teams.entries[0].lap_drivers = vec![7, 7, 7, 9, 9, 9];
        teams.entries[0].reaction_s = Some(0.312);
        f.save(&teams);
        for (path, schema) in [
            ("/api/statistics", "StatisticsOverview"),
            ("/api/statistics/drivers/7", "DriverStatistics"),
            ("/api/statistics/cars/3", "CarStatistics"),
            ("/api/statistics/teams/4", "TeamStatistics"),
            ("/api/statistics/duel?first=7&second=8", "Duel"),
        ] {
            let (status, body) = f.get(path).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            crate::openapi::assert_matches(
                json!({"$ref": format!("#/components/schemas/{schema}")}),
                &body,
            );
        }
    }

    #[tokio::test]
    async fn a_past_best_lap_far_under_the_usual_time_is_left_out() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("slotpilot.db");
        let db = Arc::new(Mutex::new(Database::open(&path).unwrap()));
        let f = Fixture {
            service: router(StatisticsState::new(db.clone(), SharedTracks::default()))
                .split_for_parts()
                .0,
            db,
        };
        let mut result = race("2014-03-01T18:00:00Z");
        for (entry, best) in result.entries.iter_mut().zip([0.3, 2.0]) {
            entry.untimed_laps = entry.laps as i64;
            entry.lap_times_s.clear();
            entry.best_lap_s = Some(best);
        }
        f.save(&result);
        let tables = rusqlite::Connection::open(&path).unwrap();
        (tables.execute("UPDATE results SET import = 1", [])).unwrap();
        let best_laps = async || {
            let (_, body) = f.get("/api/statistics?track=home").await;
            let rows = body["drivers"].as_array().unwrap();
            let bests = rows.iter().map(|row| row["best_lap_s"].clone());
            bests.collect::<Vec<_>>()
        };
        assert_eq!(best_laps().await, [json!(0.3), json!(2.0)]);

        // From 100 laps on it is known that they usually take 4 s.
        let lap = |lap: i64| FreeLap {
            lane: 1,
            ended_ms: 1_800_000_000_000 + lap * 4_000,
            time_ms: 4_000,
            device: None,
        };
        let free = FreeLaps {
            track: ("home".into(), "Home".into()),
            lane_lengths_mm: Vec::new(),
            laps: (0..100).map(lap).collect(),
            passes: Vec::new(),
        };
        f.db.lock().unwrap().log_free_laps(&free).unwrap();
        // They are worked out anew once the results change.
        let mut elsewhere = race("2026-03-01T18:00:00Z");
        elsewhere.track.id = "away".to_owned();
        f.save(&elsewhere);
        assert_eq!(best_laps().await, [Value::Null, json!(2.0)]);
    }

    /// The stamps the facts of `state` were worked out for, checked to
    /// hold none twice.
    fn worked_out(state: &StatisticsState) -> Vec<u64> {
        let stamps = state.worked_out.lock().unwrap().clone();
        assert!(
            stamps.windows(2).all(|pair| pair[0] < pair[1]),
            "worked out twice for one stamp: {stamps:?}"
        );
        stamps
    }

    #[test]
    fn requests_at_once_work_the_facts_out_once() {
        let f = fixture();
        f.save(&race("2026-03-01T18:00:00Z"));
        let state = StatisticsState::new(f.db.clone(), SharedTracks::default());
        // The stamp counts the changes in every database of the process,
        // so the other tests, opening and changing theirs meanwhile, may
        // move it: the facts are then rightly worked out anew, but never
        // twice for one stamp.
        let stamp = f.db.lock().unwrap().results_stamp();
        let facts = std::thread::scope(|scope| {
            // Each waits for the database first, as after a heat when
            // every display asks at once.
            let held = f.db.lock().unwrap();
            let asking: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| state.facts().unwrap()))
                .collect();
            while state.asked.load(Ordering::SeqCst) < asking.len() {
                std::thread::yield_now();
            }
            drop(held);
            asking
                .into_iter()
                .map(|thread| thread.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert!(facts.iter().all(|kept| kept.len() == 1));
        let stamps = worked_out(&state);
        if f.db.lock().unwrap().results_stamp() == stamp {
            assert_eq!(stamps, [stamp]);
            assert!(facts.iter().all(|kept| Arc::ptr_eq(kept, &facts[0])));
        }
        // A change of the results works them out anew, once.
        f.save(&race("2026-04-01T18:00:00Z"));
        let stamp = f.db.lock().unwrap().results_stamp();
        assert_eq!(state.facts().unwrap().len(), 2);
        assert_eq!(state.facts().unwrap().len(), 2);
        let after = worked_out(&state);
        assert!(after.len() > stamps.len());
        if f.db.lock().unwrap().results_stamp() == stamp {
            assert_eq!(after[stamps.len()..], [stamp]);
        }
    }
}
