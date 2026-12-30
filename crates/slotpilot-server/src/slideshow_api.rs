//! The HTTP API of the slide show that race views show while race control
//! is in setup and nothing is under way, under `/api/slideshow`: everyone
//! reads what its slides show (worked out from the saved results whenever
//! asked: the records of a track, the latest races, the tables of the open
//! series, highlights of the statistics, a fun fact, a quiz question) with its settings and own images;
//! race control and administrators change the settings and add and remove
//! the images (JPEG, PNG, WebP or SVG, stored as driver photos are).
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/displays.ts`).

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use axum::response::Response;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slotpilot_store::fun_facts::{FunFact, Quiz, Wanted};
use slotpilot_store::{
    Highlight, MAX_PHOTO_BYTES, MAX_SLIDE_IMAGES, RECENT_RESULTS, RecentResult, RecordLap,
    ResultProfile, Role, SeriesKind, SeriesTable, SlideImageId, SlideImages, SlideKind,
    SlideshowSettings, highlights, period_starts, recent_results, track_records, unix_seconds,
};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{
    ApiError, ApiResult, ErrorCode, credential, large_bodies, login_check, same_origin_only,
};
use crate::app::App;
use crate::auth::Auth;
use crate::fun_facts::FunFactsState;
use crate::openapi::NeedsLogin;
use crate::roster::photo_version;
use crate::roster_api::{photo_body, photo_error, photo_response};
use crate::statistics_api::StatisticsState;

#[derive(Clone)]
pub struct SlideshowState {
    pub auth: Auth,
    pub app: App,
    /// The facts of the saved results, kept as the statistics keep them.
    pub statistics: StatisticsState,
    pub fun_facts: FunFactsState,
}

pub fn router(state: SlideshowState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .layer(login_check(state.auth.clone()))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<SlideshowState> {
    OpenApiRouter::new()
        .routes(routes!(slideshow))
        .routes(routes!(set_settings))
        // Room for the largest image; bigger ones are refused below.
        .routes(large_bodies(
            routes!(add_image),
            Role::RaceControl,
            MAX_PHOTO_BYTES + 1,
        ))
        .routes(routes!(image, delete_image))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` where it may block, after checking the login if
/// `staff_only` (race control and administrators).
async fn with_state<T: Send + 'static>(
    state: &SlideshowState,
    headers: &HeaderMap,
    staff_only: bool,
    work: impl FnOnce(&SlideshowState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        if staff_only {
            state.auth.require(token.as_deref())?;
        }
        work(&state)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// The records of one track for the slide show.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SlideRecords)]
struct RecordsDto {
    /// The track profile as the newest result names it.
    track: ResultProfile,
    /// The track record.
    fastest: RecordLap,
    /// The best lap on each lane, by lane.
    lanes: Vec<RecordLap>,
}

/// An open series with its table, for the slide show.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SlideSeries)]
struct SeriesDto {
    id: i64,
    name: String,
    kind: SeriesKind,
    /// How many rounds are planned, and how many have their race.
    rounds: usize,
    driven: usize,
    table: SeriesTable,
}

/// One of the slide show's own images.
#[derive(Debug, Serialize, ToSchema)]
struct SlideImage {
    id: u32,
    /// Where it is served, with a version so browsers load a new one.
    url: String,
}

/// The guests' sign-up while it is open, for its slide: the key its QR
/// codes carry and the Wi-Fi's name.
#[derive(Debug, Serialize, ToSchema)]
struct SignupSlide {
    /// The key of the opening, for the link (`/signup?key=`) and the
    /// Wi-Fi's QR code (`/api/signup/wifi-qr?key=`).
    key: String,
    /// The Wi-Fi's name; `null` without one, when only the link's code
    /// shows.
    #[schema(required = true)]
    wifi_name: Option<String>,
}

/// A quiz question and how long it shows: a display shows it with its
/// answers for `question_s`, then marks the right one for `answer_s`.
#[derive(Debug, Serialize, ToSchema)]
struct QuizSlide {
    #[serde(flatten)]
    quiz: Quiz,
    /// In seconds. Together with `answer_s` as long as any slide, but
    /// longer where that is too short to read it.
    question_s: u32,
    answer_s: u32,
}

/// What the slide show shows, and how.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Slideshow)]
struct SlideshowDto {
    settings: SlideshowSettings,
    /// The records of the track asked for; `null` without one, without a
    /// lap on it, or with the records' slide off.
    #[schema(required = true)]
    records: Option<RecordsDto>,
    /// The latest races, newest first, at most three; empty with their
    /// slide off.
    results: Vec<RecentResult>,
    /// Every open series with a table, by name; empty with their slide off.
    series: Vec<SeriesDto>,
    /// Who leads the statistics; empty with their slide off.
    highlights: Vec<Highlight>,
    /// The fun fact of this round, the same for all displays: another one
    /// each round, none again until all of the day had their turn. `null`
    /// while none fits or with its slide off.
    #[schema(required = true)]
    fun_fact: Option<FunFact>,
    /// The quiz question of this round, the same for all displays and of
    /// another kind than the fun fact; `null` while none fits or with its
    /// slide off.
    #[schema(required = true)]
    quiz: Option<QuizSlide>,
    /// The own images in the order they were added, also with their slide
    /// off, so race control can manage them.
    images: Vec<SlideImage>,
    /// The guests' sign-up while it is open; `null` while closed or with
    /// its slide off.
    #[schema(required = true)]
    signup: Option<SignupSlide>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct SlideshowQuery {
    /// The id of the track profile whose records the slide shows, as the
    /// snapshot's `track.id` gives the chosen one.
    track: Option<String>,
}

/// Where image `id` is served; `None` without it.
fn image_of(images: &SlideImages, id: SlideImageId) -> Option<SlideImage> {
    photo_version(images, id).map(|version| SlideImage {
        id: id.0,
        url: format!("/api/slideshow/images/{}?v={version}", id.0),
    })
}

fn images_of(app: &App) -> Result<Vec<SlideImage>, ApiError> {
    let images = app.roster().slide_images();
    Ok(images
        .list()
        .map_err(internal)?
        .into_iter()
        .filter_map(|id| image_of(&images, id))
        .collect())
}

/// What the slides show now, for `track`.
fn slideshow_now(state: &SlideshowState, track: Option<&str>) -> Result<SlideshowDto, ApiError> {
    let (settings, results, open_series, signup) = {
        let db = state.app.roster().db();
        let settings = db.slideshow_settings().map_err(internal)?;
        let signup = if settings.shows(SlideKind::Signup) {
            let desk = db.signup_desk().map_err(internal)?;
            let now = unix_seconds(std::time::SystemTime::now());
            desk.open_key(now).map(|key| SignupSlide {
                key: key.to_owned(),
                wifi_name: desk.wifi.as_ref().map(|wifi| wifi.name.clone()),
            })
        } else {
            None
        };
        let wants_results =
            settings.shows(SlideKind::Records) || settings.shows(SlideKind::Results);
        let results = if wants_results {
            let results = db.results().map_err(internal)?;
            state.app.own_tracks().now().placed(results)
        } else {
            Vec::new()
        };
        let open_series = if settings.shows(SlideKind::Series) {
            db.open_series_tables().map_err(internal)?
        } else {
            Vec::new()
        };
        (settings, results, open_series, signup)
    };
    let records = match track.filter(|_| settings.shows(SlideKind::Records)) {
        Some(track) => track_records(&results)
            .into_iter()
            .find(|records| records.track.id == track)
            .map(|records| RecordsDto {
                track: records.track,
                fastest: records.fastest,
                lanes: records.lanes,
            }),
        None => None,
    };
    let recent = if settings.shows(SlideKind::Results) {
        recent_results(&results, RECENT_RESULTS)
    } else {
        Vec::new()
    };
    let mut series: Vec<SeriesDto> = open_series
        .into_iter()
        .filter(|(_, table)| !table.rows.is_empty())
        .map(|(series, table)| SeriesDto {
            id: series.id,
            driven: series
                .rounds
                .iter()
                .filter(|round| round.race.is_some())
                .count(),
            rounds: series.rounds.len(),
            name: series.name,
            kind: series.kind,
            table,
        })
        .collect();
    series.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let highlights = if settings.shows(SlideKind::Statistics) {
        let facts = state.statistics.facts()?;
        let (year, month) = period_starts(unix_seconds(std::time::SystemTime::now()));
        highlights(&facts, &year, &month)
    } else {
        Vec::new()
    };
    let mut show = SlideshowDto {
        settings,
        records,
        results: recent,
        series,
        highlights,
        fun_fact: None,
        quiz: None,
        images: images_of(&state.app)?,
        signup,
    };
    let wanted = Wanted {
        fact: show.settings.shows(SlideKind::FunFacts),
        quiz: show.settings.shows(SlideKind::Quiz),
    };
    if wanted.fact || wanted.quiz {
        let (fact, quiz) = state.fun_facts.turn(|on| hold(&show, on), wanted)?;
        let (question_s, answer_s) = show.settings.quiz_seconds();
        show.fun_fact = fact;
        show.quiz = quiz.map(|quiz| QuizSlide {
            quiz,
            question_s,
            answer_s,
        });
    }
    Ok(show)
}

/// How long a fun fact and a question stay on: a round of the slides of
/// `show` and their own, those `on`, less half a slide, as displays ask
/// again when their round is over and none of them may come too early for
/// the next one.
fn hold(show: &SlideshowDto, on: Wanted) -> Duration {
    let images = if show.settings.shows(SlideKind::Images) {
        show.images.len()
    } else {
        0
    };
    let slides = usize::from(show.records.is_some())
        + usize::from(!show.results.is_empty())
        + show.series.len()
        + usize::from(!show.highlights.is_empty())
        + images
        + usize::from(show.signup.is_some())
        + usize::from(on.fact);
    let slide = Duration::from_secs(show.settings.slide_s.into());
    let (question_s, answer_s) = show.settings.quiz_seconds();
    let quiz = Duration::from_secs((question_s + answer_s).into());
    let round = slide * slides as u32 + if on.quiz { quiz } else { Duration::ZERO };
    round.saturating_sub(slide / 2)
}

/// What the slide show shows
///
/// The settings, the records of the track asked for (the track record and
/// the best lap of each lane), the latest races with their podium and best
/// lap, the table of every open series, highlights of the statistics (most
/// wins and podiums this year, most laps and the most consistent driver
/// this month, by the service's clock), a fun fact, a quiz question, the own images
/// and, while it is open, the key and Wi-Fi of the guests' sign-up. Results imported from
/// another installation count for no records and are no latest races. What
/// a slide turned off would show is left out.
///
/// The fun fact is found in the results and the lap log; its `kind` says
/// what the other values are. Asking again gives the same one until a round
/// of the slides is over. The quiz question is about such a fact too, of
/// another kind: `fact` says what is asked and why the answer is right, and
/// a wrong answer that is a number stands for the number of the fact.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/slideshow",
    tag = "slideshow",
    operation_id = "getSlideshow",
    extensions(("x-stability" = json!("experimental"))),
    params(SlideshowQuery),
    responses(
        (status = OK, description = "What the slides show", body = SlideshowDto),
        (status = BAD_REQUEST, description = "A query that cannot be read (`bad_request`)"),
    )
)]
async fn slideshow(
    State(state): State<SlideshowState>,
    headers: HeaderMap,
    query: Result<Query<SlideshowQuery>, QueryRejection>,
) -> ApiResult<Json<SlideshowDto>> {
    let Query(query) = query.map_err(|_| ApiError::Code(ErrorCode::BadRequest))?;
    let track = query.track.filter(|track| !track.is_empty());
    with_state(&state, &headers, false, move |state| {
        Ok(Json(slideshow_now(state, track.as_deref())?))
    })
    .await
}

/// Change the slide show's settings
///
/// Every kind of slide at most once, in the order shown (a kind left out
/// is added, off, at the end), 3 to 300 seconds per slide and a wait of 0
/// to 3600 seconds. Displays take them up when they next ask what to show.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/slideshow/settings",
    tag = "slideshow",
    operation_id = "setSlideshowSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = SlideshowSettings,
    responses(
        (status = OK, description = "The settings kept", body = SlideshowSettings),
        (status = BAD_REQUEST, description = "A kind of slide twice or a time out of range \
                                              (`invalid_slideshow`), or a body that is none \
                                              (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn set_settings(
    State(state): State<SlideshowState>,
    headers: HeaderMap,
    body: Result<Json<SlideshowSettings>, JsonRejection>,
) -> ApiResult<Json<SlideshowSettings>> {
    let Json(body) = body?;
    with_state(&state, &headers, true, move |state| {
        let settings = body
            .checked()
            .map_err(|_| ApiError::Code(ErrorCode::InvalidSlideshow))?;
        state
            .app
            .roster()
            .db()
            .set_slideshow_settings(&settings)
            .map_err(internal)?;
        Ok(Json(settings))
    })
    .await
}

/// Add an image to the slide show
///
/// The request body is the image: JPEG, PNG, WebP or SVG, up to 25 MiB,
/// stored as a driver's photo is (a raster image upright, without
/// metadata, at most 1024 pixels wide and high; an SVG image with only
/// what draws). It comes after the others. At most 50 images.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/slideshow/images",
    tag = "slideshow",
    operation_id = "addSlideshowImage",
    extensions(("x-stability" = json!("experimental"))),
    request_body(
        description = "The image",
        content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))
    ),
    responses(
        (status = CREATED, description = "The image added", body = SlideImage),
        (status = BAD_REQUEST, description = "No body (`bad_request`)"),
        (status = CONFLICT, description = "There are 50 images already \
                                           (`too_many_slide_images`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 25 MiB (`photo_too_large`)"),
        (status = UNSUPPORTED_MEDIA_TYPE, description = "No JPEG, PNG, WebP or SVG image the \
                                                         service can read \
                                                         (`unsupported_photo`), or an SVG \
                                                         image it cannot make safe \
                                                         (`invalid_svg`)"),
        NeedsLogin,
    )
)]
async fn add_image(
    State(state): State<SlideshowState>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<(StatusCode, Json<SlideImage>)> {
    let body = photo_body(body)?;
    with_state(&state, &headers, true, move |state| {
        let images = state.app.roster().slide_images();
        if images.list().map_err(internal)?.len() >= MAX_SLIDE_IMAGES {
            return Err(ApiError::Code(ErrorCode::TooManySlideImages));
        }
        let id = images.add(&body).map_err(photo_error)?;
        let image = image_of(&images, id).ok_or_else(|| internal("the image added is gone"))?;
        Ok((StatusCode::CREATED, Json(image)))
    })
    .await
}

/// One of the slide show's images
///
/// For everyone, as drivers' photos. The address an image's `url` gives
/// carries a version, so it may be cached.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/slideshow/images/{id}",
    tag = "slideshow",
    operation_id = "getSlideshowImage",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = u32, Path, description = "The image's number"),
        ("v" = Option<String>, Query, description = "The image's version, as its `url` gives \
                                                     it; ignored"),
    ),
    responses(
        (status = OK, description = "The image; an SVG image with a `Content-Security-Policy` \
                                       that keeps it from running or loading anything",
         content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))),
        (status = NOT_FOUND, description = "No such image (`unknown_slide_image`)"),
    )
)]
async fn image(State(state): State<SlideshowState>, Path(id): Path<u32>) -> Response {
    let images = state.app.roster().slide_images();
    let photo = tokio::task::spawn_blocking(move || images.read(SlideImageId(id))).await;
    photo_response(photo, ErrorCode::UnknownSlideImage)
}

/// Remove an image from the slide show
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/slideshow/images/{id}",
    tag = "slideshow",
    operation_id = "deleteSlideshowImage",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = u32, Path, description = "The image's number")),
    responses(
        (status = NO_CONTENT, description = "Removed"),
        (status = NOT_FOUND, description = "No such image (`unknown_slide_image`)"),
        NeedsLogin,
    )
)]
async fn delete_image(
    State(state): State<SlideshowState>,
    headers: HeaderMap,
    Path(id): Path<u32>,
) -> ApiResult<StatusCode> {
    with_state(&state, &headers, true, move |state| {
        let images = state.app.roster().slide_images();
        let id = SlideImageId(id);
        if !images.list().map_err(internal)?.contains(&id) {
            return Err(ApiError::Code(ErrorCode::UnknownSlideImage));
        }
        images.remove(id).map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::body::Body;
    use axum::http::{Method, header};
    use serde_json::{Value, json};
    use slotpilot_core::LockExt;
    use slotpilot_store::{Database, LaneLengths, RaceResult, ResultId, SeriesId, SeriesInput};
    use tempfile::TempDir;

    use super::*;
    use crate::activity_api::ActivityState;
    use crate::app::tests::app_on;
    use crate::openapi::assert_matches;
    use crate::roster::tests::PNG;
    use crate::test_support;

    struct Fixture {
        service: Router,
        db: Arc<Mutex<Database>>,
        token: String,
        _folder: TempDir,
    }

    fn fixture() -> Fixture {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let token = auth.setup("Anna", "anna-password").unwrap().token;
        let statistics = StatisticsState::new(db.clone(), app.own_tracks().clone());
        let activity = ActivityState::new(statistics.clone(), Arc::new(LaneLengths::default));
        let (service, _) = router(SlideshowState {
            auth,
            app,
            statistics,
            fun_facts: FunFactsState::new(activity, Arc::new(|| None)),
        })
        .split_for_parts();
        Fixture {
            service,
            db,
            token,
            _folder: folder,
        }
    }

    impl Fixture {
        async fn send(
            &self,
            method: Method,
            path: &str,
            logged_in: bool,
            body: Body,
            content_type: &str,
        ) -> test_support::Reply {
            let request =
                test_support::request(method, path, logged_in.then_some(self.token.as_str()))
                    .header(header::CONTENT_TYPE, content_type)
                    .body(body)
                    .unwrap();
            test_support::send(&self.service, request).await
        }

        async fn get(&self, path: &str) -> (StatusCode, Value) {
            let reply = self
                .send(Method::GET, path, false, Body::empty(), "text/plain")
                .await;
            (reply.status, reply.json())
        }

        async fn put_settings(&self, logged_in: bool, settings: Value) -> (StatusCode, Value) {
            let reply = self
                .send(
                    Method::PUT,
                    "/api/slideshow/settings",
                    logged_in,
                    Body::from(settings.to_string()),
                    "application/json",
                )
                .await;
            (reply.status, reply.json())
        }

        async fn add_image(&self, logged_in: bool, bytes: &[u8]) -> (StatusCode, Value) {
            let reply = self
                .send(
                    Method::POST,
                    "/api/slideshow/images",
                    logged_in,
                    Body::from(bytes.to_vec()),
                    "image/png",
                )
                .await;
            (reply.status, reply.json())
        }

        async fn delete_image(&self, logged_in: bool, id: u32) -> test_support::Reply {
            let path = format!("/api/slideshow/images/{id}");
            self.send(
                Method::DELETE,
                &path,
                logged_in,
                Body::empty(),
                "text/plain",
            )
            .await
        }

        fn save(&self, started_at: &str, names: &[(i64, &str)]) -> ResultId {
            self.db
                .lock_or_recover()
                .save_result(&format!("run-{started_at}"), &race(started_at, names))
                .unwrap()
        }
    }

    fn schema(name: &str) -> Value {
        json!({"$ref": format!("#/components/schemas/{name}")})
    }

    /// A race on `home` of `names` in that order, eight laps each.
    fn race(started_at: &str, names: &[(i64, &str)]) -> RaceResult {
        let mut result: RaceResult = serde_json::from_value(json!({
            "format": "slotpilot.result",
            "version": 1,
            "kind": "race",
            "heat": null,
            "started_at": started_at,
            "ended_at": started_at,
            "track": {"id": "home", "name": "Home"},
            "race_profile": {"id": "laps", "name": "Laps"},
            "length": {"kind": "laps", "laps": 8},
            "entries": [],
            "events": []
        }))
        .unwrap();
        result.entries = names
            .iter()
            .enumerate()
            .map(|(index, (id, name))| {
                let lap = 4.0 + index as f64 / 10.0;
                serde_json::from_value(json!({
                    "position": index + 1,
                    "lane": index + 1,
                    "driver": {"id": id, "name": name, "short_name": name[..3].to_uppercase()},
                    "car": null,
                    "laps": 8,
                    "time_s": lap * 8.0,
                    "best_lap_s": lap,
                    "penalty_s": 0.0,
                    "finished": true,
                    "heats": null,
                    "lap_times_s": vec![lap; 8]
                }))
                .unwrap()
            })
            .collect();
        result
    }

    #[tokio::test]
    async fn an_image_is_refused_before_its_body_is_read() {
        let f = fixture();
        test_support::assert_refused_unread(
            &f.service,
            Method::POST,
            "/api/slideshow/images",
            test_support::Login::None,
            "image/png",
            ErrorCode::Unauthorized,
        )
        .await;
    }

    #[tokio::test]
    async fn everyone_reads_what_the_slides_show() {
        let f = fixture();
        let (status, body) = f.get("/api/slideshow?track=home").await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(schema("Slideshow"), &body);
        assert_eq!(body["records"], Value::Null);
        assert_eq!(body["results"], json!([]));
        assert_eq!(body["settings"]["slide_s"], 10);
        assert_eq!(body["settings"]["wait_s"], 60);

        let now = slotpilot_store::utc_timestamp(std::time::SystemTime::now());
        let first = f.save(&now, &[(1, "Anna"), (2, "Ben")]);
        f.save(&now, &[(2, "Ben"), (1, "Anna")]);
        f.save(&now, &[(1, "Anna"), (2, "Ben")]);
        {
            let db = f.db.lock_or_recover();
            let series = db
                .create_series(&SeriesInput {
                    name: "Cup".into(),
                    scheme: serde_json::from_value(json!({"points": [10, 8]})).unwrap(),
                    ..SeriesInput::default()
                })
                .unwrap();
            db.assign_result(SeriesId(series.id), None, first).unwrap();
            db.create_series(&SeriesInput {
                name: "Empty".into(),
                scheme: serde_json::from_value(json!({"points": [10, 8]})).unwrap(),
                ..SeriesInput::default()
            })
            .unwrap();
        }

        let (_, body) = f.get("/api/slideshow?track=home").await;
        assert_matches(schema("Slideshow"), &body);
        assert_eq!(body["records"]["fastest"]["time_s"], 4.0);
        assert_eq!(body["records"]["lanes"].as_array().unwrap().len(), 2);
        assert_eq!(body["results"].as_array().unwrap().len(), 3);
        assert_eq!(body["results"][0]["podium"][0]["name"], "Anna");
        assert_eq!(body["results"][1]["podium"][0]["name"], "Ben");
        // Only series with a table.
        assert_eq!(body["series"].as_array().unwrap().len(), 1);
        assert_eq!(body["series"][0]["name"], "Cup");
        assert_eq!(body["series"][0]["driven"], 1);
        assert_eq!(body["series"][0]["table"]["rows"][0]["total"], 10);
        let kinds: Vec<&str> = body["highlights"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["kind"].as_str().unwrap())
            .collect();
        assert_eq!(
            kinds,
            ["most_wins", "most_podiums", "most_laps", "most_consistent"]
        );
        assert_eq!(body["highlights"][0]["driver"]["name"], "Anna");
        assert_eq!(body["highlights"][0]["value"], 2.0);

        // Records of another track, or none asked for.
        let (_, body) = f.get("/api/slideshow?track=other").await;
        assert_eq!(body["records"], Value::Null);
        let (_, body) = f.get("/api/slideshow").await;
        assert_eq!(body["records"], Value::Null);
    }

    #[tokio::test]
    async fn a_fun_fact_shows_unless_its_slide_is_off() {
        let f = fixture();
        let (_, body) = f.get("/api/slideshow").await;
        assert_eq!(body["fun_fact"], Value::Null, "nothing driven yet");
        // On this day two years ago.
        let now = slotpilot_store::utc_timestamp(std::time::SystemTime::now());
        let day = slotpilot_store::LocalTime::of_this_computer()
            .day(unix_seconds(std::time::SystemTime::now()));
        let (year, month, date) = day.civil();
        // 29 February has none; its races are of four years ago.
        let years = if (month, date) == (2, 29) { 4 } else { 2 };
        let then = format!("{}{}", year - years, &now[4..]);
        f.save(&then, &[(1, "Anna"), (2, "Ben")]);
        f.db.lock_or_recover()
            .take_over_results(1_000, |_| false)
            .unwrap();
        let (_, body) = f.get("/api/slideshow?track=home").await;
        assert_matches(schema("Slideshow"), &body);
        assert_eq!(body["fun_fact"]["kind"], "on_this_day");
        assert_eq!(body["fun_fact"]["years"], years);
        assert_eq!(body["fun_fact"]["laps"], 16);
        assert_eq!(body["fun_fact"]["winner"]["name"], "Anna");
        // Another display, meanwhile.
        let (_, again) = f.get("/api/slideshow").await;
        assert_eq!(again["fun_fact"], body["fun_fact"]);

        let off =
            json!({"slides": [{"kind": "fun_facts", "on": false}], "slide_s": 10, "wait_s": 0});
        f.put_settings(true, off).await;
        let (_, body) = f.get("/api/slideshow").await;
        assert_eq!(body["fun_fact"], Value::Null);
    }

    #[test]
    fn a_fun_fact_stays_for_a_round_of_the_slides() {
        let mut show = SlideshowDto {
            settings: SlideshowSettings::default(),
            records: None,
            results: Vec::new(),
            series: Vec::new(),
            highlights: Vec::new(),
            fun_fact: None,
            quiz: None,
            images: Vec::new(),
            signup: None,
        };
        let fact = Wanted {
            fact: true,
            quiz: false,
        };
        let both = Wanted { quiz: true, ..fact };
        assert_eq!(hold(&show, fact), Duration::from_secs(5));
        // With 8 s for the question and 6 s for its answer.
        assert_eq!(hold(&show, both), Duration::from_secs(19));
        let image = |id| SlideImage {
            id,
            url: String::new(),
        };
        show.images = vec![image(1), image(2)];
        show.settings.slide_s = 7;
        assert_eq!(hold(&show, fact), Duration::from_millis(17_500));
        assert_eq!(hold(&show, both), Duration::from_millis(31_500));
        for choice in &mut show.settings.slides {
            choice.on = choice.kind == SlideKind::FunFacts;
        }
        assert_eq!(hold(&show, fact), Duration::from_millis(3_500));
    }

    #[tokio::test]
    async fn a_quiz_question_shows_unless_its_slide_is_off() {
        let f = fixture();
        // Three with 8 laps on each of 13 days, always won by Anna.
        for day in 10..23 {
            let who = [(1, "Anna"), (2, "Ben"), (3, "Cleo")];
            f.save(&format!("2026-11-{day}T18:00:00Z"), &who);
        }
        f.db.lock_or_recover()
            .take_over_results(1_000, |_| false)
            .unwrap();
        let quiz_alone =
            json!({"slides": [{"kind": "quiz", "on": true}], "slide_s": 20, "wait_s": 0});
        f.put_settings(true, quiz_alone).await;
        let (_, body) = f.get("/api/slideshow").await;
        assert_matches(schema("Slideshow"), &body);
        assert_eq!(body["fun_fact"], Value::Null);
        let quiz = &body["quiz"];
        assert_eq!(quiz["fact"]["kind"], "winning_streak");
        assert_eq!(
            (&quiz["question_s"], &quiz["answer_s"]),
            (&json!(12), &json!(8))
        );
        let answers = quiz["answers"].as_array().unwrap();
        assert_eq!(answers.len(), 3);
        let right = quiz["right"].as_u64().unwrap() as usize;
        assert_eq!(answers[right]["driver"]["name"], "Anna");
        let off = json!({"slides": [{"kind": "quiz", "on": false}], "slide_s": 10, "wait_s": 0});
        f.put_settings(true, off).await;
        let (_, body) = f.get("/api/slideshow").await;
        assert_eq!(body["quiz"], Value::Null);
    }

    #[tokio::test]
    async fn the_sign_up_shows_while_it_is_open() {
        let f = fixture();
        let (_, body) = f.get("/api/slideshow").await;
        assert_eq!(body["signup"], Value::Null);
        {
            let db = f.db.lock_or_recover();
            db.set_signup_wifi(Some(&slotpilot_store::Wifi {
                name: "Club".to_owned(),
                password: None,
            }))
            .unwrap();
            let now = unix_seconds(std::time::SystemTime::now());
            db.open_signup("key1", now, 2).unwrap();
        }
        let (_, body) = f.get("/api/slideshow").await;
        assert_matches(schema("Slideshow"), &body);
        assert_eq!(body["signup"], json!({"key": "key1", "wifi_name": "Club"}));
        f.db.lock_or_recover().close_signup().unwrap();
        let (_, body) = f.get("/api/slideshow").await;
        assert_eq!(body["signup"], Value::Null);
    }

    #[tokio::test]
    async fn race_control_sets_the_slides_and_their_times() {
        let f = fixture();
        let settings = json!({
            "slides": [{"kind": "images", "on": true}, {"kind": "results", "on": false}],
            "slide_s": 20,
            "wait_s": 0
        });
        let (status, body) = f.put_settings(false, settings.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body, test_support::problem_named("unauthorized"));
        let (status, body) = f.put_settings(true, settings).await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(schema("SlideshowSettings"), &body);
        assert_eq!(body["slides"].as_array().unwrap().len(), 8);
        assert_eq!(body["slides"][0], json!({"kind": "images", "on": true}));
        assert_eq!(body["slides"][2], json!({"kind": "records", "on": false}));

        // Slides turned off show nothing.
        let now = slotpilot_store::utc_timestamp(std::time::SystemTime::now());
        f.save(&now, &[(1, "Anna"), (2, "Ben")]);
        let (_, body) = f.get("/api/slideshow?track=home").await;
        assert_eq!(body["settings"]["slide_s"], 20);
        assert_eq!(body["results"], json!([]));
        assert_eq!(body["records"], Value::Null);
        assert_eq!(body["highlights"], json!([]));

        for wrong in [
            json!({"slides": [], "slide_s": 2, "wait_s": 60}),
            json!({"slides": [], "slide_s": 10, "wait_s": 3601}),
            json!({"slides": [{"kind": "series", "on": true}, {"kind": "series", "on": false}],
                   "slide_s": 10, "wait_s": 60}),
        ] {
            let (status, body) = f.put_settings(true, wrong).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(body, test_support::problem_named("invalid_slideshow"));
        }
        let (status, body) = f.put_settings(true, json!({"slides": "all"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, test_support::problem_named("bad_request"));
    }

    #[tokio::test]
    async fn race_control_adds_and_removes_images_everyone_sees() {
        let f = fixture();
        let (status, _) = f.add_image(false, PNG).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, image) = f.add_image(true, PNG).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_matches(schema("SlideImage"), &image);
        assert_eq!(image["id"], 1);
        let url = image["url"].as_str().unwrap().to_owned();
        assert!(url.starts_with("/api/slideshow/images/1?v="), "{url}");
        let (_, body) = f.get("/api/slideshow").await;
        assert_eq!(body["images"], json!([image]));

        let reply = f
            .send(Method::GET, &url, false, Body::empty(), "text/plain")
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.headers[header::CONTENT_TYPE], "image/png");
        assert_eq!(reply.bytes, PNG);

        let (status, body) = f.add_image(true, b"GIF89a").await;
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(body, test_support::problem_named("unsupported_photo"));

        assert_eq!(
            f.delete_image(false, 1).await.status,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(f.delete_image(true, 1).await.status, StatusCode::NO_CONTENT);
        let reply = f.delete_image(true, 1).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(
            reply.json(),
            test_support::problem_named("unknown_slide_image")
        );
        let (status, body) = f.get("/api/slideshow/images/1").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, test_support::problem_named("unknown_slide_image"));
        let (_, body) = f.get("/api/slideshow").await;
        assert_eq!(body["images"], json!([]));
    }

    #[tokio::test]
    async fn the_slide_show_has_at_most_fifty_images() {
        let f = fixture();
        for _ in 0..MAX_SLIDE_IMAGES {
            assert_eq!(f.add_image(true, PNG).await.0, StatusCode::CREATED);
        }
        let (status, body) = f.add_image(true, PNG).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body, test_support::problem_named("too_many_slide_images"));
    }
}
