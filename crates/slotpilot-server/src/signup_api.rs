//! Guests signing themselves up by QR code, under `/api/signup` (the
//! guests' side, without a login) and `/api/signups` (race control's).
//!
//! Race control opens the sign-up desk for some hours; each opening gets
//! a new random key, which the link of the QR code carries, so a link of
//! an earlier opening stops working. A guest reads the form's choices and
//! signs up with that key (`multipart/form-data`: what they entered as
//! JSON, maybe a photo of themselves and one of their new car) and gets a
//! token, by which their phone reads what became of the sign-up. At most
//! [`MAX_PER_HOUR`] sign-ups an hour are taken in all, and
//! [`MAX_PER_CLIENT_PER_HOUR`] from one address, and only
//! [`MAX_SIGNUPS_AT_ONCE`] are taken in at the same time, one per address,
//! each within [`FORM_TIME`]. Photos are checked and
//! stored as drivers' photos are (no SVG from guests). Race control lists
//! the sign-ups and accepts each (a new driver, with a new car if the
//! guest entered one, which becomes the driver's preferred car), merges it
//! with a driver of the same name, or rejects it. The status tells race
//! control whether the desk is open and how many sign-ups wait
//! (`App::refresh_signups`). The Wi-Fi shown beside the link is set by
//! administrators; its QR code is served to whoever has the key. While the
//! desk is open, displays read its key and the Wi-Fi's name without a
//! login to show the codes (`GET /api/signup/codes`).
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/roster.ts`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use axum::Json;
use axum::extract::multipart::MultipartError;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use slotpilot_core::LockExt;
use slotpilot_store::{
    CarId, Decision, DriverId, ImageType, PhotoError, Role, Signup, SignupCar, SignupDesk,
    SignupError, SignupId, SignupInput, SignupInvalid, SignupPhoto, SignupPhotos, SignupState,
    Wifi, unix_seconds,
};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::{Auth, new_token, token_hash};
use crate::openapi::{NeedsLogin, OtherSite};
use crate::qr::qr_svg;
use crate::roster::photo_version;
use crate::roster_api::{photo_error, photo_response};

/// The most sign-ups taken in an hour, from everyone together.
pub const MAX_PER_HOUR: usize = 30;

/// The most sign-ups taken in an hour from one address.
pub const MAX_PER_CLIENT_PER_HOUR: usize = 5;

/// The most sign-ups taken in at the same time, from everyone together;
/// one device sends one at a time. Each holds its photos while it is
/// taken in.
pub const MAX_SIGNUPS_AT_ONCE: usize = 4;

/// How long a sign-up's form may take to arrive.
pub const FORM_TIME: Duration = Duration::from_secs(120);

/// The largest photo a guest may send; phones send theirs scaled down.
pub const MAX_GUEST_PHOTO_BYTES: usize = 10 * 1024 * 1024;

/// The largest part of the form that is not a photo.
const MAX_DATA_BYTES: usize = 16 * 1024;

const HOUR_S: i64 = 3600;

/// When each address signed up in the last hour.
#[derive(Debug, Default)]
pub struct SignupThrottle {
    by_client: HashMap<IpAddr, VecDeque<i64>>,
}

impl SignupThrottle {
    /// Whether `client` may sign up at `now`.
    fn allows(&mut self, client: IpAddr, now: i64) -> bool {
        self.by_client.retain(|_, times| {
            while times.front().is_some_and(|&at| at <= now - HOUR_S) {
                times.pop_front();
            }
            !times.is_empty()
        });
        self.by_client
            .get(&client)
            .is_none_or(|times| times.len() < MAX_PER_CLIENT_PER_HOUR)
    }

    fn note(&mut self, client: IpAddr, now: i64) {
        self.by_client.entry(client).or_default().push_back(now);
    }
}

/// The addresses whose sign-up is being taken in now.
#[derive(Debug, Default)]
pub struct SignupsUnderWay {
    clients: HashSet<IpAddr>,
}

/// A sign-up being taken in; it makes room again when dropped.
struct UnderWay {
    under_way: Arc<Mutex<SignupsUnderWay>>,
    client: IpAddr,
}

impl SignupsUnderWay {
    /// A place for a sign-up from `client`, unless one of theirs is being
    /// taken in already or [`MAX_SIGNUPS_AT_ONCE`] are.
    fn enter(under_way: &Arc<Mutex<SignupsUnderWay>>, client: IpAddr) -> Option<UnderWay> {
        let mut held = under_way.lock_or_recover();
        if held.clients.len() >= MAX_SIGNUPS_AT_ONCE || !held.clients.insert(client) {
            return None;
        }
        Some(UnderWay {
            under_way: under_way.clone(),
            client,
        })
    }
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        self.under_way
            .lock_or_recover()
            .clients
            .remove(&self.client);
    }
}

#[derive(Clone)]
pub struct SignupApiState {
    pub auth: Auth,
    pub app: App,
    pub throttle: Arc<Mutex<SignupThrottle>>,
    pub under_way: Arc<Mutex<SignupsUnderWay>>,
    /// How long a form may take to arrive: [`FORM_TIME`].
    pub form_time: Duration,
}

impl SignupApiState {
    pub fn new(auth: Auth, app: App) -> Self {
        SignupApiState {
            auth,
            app,
            throttle: Arc::default(),
            under_way: Arc::default(),
            form_time: FORM_TIME,
        }
    }
}

pub fn router(state: SignupApiState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<SignupApiState> {
    OpenApiRouter::new()
        .routes(routes!(signups))
        .routes(routes!(open_desk))
        .routes(routes!(close_desk))
        .routes(routes!(set_wifi))
        .routes(routes!(decide))
        .routes(routes!(guest_photo))
        .routes(routes!(car_photo))
        .routes(routes!(form))
        // Room for both photos and what was entered.
        .routes(
            routes!(sign_up).layer(DefaultBodyLimit::max(2 * MAX_GUEST_PHOTO_BYTES + 64 * 1024)),
        )
        .routes(routes!(status))
        .routes(routes!(wifi_qr))
        .routes(routes!(codes))
}

fn now() -> i64 {
    unix_seconds(SystemTime::now())
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

fn signup_error(error: SignupError) -> ApiError {
    ApiError::Code(match error {
        SignupError::Invalid(SignupInvalid::Wifi) => ErrorCode::InvalidWifi,
        SignupError::Invalid(SignupInvalid::Hours) => ErrorCode::InvalidSignupHours,
        SignupError::Invalid(SignupInvalid::UnknownCar) => ErrorCode::UnknownCar,
        SignupError::Invalid(_) => ErrorCode::InvalidSignup,
        SignupError::NotFound => ErrorCode::UnknownSignup,
        SignupError::Decided => ErrorCode::SignupDecided,
        SignupError::UnknownDriver => ErrorCode::UnknownDriver,
        error => return internal(error),
    })
}

/// Runs `work` where it may block, after checking the login has at least
/// `role` (race control or administrator); `None` for the guests' side.
async fn blocking<T: Send + 'static>(
    state: &SignupApiState,
    headers: &HeaderMap,
    role: Option<Role>,
    work: impl FnOnce(&App) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let auth = state.auth.clone();
    let app = state.app.clone();
    let token = credential(headers);
    tokio::task::spawn_blocking(move || {
        if let Some(role) = role {
            auth.require_role(token.as_deref(), role)?;
        }
        work(&app)
    })
    .await
    .unwrap_or_else(|error| Err(internal(error)))
}

fn signup_photos(app: &App) -> SignupPhotos {
    app.roster().photos().signups()
}

/// The sign-up desk as race control sees it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SignupDesk)]
struct DeskDto {
    /// Whether guests may sign up now.
    open: bool,
    /// When it closes by itself, in Unix seconds; `null` while closed.
    #[schema(required = true)]
    closes_at: Option<i64>,
    /// The key the links of this opening carry; `null` while closed.
    #[schema(required = true)]
    key: Option<String>,
    /// For how many hours it opens, as last chosen (4 at first).
    hours: u32,
    /// The Wi-Fi shown beside the link, as administrators set it.
    #[schema(required = true)]
    wifi: Option<Wifi>,
}

fn desk_dto(desk: SignupDesk, now: i64) -> DeskDto {
    let open = desk.is_open(now);
    DeskDto {
        open,
        closes_at: desk.open_until.filter(|_| open),
        key: desk.key.filter(|_| open),
        hours: desk.hours,
        wifi: desk.wifi,
    }
}

/// A sign-up as race control sees it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Signup)]
struct SignupDto {
    id: i64,
    /// When the guest signed up, in Unix seconds.
    created_at: i64,
    /// The name on one line: "First Last".
    name: String,
    first_name: String,
    #[schema(required = true)]
    last_name: Option<String>,
    #[schema(required = true)]
    spoken_name: Option<String>,
    car: SignupCar,
    /// The car's name: a saved car's as it is now, a new one's of maker
    /// and model; `null` without a car.
    #[schema(required = true)]
    car_name: Option<String>,
    /// Where the guest's photo is served, versioned; `null` without one
    /// (or once decided).
    #[schema(required = true)]
    photo: Option<String>,
    /// Where the new car's photo is served, versioned; `null` without one.
    #[schema(required = true)]
    car_photo: Option<String>,
    state: SignupState,
    /// The driver it became, once accepted or merged.
    #[schema(required = true)]
    driver: Option<i64>,
    /// The drivers of the same name (ignoring case and extra spaces), to
    /// merge it with; empty once decided.
    same_name: Vec<i64>,
}

fn signup_dto(app: &App, signup: Signup) -> Result<SignupDto, ApiError> {
    let photos = signup_photos(app);
    let id = signup.id;
    let (car_name, same_name) = {
        let db = app.roster().db();
        let car_name = match &signup.car {
            SignupCar::None => None,
            SignupCar::Saved { id } => db.car(CarId(*id)).map_err(internal)?.map(|car| car.name),
            SignupCar::New { maker, model } => Some(
                [maker.as_deref(), model.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
        };
        let same_name = if signup.state == SignupState::Pending {
            db.drivers_named(&signup.name).map_err(internal)?
        } else {
            Vec::new()
        };
        (car_name, same_name)
    };
    Ok(SignupDto {
        id: id.0,
        created_at: signup.created_at,
        name: signup.name.full(),
        first_name: signup.name.first,
        last_name: signup.name.last,
        spoken_name: signup.spoken_name,
        car: signup.car,
        car_name,
        photo: photo_version(&photos, SignupPhoto::guest(id))
            .map(|v| format!("/api/signups/{}/photo?v={v}", id.0)),
        car_photo: photo_version(&photos, SignupPhoto::car(id))
            .map(|v| format!("/api/signups/{}/car-photo?v={v}", id.0)),
        state: signup.state,
        driver: signup.driver.map(|driver| driver.0),
        same_name: same_name.into_iter().map(|driver| driver.0).collect(),
    })
}

/// The desk and the sign-ups.
#[derive(Debug, Serialize, ToSchema)]
struct SignupOverview {
    desk: DeskDto,
    /// Those waiting and those decided in the last week, oldest first.
    signups: Vec<SignupDto>,
}

/// The sign-up desk and the sign-ups
///
/// Whether guests may sign up, until when and with which key, the Wi-Fi
/// shown beside the link, and every sign-up kept: those waiting and those
/// decided in the last week.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/signups",
    tag = "signups",
    operation_id = "listSignups",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The desk and the sign-ups", body = SignupOverview), NeedsLogin)
)]
async fn signups(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
) -> ApiResult<Json<SignupOverview>> {
    blocking(&state, &headers, Some(Role::RaceControl), |app| {
        let (desk, signups) = {
            let db = app.roster().db();
            (
                db.signup_desk().map_err(internal)?,
                db.signups().map_err(internal)?,
            )
        };
        let signups = signups
            .into_iter()
            .map(|signup| signup_dto(app, signup))
            .collect::<Result<_, _>>()?;
        Ok(Json(SignupOverview {
            desk: desk_dto(desk, now()),
            signups,
        }))
    })
    .await
}

/// How long the desk opens.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = SignupOpening)]
struct OpenBody {
    /// 1 to 72 hours.
    #[schema(minimum = 1, maximum = 72)]
    hours: u32,
}

/// Open the sign-up
///
/// From now for the hours given, with a new key: links and QR codes of an
/// earlier opening stop working. Open already, it gets the new key and
/// time.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/signups/open",
    tag = "signups",
    operation_id = "openSignup",
    extensions(("x-stability" = json!("experimental"))),
    request_body = OpenBody,
    responses(
        (status = OK, description = "The desk, open", body = DeskDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or not 1 \
                                              to 72 hours (`invalid_signup_hours`)"),
        NeedsLogin,
    )
)]
async fn open_desk(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
    body: Result<Json<OpenBody>, JsonRejection>,
) -> ApiResult<Json<DeskDto>> {
    let Json(body) = body?;
    blocking(&state, &headers, Some(Role::RaceControl), move |app| {
        let now = now();
        let desk = app
            .roster()
            .db()
            .open_signup(&new_token(), now, body.hours)
            .map_err(signup_error)?;
        app.refresh_signups();
        Ok(Json(desk_dto(desk, now)))
    })
    .await
}

/// Close the sign-up
///
/// Its key counts no more; sign-ups made stay to be decided.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/signups/close",
    tag = "signups",
    operation_id = "closeSignup",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The desk, closed", body = DeskDto), NeedsLogin)
)]
async fn close_desk(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
) -> ApiResult<Json<DeskDto>> {
    blocking(&state, &headers, Some(Role::RaceControl), |app| {
        let desk = {
            let db = app.roster().db();
            db.close_signup().map_err(internal)?;
            db.signup_desk().map_err(internal)?
        };
        app.refresh_signups();
        Ok(Json(desk_dto(desk, now())))
    })
    .await
}

/// The Wi-Fi to show beside the link.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = SignupWifi)]
struct WifiBody {
    /// `null` for none: only the link's QR code shows.
    #[serde(default)]
    wifi: Option<Wifi>,
}

/// Set the Wi-Fi of the sign-up
///
/// The network guests join to reach the service, shown as a QR code
/// beside the link's.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/signups/wifi",
    tag = "signups",
    operation_id = "setSignupWifi",
    extensions(("x-stability" = json!("experimental"))),
    request_body = WifiBody,
    responses(
        (status = OK, description = "The desk with the Wi-Fi", body = DeskDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a name \
                                              or password out of bounds (`invalid_wifi`)"),
        NeedsLogin,
    )
)]
async fn set_wifi(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
    body: Result<Json<WifiBody>, JsonRejection>,
) -> ApiResult<Json<DeskDto>> {
    let Json(body) = body?;
    blocking(&state, &headers, Some(Role::Admin), move |app| {
        let desk = {
            let db = app.roster().db();
            db.set_signup_wifi(body.wifi.as_ref())
                .map_err(signup_error)?;
            db.signup_desk().map_err(internal)?
        };
        app.refresh_signups();
        Ok(Json(desk_dto(desk, now())))
    })
    .await
}

/// What race control does with a sign-up.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
#[schema(as = SignupDecision)]
enum DecisionBody {
    /// A new driver (and the new car, if the guest entered one).
    Accept,
    /// The driver there is, by id: their name stays; their photo and
    /// spoken name only if they have none.
    Merge {
        driver: i64,
    },
    Reject,
}

/// Decide on a sign-up
///
/// Accept it (a new driver with the guest's photo, and their new car with
/// its photo; the car becomes the driver's preferred one, which lane
/// assignment suggests), merge it with a driver there is, or reject it.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/signups/{id}/decide",
    tag = "signups",
    operation_id = "decideSignup",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The sign-up's id")),
    request_body = DecisionBody,
    responses(
        (status = OK, description = "The sign-up as decided", body = SignupDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such sign-up (`unknown_signup`), or no driver to \
                                            merge with (`unknown_driver`)"),
        (status = CONFLICT, description = "Decided already (`signup_decided`)"),
        NeedsLogin,
    )
)]
async fn decide(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<DecisionBody>, JsonRejection>,
) -> ApiResult<Json<SignupDto>> {
    let Json(body) = body?;
    blocking(&state, &headers, Some(Role::RaceControl), move |app| {
        let decision = match body {
            DecisionBody::Accept => Decision::Accept,
            DecisionBody::Merge { driver } => Decision::Merge(DriverId(driver)),
            DecisionBody::Reject => Decision::Reject,
        };
        let id = SignupId(id);
        let signup = {
            let roster = app.roster();
            let db = roster.db();
            db.decide_signup(
                id,
                decision,
                now(),
                &roster.photos().signups(),
                roster.photos(),
                roster.car_photos(),
            )
            .map_err(signup_error)?;
            db.signup(id)
                .map_err(internal)?
                .ok_or(ApiError::Code(ErrorCode::UnknownSignup))?
        };
        // A new driver or car: lanes and lists show it.
        app.roster_changed();
        app.refresh_signups();
        Ok(Json(signup_dto(app, signup)?))
    })
    .await
}

/// A sign-up's photo
///
/// The guest's photo, until the sign-up is decided.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/signups/{id}/photo",
    tag = "signups",
    operation_id = "getSignupPhoto",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = i64, Path, description = "The sign-up's id"),
        ("v" = Option<String>, Query, description = "The photo's version; ignored"),
    ),
    responses(
        (status = OK, description = "The photo", content(("image/jpeg"), ("image/png"), ("image/webp"))),
        (status = NOT_FOUND, description = "No such sign-up, or no photo (`unknown_signup`)"),
        NeedsLogin,
    )
)]
async fn guest_photo(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    read_photo(&state, &headers, SignupPhoto::guest(SignupId(id))).await
}

/// A sign-up's car photo
///
/// The photo of the guest's new car, until the sign-up is decided.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/signups/{id}/car-photo",
    tag = "signups",
    operation_id = "getSignupCarPhoto",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = i64, Path, description = "The sign-up's id"),
        ("v" = Option<String>, Query, description = "The photo's version; ignored"),
    ),
    responses(
        (status = OK, description = "The photo", content(("image/jpeg"), ("image/png"), ("image/webp"))),
        (status = NOT_FOUND, description = "No such sign-up, or no photo (`unknown_signup`)"),
        NeedsLogin,
    )
)]
async fn car_photo(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    read_photo(&state, &headers, SignupPhoto::car(SignupId(id))).await
}

async fn read_photo(state: &SignupApiState, headers: &HeaderMap, photo: SignupPhoto) -> Response {
    let auth = state.auth.clone();
    let app = state.app.clone();
    let token = credential(headers);
    let allowed = tokio::task::spawn_blocking(move || {
        auth.require_role(token.as_deref(), Role::RaceControl)
            .map(|_| app)
    })
    .await;
    let app = match allowed {
        Ok(Ok(app)) => app,
        Ok(Err(error)) => return ApiError::from(error).into_response(),
        Err(error) => return internal(error).into_response(),
    };
    let read = tokio::task::spawn_blocking(move || signup_photos(&app).read(photo)).await;
    let mut response = photo_response(read, ErrorCode::UnknownSignup);
    // Guests' faces: not for shared caches.
    if response.status() == StatusCode::OK {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, max-age=3600"),
        );
    }
    response
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct KeyQuery {
    /// The key of the link, as the QR code carries it.
    key: String,
}

/// The key of the link, if it is the key of the desk open now.
fn open_with(app: &App, query: Result<Query<KeyQuery>, QueryRejection>) -> Result<i64, ApiError> {
    let now = now();
    let Ok(Query(query)) = query else {
        return Err(ApiError::Code(ErrorCode::SignupClosed));
    };
    let desk = app.roster().db().signup_desk().map_err(internal)?;
    match desk.open_key(now) {
        Some(key) if same_key(key, &query.key) => Ok(desk.open_until.unwrap_or(now)),
        _ => Err(ApiError::Code(ErrorCode::SignupClosed)),
    }
}

/// Whether two keys are equal, taking as long wherever they differ.
fn same_key(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}

/// A car a guest may pick.
#[derive(Debug, Serialize, ToSchema)]
struct SignupCarChoice {
    id: i64,
    name: String,
}

/// What the sign-up form offers.
#[derive(Debug, Serialize, ToSchema)]
struct SignupForm {
    /// When the sign-up closes, in Unix seconds.
    closes_at: i64,
    /// The cars saved, to pick one's own, by name.
    cars: Vec<SignupCarChoice>,
}

/// The sign-up form
///
/// What a guest's sign-up page offers while the sign-up is open with the
/// key of the link: the saved cars by name.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/signup",
    tag = "signups",
    operation_id = "getSignupForm",
    extensions(("x-stability" = json!("experimental"))),
    params(KeyQuery),
    responses(
        (status = OK, description = "What the form offers", body = SignupForm),
        (status = GONE, description = "Closed, or a link of an earlier opening \
                                       (`signup_closed`)"),
    )
)]
async fn form(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
    query: Result<Query<KeyQuery>, QueryRejection>,
) -> ApiResult<Json<SignupForm>> {
    blocking(&state, &headers, None, move |app| {
        let closes_at = open_with(app, query)?;
        let cars = app.roster().db().cars().map_err(internal)?;
        Ok(Json(SignupForm {
            closes_at,
            cars: cars
                .into_iter()
                .map(|car| SignupCarChoice {
                    id: car.id.0,
                    name: car.name,
                })
                .collect(),
        }))
    })
    .await
}

/// A sign-up as `multipart/form-data`.
#[derive(ToSchema)]
#[allow(dead_code)]
struct SignupUpload {
    /// What the guest entered, as JSON.
    data: SignupInput,
    /// A photo of the guest: JPEG, PNG or WebP, at most 10 MiB.
    #[schema(value_type = Option<String>, format = Binary)]
    photo: Option<Vec<u8>>,
    /// A photo of the new car, likewise.
    #[schema(value_type = Option<String>, format = Binary)]
    car_photo: Option<Vec<u8>>,
}

/// What became of a sign-up, as its guest sees it.
#[derive(Debug, Serialize, ToSchema)]
struct GuestSignup {
    /// The name on one line, as entered.
    name: String,
    state: SignupState,
}

/// A sign-up made: the token to ask after it with.
#[derive(Debug, Serialize, ToSchema)]
struct SignedUp {
    /// Known only to the guest's phone: `GET /api/signup/status` takes it.
    token: String,
    signup: GuestSignup,
}

fn bad_form(error: MultipartError) -> ApiError {
    ApiError::Code(if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ErrorCode::PhotoTooLarge
    } else {
        ErrorCode::BadRequest
    })
}

/// Reads a field of at most `max` bytes, else answers `too_large`.
async fn read_field(
    field: &mut axum::extract::multipart::Field<'_>,
    max: usize,
    too_large: ErrorCode,
) -> Result<Vec<u8>, ApiError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(bad_form)? {
        if bytes.len() + chunk.len() > max {
            return Err(ApiError::Code(too_large));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// What a guest entered and their photos, as the form brings them.
async fn read_form(
    form: &mut Multipart,
) -> Result<(SignupInput, Option<Vec<u8>>, Option<Vec<u8>>), ApiError> {
    let mut data = None;
    let mut photo = None;
    let mut car_photo = None;
    while let Some(mut field) = form.next_field().await.map_err(bad_form)? {
        match field.name() {
            Some("data") => {
                let bytes = read_field(&mut field, MAX_DATA_BYTES, ErrorCode::BadRequest).await?;
                let input: SignupInput = serde_json::from_slice(&bytes)
                    .map_err(|_| ApiError::Code(ErrorCode::BadRequest))?;
                data = Some(input);
            }
            Some("photo") => {
                let bytes =
                    read_field(&mut field, MAX_GUEST_PHOTO_BYTES, ErrorCode::PhotoTooLarge).await?;
                photo = guest_image(bytes)?;
            }
            Some("car_photo") => {
                let bytes =
                    read_field(&mut field, MAX_GUEST_PHOTO_BYTES, ErrorCode::PhotoTooLarge).await?;
                car_photo = guest_image(bytes)?;
            }
            _ => return Err(ApiError::Code(ErrorCode::BadRequest)),
        }
    }
    let input = data.ok_or(ApiError::Code(ErrorCode::BadRequest))?;
    Ok((input, photo, car_photo))
}

/// A guest's photo, if it is a raster image (no SVG from guests).
fn guest_image(bytes: Vec<u8>) -> Result<Option<Vec<u8>>, ApiError> {
    if bytes.is_empty() {
        return Ok(None);
    }
    match ImageType::detect(&bytes) {
        Some(ImageType::Jpeg | ImageType::Png | ImageType::Webp) => Ok(Some(bytes)),
        _ => Err(ApiError::Code(ErrorCode::UnsupportedPhoto)),
    }
}

/// Sign up
///
/// A guest signs up while the sign-up is open with the key of the link:
/// what they entered (`data`, JSON) and maybe a photo of themselves and
/// of their new car. At most 30 sign-ups an hour are taken, 5 from one
/// device, and 4 at the same time, one per device; the form must arrive
/// within two minutes. Answers the token by which the guest's phone asks
/// after it.
///
/// Role: none.
#[utoipa::path(
    post,
    path = "/api/signup",
    tag = "signups",
    operation_id = "signUp",
    extensions(("x-stability" = json!("experimental"))),
    params(KeyQuery),
    request_body(content = SignupUpload, content_type = "multipart/form-data"),
    responses(
        (status = CREATED, description = "Signed up, waiting for race control", body = SignedUp),
        (status = BAD_REQUEST, description = "Not the expected form, or it took longer than \
                                              two minutes (`bad_request`), or what was \
                                              entered is not taken (`invalid_signup`)"),
        (status = NOT_FOUND, description = "The car picked is gone (`unknown_car`)"),
        (status = GONE, description = "Closed, or a link of an earlier opening \
                                       (`signup_closed`)"),
        (status = PAYLOAD_TOO_LARGE, description = "A photo over 10 MiB (`photo_too_large`)"),
        (status = UNSUPPORTED_MEDIA_TYPE, description = "A photo that is not JPEG, PNG or WebP \
                                                         (`unsupported_photo`)"),
        (status = TOO_MANY_REQUESTS, description = "Too many sign-ups in the last hour, or \
                                                    at the same time (`too_many_signups`)"),
        OtherSite,
    )
)]
async fn sign_up(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
    ConnectInfo(client): ConnectInfo<SocketAddr>,
    query: Result<Query<KeyQuery>, QueryRejection>,
    mut form: Multipart,
) -> ApiResult<(StatusCode, Json<SignedUp>)> {
    let client = client.ip();
    // Refuse early, before photos are read.
    {
        let throttle = state.throttle.clone();
        blocking(&state, &headers, None, move |app| {
            open_with(app, query)?;
            let now = now();
            let recent = app
                .roster()
                .db()
                .signups_since(now - HOUR_S + 1)
                .map_err(internal)?;
            if recent >= MAX_PER_HOUR || !throttle.lock_or_recover().allows(client, now) {
                return Err(ApiError::Code(ErrorCode::TooManySignups));
            }
            Ok(())
        })
        .await?;
    }
    // Only a few at once, each with its photos, until it is saved.
    let _under_way = SignupsUnderWay::enter(&state.under_way, client)
        .ok_or(ApiError::Code(ErrorCode::TooManySignups))?;
    // A stalled form must not hold its place for ever.
    let (input, photo, car_photo) = tokio::time::timeout(state.form_time, read_form(&mut form))
        .await
        .map_err(|_| {
            tracing::debug!("a sign-up's form stalled");
            ApiError::Code(ErrorCode::BadRequest)
        })??;
    let throttle = state.throttle.clone();
    blocking(&state, &headers, None, move |app| {
        let now = now();
        let token = new_token();
        let signup = {
            let db = app.roster().db();
            if db.signups_since(now - HOUR_S + 1).map_err(internal)? >= MAX_PER_HOUR {
                return Err(ApiError::Code(ErrorCode::TooManySignups));
            }
            let mut throttle = throttle.lock_or_recover();
            if !throttle.allows(client, now) {
                return Err(ApiError::Code(ErrorCode::TooManySignups));
            }
            let signup = db
                .create_signup(&input, &token_hash(&token), now)
                .map_err(signup_error)?;
            throttle.note(client, now);
            signup
        };
        let photos = signup_photos(app);
        let saved = [
            (SignupPhoto::guest(signup.id), photo),
            (SignupPhoto::car(signup.id), car_photo),
        ]
        .into_iter()
        .try_for_each(|(owner, bytes)| match bytes {
            Some(bytes) => photos.save(owner, &bytes).map(|_| ()),
            None => Ok(()),
        });
        if let Err(error) = saved {
            if let Err(error) = app.roster().db().delete_signup(signup.id, &photos) {
                tracing::warn!("cannot forget a sign-up whose photo failed: {error}");
            }
            return Err(match error {
                PhotoError::Svg(_) => ApiError::Code(ErrorCode::UnsupportedPhoto),
                error => photo_error(error),
            });
        }
        tracing::info!("a guest signed up: {}", signup.name.full());
        app.refresh_signups();
        Ok((
            StatusCode::CREATED,
            Json(SignedUp {
                token,
                signup: GuestSignup {
                    name: signup.name.full(),
                    state: signup.state,
                },
            }),
        ))
    })
    .await
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct TokenQuery {
    /// The token the sign-up answered.
    token: String,
}

/// What became of a sign-up
///
/// For the guest's phone, by the token its sign-up answered: waiting,
/// accepted or rejected. Decided sign-ups are kept a week.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/signup/status",
    tag = "signups",
    operation_id = "getSignupStatus",
    extensions(("x-stability" = json!("experimental"))),
    params(TokenQuery),
    responses(
        (status = OK, description = "The sign-up", body = GuestSignup),
        (status = NOT_FOUND, description = "No sign-up with that token (`unknown_signup`)"),
    )
)]
async fn status(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
    query: Result<Query<TokenQuery>, QueryRejection>,
) -> ApiResult<Json<GuestSignup>> {
    blocking(&state, &headers, None, move |app| {
        let Ok(Query(query)) = query else {
            return Err(ApiError::Code(ErrorCode::UnknownSignup));
        };
        let signup = app
            .roster()
            .db()
            .signup_by_token(&token_hash(&query.token))
            .map_err(internal)?
            .ok_or(ApiError::Code(ErrorCode::UnknownSignup))?;
        Ok(Json(GuestSignup {
            name: signup.name.full(),
            state: signup.state,
        }))
    })
    .await
}

/// The Wi-Fi's QR code
///
/// The QR code by which a phone joins the Wi-Fi set for the sign-up, in
/// SVG, while the sign-up is open with the key of the link.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/signup/wifi-qr",
    tag = "signups",
    operation_id = "getSignupWifiQr",
    extensions(("x-stability" = json!("experimental"))),
    params(KeyQuery),
    responses(
        (status = OK, description = "The QR code", content_type = "image/svg+xml", body = String),
        (status = NOT_FOUND, description = "No Wi-Fi is set (`no_wifi`)"),
        (status = GONE, description = "Closed, or a key of an earlier opening \
                                       (`signup_closed`)"),
    )
)]
async fn wifi_qr(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
    query: Result<Query<KeyQuery>, QueryRejection>,
) -> Response {
    let svg = blocking(&state, &headers, None, move |app| {
        open_with(app, query)?;
        let desk = app.roster().db().signup_desk().map_err(internal)?;
        let wifi = desk.wifi.ok_or(ApiError::Code(ErrorCode::NoWifi))?;
        qr_svg(&wifi.qr_text()).ok_or_else(|| internal("the Wi-Fi does not fit a QR code"))
    })
    .await;
    match svg {
        Ok(svg) => (
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("image/svg+xml"),
                ),
                (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            ],
            svg,
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

/// What the QR codes of the guests' sign-up carry while it is open, for
/// displays: as much as the slide show's sign-up slide gives.
#[derive(Debug, Serialize, ToSchema)]
struct SignupCodes {
    /// The key of the opening, for the link (`/signup?key=`) and the
    /// Wi-Fi's QR code (`/api/signup/wifi-qr?key=`).
    key: String,
    /// The Wi-Fi's name; `null` without one, when only the link's code
    /// shows.
    #[schema(required = true)]
    wifi_name: Option<String>,
}

/// The sign-up's QR codes
///
/// What a display needs to show the QR codes of the guests' sign-up while
/// it is open: the key of the opening and the Wi-Fi's name, as the slide
/// show's sign-up slide gives them, but whatever the slide show's
/// settings. Nothing while the sign-up is closed.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/signup/codes",
    tag = "signups",
    operation_id = "getSignupCodes",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "What the codes carry", body = SignupCodes),
        (status = GONE, description = "The sign-up is closed (`signup_closed`)"),
    )
)]
async fn codes(
    State(state): State<SignupApiState>,
    headers: HeaderMap,
) -> ApiResult<Json<SignupCodes>> {
    blocking(&state, &headers, None, move |app| {
        let desk = app.roster().db().signup_desk().map_err(internal)?;
        let key = desk
            .open_key(now())
            .ok_or(ApiError::Code(ErrorCode::SignupClosed))?;
        Ok(Json(SignupCodes {
            key: key.to_owned(),
            wifi_name: desk.wifi.as_ref().map(|wifi| wifi.name.clone()),
        }))
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::body::{Body, Bytes};
    use axum::extract::connect_info::MockConnectInfo;
    use axum::http::{Method, header};
    use serde_json::{Value, json};
    use slotpilot_store::{Database, DriverInput};
    use tempfile::TempDir;

    use super::*;
    use crate::app::tests::app_on;
    use crate::openapi::assert_matches;
    use crate::roster::tests::PNG;
    use crate::test_support::{self, Login};

    struct Fixture {
        service: Router,
        app: App,
        db: Arc<Mutex<Database>>,
        admin: String,
        _folder: TempDir,
    }

    fn fixture() -> Fixture {
        fixture_with(FORM_TIME)
    }

    /// A service that waits `form_time` for a form.
    fn fixture_with(form_time: std::time::Duration) -> Fixture {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        let state = SignupApiState {
            form_time,
            ..SignupApiState::new(auth, app.clone())
        };
        let (service, _) = router(state).split_for_parts();
        Fixture {
            service,
            app,
            db,
            admin,
            _folder: folder,
        }
    }

    fn schema(name: &str) -> Value {
        json!({"$ref": format!("#/components/schemas/{name}")})
    }

    const BOUNDARY: &str = "signup-test-boundary";

    fn form_body(data: &Value, files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"data\"\r\n\
             Content-Type: application/json\r\n\r\n{data}\r\n"
        )
        .into_bytes();
        for (name, bytes) in files {
            body.extend_from_slice(
                format!(
                    "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; \
                     filename=\"x\"\r\nContent-Type: application/octet-stream\r\n\r\n"
                )
                .as_bytes(),
            );
            body.extend_from_slice(bytes);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
        body
    }

    impl Fixture {
        async fn call(
            &self,
            method: Method,
            path: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            test_support::call(
                &self.service,
                method,
                path,
                Login::Cookie(&self.admin),
                body,
            )
            .await
        }

        async fn guest_call(&self, path: &str) -> test_support::Reply {
            let request = test_support::request(Method::GET, path, Login::None)
                .body(Body::empty())
                .unwrap();
            test_support::send(&self.service, request).await
        }

        async fn open(&self) -> String {
            let (status, desk) = self
                .call(Method::POST, "/api/signups/open", Some(json!({"hours": 4})))
                .await;
            assert_eq!(status, StatusCode::OK);
            desk["key"].as_str().unwrap().to_owned()
        }

        async fn sign_up_from(
            &self,
            client: [u8; 4],
            key: &str,
            data: Value,
            files: &[(&str, &[u8])],
        ) -> (StatusCode, Value) {
            let service = self
                .service
                .clone()
                .layer(MockConnectInfo(SocketAddr::from((
                    Ipv4Addr::from(client),
                    1,
                ))));
            let request =
                test_support::request(Method::POST, &format!("/api/signup?key={key}"), Login::None)
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={BOUNDARY}"),
                    )
                    .body(Body::from(form_body(&data, files)))
                    .unwrap();
            let reply = test_support::send(&service, request).await;
            (reply.status, reply.json())
        }

        async fn sign_up(&self, key: &str, data: Value) -> (StatusCode, Value) {
            self.sign_up_from([10, 0, 0, 1], key, data, &[]).await
        }
    }

    fn anna() -> Value {
        json!({
            "first_name": "Anna",
            "last_name": "Berg",
            "spoken_name": "Anni",
            "car": {"kind": "new", "maker": "Maker", "model": "GT"},
        })
    }

    #[tokio::test]
    async fn the_status_tells_when_the_codes_of_the_sign_up_change() {
        let f = fixture();
        let revision = || crate::app::tests::status(&f.app)["signups"]["revision"].clone();
        let closed = revision();
        assert!(closed.is_u64(), "{closed}");
        f.open().await;
        let opened = revision();
        assert_ne!(opened, closed);
        // Opened again: a new key, the old one refused.
        f.open().await;
        let again = revision();
        assert_ne!(again, opened);
        // Nothing changed: the same.
        f.app.refresh_signups();
        assert_eq!(revision(), again);
        // A Wi-Fi set.
        let (status, _) = f
            .call(
                Method::PUT,
                "/api/signups/wifi",
                Some(json!({"wifi": {"name": "Club", "password": "secret12"}})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let wifi = revision();
        assert_ne!(wifi, again);
        let (status, _) = f.call(Method::POST, "/api/signups/close", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_ne!(revision(), wifi);
    }

    #[tokio::test]
    async fn a_guest_signs_up_and_race_control_accepts() {
        let f = fixture();
        let key = f.open().await;
        assert!(
            f.app
                .status_json()
                .contains(r#""signups":{"open":true,"pending":0,"#)
        );

        let reply = f.guest_call(&format!("/api/signup?key={key}")).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_matches(schema("SignupForm"), &reply.json());

        let (status, signed) = f
            .sign_up_from(
                [10, 0, 0, 1],
                &key,
                anna(),
                &[("photo", PNG), ("car_photo", PNG)],
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{signed}");
        assert_matches(schema("SignedUp"), &signed);
        assert_eq!(signed["signup"]["state"], "pending");
        let token = signed["token"].as_str().unwrap().to_owned();
        assert!(f.app.status_json().contains(r#""pending":1"#));

        let (status, overview) = f.call(Method::GET, "/api/signups", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(schema("SignupOverview"), &overview);
        let signup = &overview["signups"][0];
        assert_eq!(signup["name"], "Anna Berg");
        assert_eq!(signup["car_name"], "Maker GT");
        let photo = signup["photo"].as_str().unwrap().to_owned();
        let reply = test_support::send(
            &f.service,
            test_support::request(Method::GET, &photo, Login::Cookie(&f.admin))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        // Not for guests.
        assert_eq!(f.guest_call(&photo).await.status, StatusCode::UNAUTHORIZED);

        let id = signup["id"].as_i64().unwrap();
        let (status, decided) = f
            .call(
                Method::POST,
                &format!("/api/signups/{id}/decide"),
                Some(json!({"action": "accept"})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{decided}");
        assert_matches(schema("Signup"), &decided);
        assert_eq!(decided["state"], "accepted");
        let driver = DriverId(decided["driver"].as_i64().unwrap());
        {
            let db = f.db.lock_or_recover();
            assert_eq!(db.driver(driver).unwrap().unwrap().name.full(), "Anna Berg");
            assert!(db.preferred_cars().unwrap().contains_key(&driver));
        }
        let (status, _) = f
            .call(
                Method::POST,
                &format!("/api/signups/{id}/decide"),
                Some(json!({"action": "reject"})),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);

        let reply = f
            .guest_call(&format!("/api/signup/status?token={token}"))
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_matches(schema("GuestSignup"), &reply.json());
        assert_eq!(reply.json()["state"], "accepted");
        let reply = f.guest_call("/api/signup/status?token=nope").await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert!(f.app.status_json().contains(r#""pending":0"#));
    }

    #[tokio::test]
    async fn a_sign_up_merges_with_a_driver_of_the_same_name() {
        let f = fixture();
        let anna =
            f.db.lock_or_recover()
                .create_driver(&DriverInput::named("anna  BERG", "ANB"))
                .unwrap();
        let key = f.open().await;
        f.sign_up(&key, anna_without_car()).await;
        let (_, overview) = f.call(Method::GET, "/api/signups", None).await;
        let signup = &overview["signups"][0];
        assert_eq!(signup["same_name"], json!([anna.id.0]));
        let id = signup["id"].as_i64().unwrap();
        let (status, decided) = f
            .call(
                Method::POST,
                &format!("/api/signups/{id}/decide"),
                Some(json!({"action": "merge", "driver": anna.id.0})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(decided["driver"], anna.id.0);
        assert_eq!(f.db.lock_or_recover().drivers().unwrap().len(), 1);
    }

    fn anna_without_car() -> Value {
        json!({"first_name": "Anna", "last_name": "Berg", "car": {"kind": "none"}})
    }

    #[tokio::test]
    async fn the_key_of_an_earlier_opening_is_refused() {
        let f = fixture();
        let (status, body) = f.sign_up("none", anna_without_car()).await;
        assert_eq!(
            (status, body),
            (
                StatusCode::GONE,
                test_support::problem_named("signup_closed")
            )
        );
        let old = f.open().await;
        let new = f.open().await;
        assert_ne!(old, new);
        assert_eq!(
            f.sign_up(&old, anna_without_car()).await.0,
            StatusCode::GONE
        );
        let reply = f.guest_call(&format!("/api/signup?key={old}")).await;
        assert_eq!(reply.status, StatusCode::GONE);
        assert_eq!(
            f.sign_up(&new, anna_without_car()).await.0,
            StatusCode::CREATED
        );
        let (status, desk) = f.call(Method::POST, "/api/signups/close", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(desk["open"], false);
        assert_eq!(desk["key"], Value::Null);
        assert_eq!(
            f.sign_up(&new, anna_without_car()).await.0,
            StatusCode::GONE
        );
    }

    #[tokio::test]
    async fn sign_ups_are_limited_per_device_and_in_all() {
        let f = fixture();
        let key = f.open().await;
        for _ in 0..MAX_PER_CLIENT_PER_HOUR {
            let (status, _) = f.sign_up(&key, anna_without_car()).await;
            assert_eq!(status, StatusCode::CREATED);
        }
        let (status, body) = f.sign_up(&key, anna_without_car()).await;
        assert_eq!(
            (status, body),
            (
                StatusCode::TOO_MANY_REQUESTS,
                test_support::problem_named("too_many_signups")
            )
        );
        let (status, _) = f
            .sign_up_from([10, 0, 0, 2], &key, anna_without_car(), &[])
            .await;
        assert_eq!(status, StatusCode::CREATED);
        {
            let db = f.db.lock_or_recover();
            let input: SignupInput = serde_json::from_value(anna_without_car()).unwrap();
            for n in 0..MAX_PER_HOUR {
                db.create_signup(&input, &format!("h{n}"), now()).unwrap();
            }
        }
        let (status, _) = f
            .sign_up_from([10, 0, 0, 3], &key, anna_without_car(), &[])
            .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    }

    /// A sign-up from `client` whose form stops after the start of a photo
    /// and waits; it ends when the sender is dropped. The count says how
    /// often the body was read from.
    fn stalled_sign_up(
        f: &Fixture,
        client: [u8; 4],
        key: &str,
    ) -> (
        tokio::task::JoinHandle<test_support::Reply>,
        tokio::sync::mpsc::Sender<Bytes>,
        Arc<std::sync::atomic::AtomicUsize>,
    ) {
        let (sender, receiver) = tokio::sync::mpsc::channel::<Bytes>(1);
        let read = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = read.clone();
        let start = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"photo\"; \
             filename=\"x\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        );
        let chunks = futures_util::stream::unfold(
            (Some(Bytes::from(start)), receiver),
            move |(first, mut receiver)| {
                let counted = counted.clone();
                async move {
                    counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let chunk = match first {
                        Some(first) => first,
                        None => receiver.recv().await?,
                    };
                    Some((Ok::<_, std::io::Error>(chunk), (None, receiver)))
                }
            },
        );
        let service = f.service.clone().layer(MockConnectInfo(SocketAddr::from((
            Ipv4Addr::from(client),
            1,
        ))));
        let request =
            test_support::request(Method::POST, &format!("/api/signup?key={key}"), Login::None)
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                )
                .body(Body::from_stream(chunks))
                .unwrap();
        let reply = tokio::spawn(async move { test_support::send(&service, request).await });
        (reply, sender, read)
    }

    /// Waits until the body counted by `read` was read from twice: the
    /// sign-up got past its checks and waits for the rest of its form.
    async fn reading(read: &std::sync::atomic::AtomicUsize) {
        while read.load(std::sync::atomic::Ordering::SeqCst) < 2 {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    }

    #[tokio::test]
    async fn sign_ups_taken_in_at_once_are_limited_per_device_and_in_all() {
        let f = fixture();
        let key = f.open().await;
        let (first, first_sender, read) = stalled_sign_up(&f, [10, 0, 0, 1], &key);
        reading(&read).await;
        // The same device again: refused before its body is read.
        let (second, _sender, second_read) = stalled_sign_up(&f, [10, 0, 0, 1], &key);
        let reply = second.await.unwrap();
        test_support::assert_problem(&reply, ErrorCode::TooManySignups);
        assert_eq!(second_read.load(std::sync::atomic::Ordering::SeqCst), 0);
        // Other devices, up to the limit in all.
        let mut others = Vec::new();
        for n in 2..=MAX_SIGNUPS_AT_ONCE {
            let (reply, sender, read) = stalled_sign_up(&f, [10, 0, 0, n as u8], &key);
            reading(&read).await;
            others.push((reply, sender));
        }
        let (more, _sender, more_read) = stalled_sign_up(&f, [10, 0, 1, 1], &key);
        let reply = more.await.unwrap();
        test_support::assert_problem(&reply, ErrorCode::TooManySignups);
        assert_eq!(more_read.load(std::sync::atomic::Ordering::SeqCst), 0);
        // A sign-up that ends, here broken off, makes room again.
        drop(first_sender);
        assert_eq!(first.await.unwrap().status, StatusCode::BAD_REQUEST);
        let (status, body) = f.sign_up(&key, anna_without_car()).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        drop(others);
    }

    #[tokio::test]
    async fn a_sign_up_whose_form_stalls_is_given_up() {
        let f = fixture_with(std::time::Duration::from_millis(100));
        let key = f.open().await;
        let (reply, _sender, _read) = stalled_sign_up(&f, [10, 0, 0, 1], &key);
        let reply = reply.await.unwrap();
        test_support::assert_problem(&reply, ErrorCode::BadRequest);
        // It made room for the next one.
        let (status, _) = f.sign_up(&key, anna_without_car()).await;
        assert_eq!(status, StatusCode::CREATED);
    }

    #[tokio::test]
    async fn what_guests_send_is_checked() {
        let f = fixture();
        let key = f.open().await;
        let long = json!({"first_name": "a".repeat(41), "car": {"kind": "none"}});
        let (status, body) = f.sign_up(&key, long).await;
        assert_eq!(
            (status, body),
            (
                StatusCode::BAD_REQUEST,
                test_support::problem_named("invalid_signup")
            )
        );
        let unknown = json!({"first_name": "Bo", "car": {"kind": "saved", "id": 99}});
        assert_eq!(f.sign_up(&key, unknown).await.0, StatusCode::NOT_FOUND);
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
        let (status, body) = f
            .sign_up_from([10, 0, 0, 9], &key, anna_without_car(), &[("photo", svg)])
            .await;
        assert_eq!(
            (status, body),
            (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                test_support::problem_named("unsupported_photo")
            )
        );
        let broken = b"\x89PNG\r\n\x1a\nbroken";
        let (status, _) = f
            .sign_up_from(
                [10, 0, 0, 9],
                &key,
                anna_without_car(),
                &[("photo", broken)],
            )
            .await;
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        // Nothing was kept of the refused ones.
        assert_eq!(f.db.lock_or_recover().signups().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn the_wifi_is_set_by_administrators_and_served_as_a_qr_code_with_the_key() {
        let f = fixture();
        let (status, desk) = f
            .call(
                Method::PUT,
                "/api/signups/wifi",
                Some(json!({"wifi": {"name": "Club", "password": "secret12"}})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(schema("SignupDesk"), &desk);
        let (status, body) = f
            .call(
                Method::PUT,
                "/api/signups/wifi",
                Some(json!({"wifi": {"name": "Club", "password": "short"}})),
            )
            .await;
        assert_eq!(
            (status, body),
            (
                StatusCode::BAD_REQUEST,
                test_support::problem_named("invalid_wifi")
            )
        );
        assert_eq!(
            f.guest_call("/api/signup/wifi-qr?key=x").await.status,
            StatusCode::GONE
        );
        let key = f.open().await;
        let reply = f
            .guest_call(&format!("/api/signup/wifi-qr?key={key}"))
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert!(String::from_utf8_lossy(&reply.bytes).contains("<svg"));
        f.call(
            Method::PUT,
            "/api/signups/wifi",
            Some(json!({"wifi": null})),
        )
        .await;
        let reply = f
            .guest_call(&format!("/api/signup/wifi-qr?key={key}"))
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn displays_read_the_codes_while_the_sign_up_is_open_whatever_the_slide_show() {
        let f = fixture();
        let closed = || test_support::problem_named("signup_closed");
        let reply = f.guest_call("/api/signup/codes").await;
        assert_eq!((reply.status, reply.json()), (StatusCode::GONE, closed()));
        // The slide show's sign-up slide off does not hide them.
        {
            let mut db = f.db.lock_or_recover();
            let mut settings = slotpilot_store::SlideshowSettings::default();
            for slide in &mut settings.slides {
                slide.on = false;
            }
            db.set_slideshow_settings(&settings).unwrap();
        }
        let key = f.open().await;
        let reply = f.guest_call("/api/signup/codes").await;
        assert_eq!(reply.status, StatusCode::OK);
        let body = reply.json();
        assert_matches(schema("SignupCodes"), &body);
        assert_eq!(body, json!({"key": key, "wifi_name": null}));
        f.call(
            Method::PUT,
            "/api/signups/wifi",
            Some(json!({"wifi": {"name": "Club", "password": "secret12"}})),
        )
        .await;
        // The Wi-Fi's name, never its password.
        let reply = f.guest_call("/api/signup/codes").await;
        assert_eq!(reply.json(), json!({"key": key, "wifi_name": "Club"}));
        f.call(Method::POST, "/api/signups/close", None).await;
        let reply = f.guest_call("/api/signup/codes").await;
        assert_eq!((reply.status, reply.json()), (StatusCode::GONE, closed()));
    }

    #[tokio::test]
    async fn race_control_needs_a_login() {
        let f = fixture();
        let reply = f.guest_call("/api/signups").await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let (status, _) = test_support::call(
            &f.service,
            Method::POST,
            "/api/signups/open",
            Login::None,
            Some(json!({"hours": 4})),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, body) = f
            .call(Method::POST, "/api/signups/open", Some(json!({"hours": 0})))
            .await;
        assert_eq!(
            (status, body),
            (
                StatusCode::BAD_REQUEST,
                test_support::problem_named("invalid_signup_hours")
            )
        );
    }

    #[test]
    fn keys_compare_whole() {
        assert!(same_key("abc", "abc"));
        assert!(!same_key("abc", "abd"));
        assert!(!same_key("abc", "ab"));
    }
}
