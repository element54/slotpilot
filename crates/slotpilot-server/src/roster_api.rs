//! The JSON HTTP API for drivers, teams, cars, driver photos and car images
//! under `/api/drivers`, `/api/teams` and `/api/cars`, for race control and
//! administrators,
//! and their export and import, each kind on its own (a `slotpilot.drivers`
//! or `slotpilot.cars` file with photos, or a CSV without photos).
//! Photos and images are served to everyone, since race views show them without a
//! login. `ui/src/lib/api.ts` mirrors it. After every change, the browsers
//! get a new snapshot, so lanes show the new names at once.

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use slotpilot_store::{
    Car, CarId, CarInput, CarsFile, Driver, DriverId, DriverInput, DriversFile, ImageType,
    ImportCounts, ImportError, Invalid, MAX_PHOTO_BYTES, Photo, PhotoError, RecordError, Replace,
    RosterFileError, Team, TeamId, TeamInput, utc_timestamp,
};

use utoipa::ToSchema;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::openapi::{CarsFormat, DriversFormat, NeedsLogin};

/// What the handlers need: the login check and the service state.
#[derive(Clone)]
pub struct RosterState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: RosterState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<RosterState> {
    OpenApiRouter::new()
        .routes(routes!(drivers, create_driver))
        .routes(routes!(update_driver, delete_driver))
        // Room for the largest photo; bigger ones are refused below.
        .routes(
            routes!(photo, upload_photo, delete_photo)
                .layer(DefaultBodyLimit::max(MAX_PHOTO_BYTES + 1)),
        )
        .routes(routes!(teams, create_team))
        .routes(routes!(update_team, delete_team))
        .routes(routes!(cars, create_car))
        .routes(routes!(update_car, delete_car))
        .routes(
            routes!(car_photo, upload_car_photo, delete_car_photo)
                .layer(DefaultBodyLimit::max(MAX_PHOTO_BYTES + 1)),
        )
        .routes(routes!(export_drivers_json))
        .routes(routes!(export_drivers_csv))
        // Room for many drivers with photos, Base64-encoded.
        .routes(routes!(import_drivers).layer(DefaultBodyLimit::max(MAX_ROSTER_BYTES)))
        .routes(routes!(export_cars_json))
        .routes(routes!(export_cars_csv))
        .routes(routes!(import_cars).layer(DefaultBodyLimit::max(MAX_ROSTER_BYTES)))
}

/// The largest roster file accepted for an import.
const MAX_ROSTER_BYTES: usize = 200 * 1024 * 1024;

/// A driver as the management pages see them.
/// A driver.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Driver)]
struct DriverDto {
    id: i64,
    /// The name on one line: "First Last".
    name: String,
    first_name: String,
    #[schema(required = true)]
    last_name: Option<String>,
    /// Three characters, e.g. for the timing tower.
    short_name: String,
    /// What announcements call the driver, if not by the first name.
    #[schema(required = true)]
    spoken_name: Option<String>,
    /// Where the photo is served, versioned; `None` without a photo.
    #[schema(required = true)]
    photo: Option<String>,
}

/// A car.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Car)]
struct CarDto {
    id: i64,
    name: String,
    #[schema(required = true)]
    maker: Option<String>,
    #[schema(required = true)]
    model: Option<String>,
    /// The denominator of 1:n.
    #[schema(required = true)]
    scale: Option<u32>,
    #[schema(required = true)]
    class: Option<String>,
    /// Where the car's image is served, versioned; `None` without one.
    #[schema(required = true)]
    photo: Option<String>,
}

/// A team to create, or a team's new fields.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TeamInput)]
struct TeamBody {
    /// Not empty; trimmed.
    name: String,
    /// Exactly 3 characters, without spaces; saved in capitals.
    short_name: String,
    /// How announcements say the name, if not as written.
    #[serde(default)]
    spoken_name: Option<String>,
    /// The drivers' ids, in the order they usually drive; each once.
    #[serde(default)]
    members: Vec<i64>,
}

/// A team.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Team)]
struct TeamDto {
    id: i64,
    name: String,
    /// Three characters, e.g. for the timing tower.
    short_name: String,
    /// How announcements say the name, if not as written.
    #[schema(required = true)]
    spoken_name: Option<String>,
    /// The drivers' ids, in the order they usually drive.
    members: Vec<i64>,
}

impl From<TeamBody> for TeamInput {
    fn from(body: TeamBody) -> Self {
        TeamInput {
            name: body.name,
            short_name: body.short_name,
            spoken_name: body.spoken_name,
            members: body.members.into_iter().map(DriverId).collect(),
        }
    }
}

impl From<Team> for TeamDto {
    fn from(team: Team) -> Self {
        TeamDto {
            id: team.id.0,
            name: team.name,
            short_name: team.short_name,
            spoken_name: team.spoken_name,
            members: team.members.into_iter().map(|id| id.0).collect(),
        }
    }
}

/// Why a change to a driver, car or photo failed, as the browser sees it.
fn record_error(error: RecordError, unknown: ErrorCode) -> ApiError {
    let code = match error {
        RecordError::NotFound => unknown,
        RecordError::Invalid(invalid) => match invalid {
            Invalid::EmptyName => ErrorCode::EmptyName,
            Invalid::NameTooLong => ErrorCode::NameTooLong,
            Invalid::ShortName => ErrorCode::InvalidShortName,
            Invalid::Scale => ErrorCode::InvalidScale,
            Invalid::UnknownDriver(_) => ErrorCode::UnknownDriver,
            Invalid::UnknownCar(_) => ErrorCode::UnknownCar,
            Invalid::UnknownTeam(_) => ErrorCode::UnknownTeam,
            Invalid::DriverTwice(_) => ErrorCode::DriverTwice,
            Invalid::Lane(_) | Invalid::PresetSettings => ErrorCode::BadRequest,
        },
        error => internal(error),
    };
    ApiError::Code(code)
}

fn internal(error: impl std::fmt::Display) -> ErrorCode {
    tracing::error!("{error}");
    ErrorCode::Internal
}

/// Whether a request changes drivers, cars or photos.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Read,
    Change,
}

/// Runs `work` where it may block (database, files), after checking the
/// login: race control and administrators may manage drivers and cars.
async fn staff<T: Send + 'static>(
    state: &RosterState,
    headers: &HeaderMap,
    access: Access,
    work: impl FnOnce(&App) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let auth = state.auth.clone();
    let app = state.app.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require(token.as_deref())?;
        let result = work(&app)?;
        if access == Access::Change {
            // Lanes show names, cars and photos: every browser sees the change.
            app.refresh_lanes();
        }
        Ok(result)
    })
    .await;
    result.unwrap_or_else(|error| Err(ApiError::Code(internal(error))))
}

fn driver_dto(app: &App, driver: &Driver) -> DriverDto {
    let shown = app.roster().driver_ref(driver);
    DriverDto {
        id: shown.id,
        name: shown.name,
        first_name: shown.first_name,
        last_name: shown.last_name,
        short_name: shown.short_name,
        spoken_name: driver.spoken_name.clone(),
        photo: shown.photo,
    }
}

fn car_dto(app: &App, car: Car) -> CarDto {
    CarDto {
        photo: app.roster().car_photo(car.id),
        id: car.id.0,
        name: car.name,
        maker: car.maker,
        model: car.model,
        scale: car.scale,
        class: car.class,
    }
}

fn find_car(app: &App, id: CarId) -> Result<Car, ApiError> {
    app.roster()
        .db()
        .car(id)
        .map_err(|error| ApiError::Code(internal(error)))?
        .ok_or(ApiError::Code(ErrorCode::UnknownCar))
}

fn find_driver(app: &App, id: DriverId) -> Result<Driver, ApiError> {
    app.roster()
        .db()
        .driver(id)
        .map_err(|error| ApiError::Code(internal(error)))?
        .ok_or(ApiError::Code(ErrorCode::UnknownDriver))
}

/// List drivers
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/drivers",
    tag = "drivers",
    operation_id = "listDrivers",
    extensions(("x-stability" = json!("stable"))),
    responses((status = OK, description = "Every driver", body = Vec<DriverDto>), NeedsLogin)
)]
async fn drivers(
    State(state): State<RosterState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<DriverDto>>> {
    staff(&state, &headers, Access::Read, |app| {
        let drivers = app
            .roster()
            .db()
            .drivers()
            .map_err(|error| ApiError::Code(internal(error)))?;
        Ok(Json(drivers.iter().map(|d| driver_dto(app, d)).collect()))
    })
    .await
}

/// Create a driver
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/drivers",
    tag = "drivers",
    operation_id = "createDriver",
    extensions(("x-stability" = json!("stable"))),
    request_body = DriverInput,
    responses(
        (status = CREATED, description = "The new driver", body = DriverDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`) or a short name not of 3 \
                                              characters (`invalid_short_name`)"),
        NeedsLogin,
    )
)]
async fn create_driver(
    State(state): State<RosterState>,
    headers: HeaderMap,
    body: Result<Json<DriverInput>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<DriverDto>)> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let driver = app
            .roster()
            .db()
            .create_driver(&body)
            .map_err(|e| record_error(e, ErrorCode::UnknownDriver))?;
        Ok((StatusCode::CREATED, Json(driver_dto(app, &driver))))
    })
    .await
}

/// Change a driver
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/drivers/{id}",
    tag = "drivers",
    operation_id = "updateDriver",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The driver's id")),
    request_body = DriverInput,
    responses(
        (status = OK, description = "The driver as changed", body = DriverDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`) or a short name not of 3 \
                                              characters (`invalid_short_name`)"),
        (status = NOT_FOUND, description = "No such driver (`unknown_driver`)"),
        NeedsLogin,
    )
)]
async fn update_driver(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<DriverInput>, JsonRejection>,
) -> ApiResult<Json<DriverDto>> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let driver = app
            .roster()
            .db()
            .update_driver(DriverId(id), &body)
            .map_err(|e| record_error(e, ErrorCode::UnknownDriver))?;
        Ok(Json(driver_dto(app, &driver)))
    })
    .await
}

/// Delete a driver
///
/// With their photo; they leave their teams and lanes.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/drivers/{id}",
    tag = "drivers",
    operation_id = "deleteDriver",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The driver's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such driver (`unknown_driver`)"),
        NeedsLogin,
    )
)]
async fn delete_driver(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    staff(&state, &headers, Access::Change, move |app| {
        let roster = app.roster();
        roster
            .db()
            .delete_driver(DriverId(id), roster.photos())
            .map_err(|e| record_error(e, ErrorCode::UnknownDriver))?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// A driver's photo
///
/// For everyone: race views show it without a login. The address the
/// driver's `photo` gives carries a version, so it may be cached.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/drivers/{id}/photo",
    tag = "drivers",
    operation_id = "getDriverPhoto",
    extensions(("x-stability" = json!("stable"))),
    params(
        ("id" = i64, Path, description = "The driver's id"),
        ("v" = Option<String>, Query, description = "The photo's version, as the driver's \
                                                     `photo` gives it; ignored"),
    ),
    responses(
        (status = OK, description = "The photo; an SVG image with a `Content-Security-Policy` \
                                       that keeps it from running or loading anything",
         content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))),
        (status = NOT_FOUND, description = "No such driver, or no photo (`unknown_driver`)"),
    )
)]
async fn photo(State(state): State<RosterState>, Path(id): Path<i64>) -> Response {
    let app = state.app.clone();
    let photo = tokio::task::spawn_blocking(move || app.roster().photos().read(DriverId(id))).await;
    photo_response(photo, ErrorCode::UnknownDriver)
}

/// The policy an SVG photo is served with: it may draw and style itself,
/// nothing else (no scripts, nothing loaded), also when opened on its own.
const SVG_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox";

/// A photo read (on a blocking thread) as the answer: the image with its
/// type, cacheable since its address carries a version; an SVG image
/// with a policy that keeps it from running or loading anything.
pub(crate) fn photo_response(
    photo: Result<std::io::Result<Option<Photo>>, tokio::task::JoinError>,
    unknown: ErrorCode,
) -> Response {
    match photo {
        Ok(Ok(Some(photo))) => {
            let mut response = (
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static(photo.image_type.content_type()),
                    ),
                    // The address carries a version, so a new photo gets a new one.
                    (
                        header::CACHE_CONTROL,
                        HeaderValue::from_static("public, max-age=86400"),
                    ),
                    (
                        header::X_CONTENT_TYPE_OPTIONS,
                        HeaderValue::from_static("nosniff"),
                    ),
                ],
                photo.bytes,
            )
                .into_response();
            if photo.image_type == ImageType::Svg {
                response.headers_mut().insert(
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static(SVG_POLICY),
                );
            }
            response
        }
        Ok(Ok(None)) => ApiError::Code(unknown).into_response(),
        Ok(Err(error)) => ApiError::Code(internal(error)).into_response(),
        Err(error) => ApiError::Code(internal(error)).into_response(),
    }
}

/// The body of a photo upload, or why it was refused.
pub(crate) fn photo_body(body: Result<Bytes, BytesRejection>) -> Result<Bytes, ApiError> {
    body.map_err(|rejection| {
        ApiError::Code(if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ErrorCode::PhotoTooLarge
        } else {
            ErrorCode::BadRequest
        })
    })
}

/// Why a photo was not saved, as the browser sees it.
pub(crate) fn photo_error(error: PhotoError) -> ApiError {
    ApiError::Code(match error {
        PhotoError::UnsupportedType | PhotoError::Unreadable => ErrorCode::UnsupportedPhoto,
        PhotoError::Svg(_) => ErrorCode::InvalidSvg,
        PhotoError::TooLarge => ErrorCode::PhotoTooLarge,
        error => internal(error),
    })
}

/// Replace a driver's photo
///
/// The request body is the image: JPEG, PNG, WebP or SVG, up to 25 MiB.
/// The service stores a raster image upright, without metadata, at most
/// 1024 pixels wide and high, and an SVG image with only what draws (no
/// scripts, event attributes, foreign objects or references outside the
/// image).
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/drivers/{id}/photo",
    tag = "drivers",
    operation_id = "uploadDriverPhoto",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The driver's id")),
    request_body(
        description = "The image",
        content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))
    ),
    responses(
        (status = OK, description = "The driver with the new photo", body = DriverDto),
        (status = NOT_FOUND, description = "No such driver (`unknown_driver`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 25 MiB (`photo_too_large`)"),
        (status = UNSUPPORTED_MEDIA_TYPE, description = "No JPEG, PNG, WebP or SVG image the \
                                                         service can read \
                                                         (`unsupported_photo`), or an SVG \
                                                         image it cannot make safe \
                                                         (`invalid_svg`)"),
        NeedsLogin,
    )
)]
async fn upload_photo(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<Json<DriverDto>> {
    let body = photo_body(body)?;
    staff(&state, &headers, Access::Change, move |app| {
        let driver = find_driver(app, DriverId(id))?;
        app.roster()
            .photos()
            .save(driver.id, &body)
            .map_err(photo_error)?;
        Ok(Json(driver_dto(app, &driver)))
    })
    .await
}

/// Delete a driver's photo
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/drivers/{id}/photo",
    tag = "drivers",
    operation_id = "deleteDriverPhoto",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The driver's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted, or there was none"),
        (status = NOT_FOUND, description = "No such driver (`unknown_driver`)"),
        NeedsLogin,
    )
)]
async fn delete_photo(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    staff(&state, &headers, Access::Change, move |app| {
        let driver = find_driver(app, DriverId(id))?;
        app.roster()
            .photos()
            .remove(driver.id)
            .map_err(|error| ApiError::Code(internal(error)))?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// List teams
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/teams",
    tag = "teams",
    operation_id = "listTeams",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "Every team", body = Vec<TeamDto>), NeedsLogin)
)]
async fn teams(
    State(state): State<RosterState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<TeamDto>>> {
    staff(&state, &headers, Access::Read, |app| {
        let teams = app
            .roster()
            .db()
            .teams()
            .map_err(|error| ApiError::Code(internal(error)))?;
        Ok(Json(teams.into_iter().map(TeamDto::from).collect()))
    })
    .await
}

/// Create a team
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/teams",
    tag = "teams",
    operation_id = "createTeam",
    extensions(("x-stability" = json!("experimental"))),
    request_body = TeamBody,
    responses(
        (status = CREATED, description = "The new team", body = TeamDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`), a short name not of 3 \
                                              characters (`invalid_short_name`), or a driver \
                                              listed twice (`driver_twice`)"),
        (status = NOT_FOUND, description = "A member is no driver (`unknown_driver`)"),
        NeedsLogin,
    )
)]
async fn create_team(
    State(state): State<RosterState>,
    headers: HeaderMap,
    body: Result<Json<TeamBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<TeamDto>)> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let team = app
            .roster()
            .db()
            .create_team(&body.into())
            .map_err(|e| record_error(e, ErrorCode::UnknownTeam))?;
        Ok((StatusCode::CREATED, Json(team.into())))
    })
    .await
}

/// Change a team
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/teams/{id}",
    tag = "teams",
    operation_id = "updateTeam",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The team's id")),
    request_body = TeamBody,
    responses(
        (status = OK, description = "The team as changed", body = TeamDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`), a short name not of 3 \
                                              characters (`invalid_short_name`), or a driver \
                                              listed twice (`driver_twice`)"),
        (status = NOT_FOUND, description = "No such team (`unknown_team`), or a member is no \
                                            driver (`unknown_driver`)"),
        NeedsLogin,
    )
)]
async fn update_team(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<TeamBody>, JsonRejection>,
) -> ApiResult<Json<TeamDto>> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let team = app
            .roster()
            .db()
            .update_team(TeamId(id), &body.into())
            .map_err(|e| record_error(e, ErrorCode::UnknownTeam))?;
        Ok(Json(team.into()))
    })
    .await
}

/// Delete a team
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/teams/{id}",
    tag = "teams",
    operation_id = "deleteTeam",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The team's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such team (`unknown_team`)"),
        NeedsLogin,
    )
)]
async fn delete_team(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    staff(&state, &headers, Access::Change, move |app| {
        app.roster()
            .db()
            .delete_team(TeamId(id))
            .map_err(|e| record_error(e, ErrorCode::UnknownTeam))?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// List cars
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/cars",
    tag = "cars",
    operation_id = "listCars",
    extensions(("x-stability" = json!("stable"))),
    responses((status = OK, description = "Every car", body = Vec<CarDto>), NeedsLogin)
)]
async fn cars(
    State(state): State<RosterState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<CarDto>>> {
    staff(&state, &headers, Access::Read, |app| {
        let cars = app
            .roster()
            .db()
            .cars()
            .map_err(|error| ApiError::Code(internal(error)))?;
        Ok(Json(
            cars.into_iter().map(|car| car_dto(app, car)).collect(),
        ))
    })
    .await
}

/// Create a car
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/cars",
    tag = "cars",
    operation_id = "createCar",
    extensions(("x-stability" = json!("stable"))),
    request_body = CarInput,
    responses(
        (status = CREATED, description = "The new car", body = CarDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`) or a scale out of range \
                                              (`invalid_scale`)"),
        NeedsLogin,
    )
)]
async fn create_car(
    State(state): State<RosterState>,
    headers: HeaderMap,
    body: Result<Json<CarInput>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<CarDto>)> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let car = app
            .roster()
            .db()
            .create_car(&body)
            .map_err(|e| record_error(e, ErrorCode::UnknownCar))?;
        Ok((StatusCode::CREATED, Json(car_dto(app, car))))
    })
    .await
}

/// Change a car
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/cars/{id}",
    tag = "cars",
    operation_id = "updateCar",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The car's id")),
    request_body = CarInput,
    responses(
        (status = OK, description = "The car as changed", body = CarDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`) or a scale out of range \
                                              (`invalid_scale`)"),
        (status = NOT_FOUND, description = "No such car (`unknown_car`)"),
        NeedsLogin,
    )
)]
async fn update_car(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<CarInput>, JsonRejection>,
) -> ApiResult<Json<CarDto>> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let car = app
            .roster()
            .db()
            .update_car(CarId(id), &body)
            .map_err(|e| record_error(e, ErrorCode::UnknownCar))?;
        Ok(Json(car_dto(app, car)))
    })
    .await
}

/// Delete a car
///
/// With its image; it leaves its lanes.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/cars/{id}",
    tag = "cars",
    operation_id = "deleteCar",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The car's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such car (`unknown_car`)"),
        NeedsLogin,
    )
)]
async fn delete_car(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    staff(&state, &headers, Access::Change, move |app| {
        let roster = app.roster();
        roster
            .db()
            .delete_car(CarId(id), roster.car_photos())
            .map_err(|e| record_error(e, ErrorCode::UnknownCar))?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// A car's image
///
/// For everyone, as drivers' photos. The address the car's `photo` gives
/// carries a version, so it may be cached.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/cars/{id}/photo",
    tag = "cars",
    operation_id = "getCarPhoto",
    extensions(("x-stability" = json!("stable"))),
    params(
        ("id" = i64, Path, description = "The car's id"),
        ("v" = Option<String>, Query, description = "The image's version, as the car's \
                                                     `photo` gives it; ignored"),
    ),
    responses(
        (status = OK, description = "The image; an SVG image with a `Content-Security-Policy` \
                                       that keeps it from running or loading anything",
         content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))),
        (status = NOT_FOUND, description = "No such car, or no image (`unknown_car`)"),
    )
)]
async fn car_photo(State(state): State<RosterState>, Path(id): Path<i64>) -> Response {
    let app = state.app.clone();
    let photo =
        tokio::task::spawn_blocking(move || app.roster().car_photos().read(CarId(id))).await;
    photo_response(photo, ErrorCode::UnknownCar)
}

/// Replace a car's image
///
/// The request body is the image, as for a driver's photo: JPEG, PNG, WebP
/// or SVG, up to 25 MiB, stored the same way.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/cars/{id}/photo",
    tag = "cars",
    operation_id = "uploadCarPhoto",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The car's id")),
    request_body(
        description = "The image",
        content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))
    ),
    responses(
        (status = OK, description = "The car with the new image", body = CarDto),
        (status = NOT_FOUND, description = "No such car (`unknown_car`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 25 MiB (`photo_too_large`)"),
        (status = UNSUPPORTED_MEDIA_TYPE, description = "No JPEG, PNG, WebP or SVG image the \
                                                         service can read \
                                                         (`unsupported_photo`), or an SVG \
                                                         image it cannot make safe \
                                                         (`invalid_svg`)"),
        NeedsLogin,
    )
)]
async fn upload_car_photo(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<Json<CarDto>> {
    let body = photo_body(body)?;
    staff(&state, &headers, Access::Change, move |app| {
        let car = find_car(app, CarId(id))?;
        app.roster()
            .car_photos()
            .save(car.id, &body)
            .map_err(photo_error)?;
        Ok(Json(car_dto(app, car)))
    })
    .await
}

/// Delete a car's image
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/cars/{id}/photo",
    tag = "cars",
    operation_id = "deleteCarPhoto",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The car's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted, or there was none"),
        (status = NOT_FOUND, description = "No such car (`unknown_car`)"),
        NeedsLogin,
    )
)]
async fn delete_car_photo(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    staff(&state, &headers, Access::Change, move |app| {
        let car = find_car(app, CarId(id))?;
        app.roster()
            .car_photos()
            .remove(car.id)
            .map_err(|error| ApiError::Code(internal(error)))?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// What an export or import is about: drivers and cars move apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Drivers,
    Cars,
}

impl Kind {
    /// The kind's name in file names.
    fn name(self) -> &'static str {
        match self {
            Kind::Drivers => "drivers",
            Kind::Cars => "cars",
        }
    }
}

/// A file of drivers or cars as a download named after its kind and the
/// time it was made.
fn download(kind: Kind, extension: &str, content_type: &'static str, body: String) -> Response {
    let stamp: String = utc_timestamp(std::time::SystemTime::now())
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let disposition = format!(
        "attachment; filename=\"slotpilot-{}-{stamp}.{extension}\"",
        kind.name()
    );
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

/// Every driver with their photo, or every car with its image, as JSON
/// (`csv`: false) or CSV (without photos).
fn export(app: &App, kind: Kind, csv: bool) -> Result<String, ApiError> {
    let roster = app.roster();
    let now = utc_timestamp(std::time::SystemTime::now());
    let db = roster.db();
    let failed = |error: RecordError| ApiError::Code(internal(error));
    Ok(match kind {
        Kind::Drivers => {
            let file = db.export_drivers(roster.photos(), &now).map_err(failed)?;
            if csv { file.to_csv() } else { file.to_json() }
        }
        Kind::Cars => {
            let file = db.export_cars(roster.car_photos(), &now).map_err(failed)?;
            if csv { file.to_csv() } else { file.to_json() }
        }
    })
}

/// Every driver with their photo, or every car with its image, as a
/// `slotpilot.drivers` or `slotpilot.cars` file.
async fn export_json(
    State(state): State<RosterState>,
    headers: HeaderMap,
    kind: Kind,
) -> ApiResult<Response> {
    staff(&state, &headers, Access::Read, move |app| {
        Ok(download(
            kind,
            "json",
            "application/json",
            export(app, kind, false)?,
        ))
    })
    .await
}

/// Every driver, or every car, as CSV without photos.
async fn export_csv(
    State(state): State<RosterState>,
    headers: HeaderMap,
    kind: Kind,
) -> ApiResult<Response> {
    staff(&state, &headers, Access::Read, move |app| {
        Ok(download(
            kind,
            "csv",
            "text/csv; charset=utf-8",
            export(app, kind, true)?,
        ))
    })
    .await
}

/// An import: the file and which clashing names to replace; other clashes
/// are skipped.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportBody {
    file: serde_json::Value,
    #[serde(default)]
    replace: Vec<String>,
}

// What the import takes, by kind, for the specification only.

/// Drivers to import: the file and which clashing names to replace (each
/// on one line, "First Last"); other clashes are skipped. Names clash
/// ignoring case and extra spaces.
#[derive(ToSchema)]
#[allow(dead_code)]
struct DriversImport {
    file: DriversFormat,
    #[schema(default = json!([]), required = false)]
    replace: Vec<String>,
}

/// Cars to import: the file and which clashing names to replace (each as
/// in the file); other clashes are skipped. Names clash ignoring case and
/// extra spaces.
#[derive(ToSchema)]
#[allow(dead_code)]
struct CarsImport {
    file: CarsFormat,
    #[schema(default = json!([]), required = false)]
    replace: Vec<String>,
}

/// Adds the drivers of a drivers file, or the cars of a cars file; a name
/// that exists already is replaced if the body says so, else skipped.
async fn import(
    State(state): State<RosterState>,
    headers: HeaderMap,
    body: Result<Json<ImportBody>, JsonRejection>,
    kind: Kind,
) -> ApiResult<Json<ImportCounts>> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let refused = |error: RosterFileError| {
            tracing::warn!("{} file refused: {error}", kind.name());
            ApiError::Code(ErrorCode::InvalidRoster)
        };
        let failed = |error: ImportError| ApiError::Code(internal(error));
        let json = body.file.to_string();
        let replace = Replace::new(body.replace.iter().map(String::as_str));
        let roster = app.roster();
        let db = roster.db();
        let counts = match kind {
            Kind::Drivers => {
                let file = DriversFile::from_json(&json).map_err(refused)?;
                db.import_drivers(&file, &replace, roster.photos())
                    .map_err(failed)?
            }
            Kind::Cars => {
                let file = CarsFile::from_json(&json).map_err(refused)?;
                db.import_cars(&file, &replace, roster.car_photos())
                    .map_err(failed)?
            }
        };
        Ok(Json(counts))
    })
    .await
}

/// Export the drivers as JSON
///
/// Every driver with their photo, as a `slotpilot.drivers` file.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/drivers/export.json",
    tag = "drivers",
    operation_id = "exportDriversJson",
    extensions(("x-stability" = json!("stable"))),
    responses(
        (status = OK, description = "The file, to download", body = DriversFormat,
         content_type = "application/json",
         headers(("Content-Disposition" = String, description = "The file name"))),
        NeedsLogin,
    )
)]
async fn export_drivers_json(state: State<RosterState>, headers: HeaderMap) -> ApiResult<Response> {
    export_json(state, headers, Kind::Drivers).await
}

/// Export the drivers as CSV
///
/// Every driver, without photos.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/drivers/export.csv",
    tag = "drivers",
    operation_id = "exportDriversCsv",
    extensions(("x-stability" = json!("stable"))),
    responses(
        (status = OK, description = "The file, to download", body = String,
         content_type = "text/csv",
         headers(("Content-Disposition" = String, description = "The file name"))),
        NeedsLogin,
    )
)]
async fn export_drivers_csv(state: State<RosterState>, headers: HeaderMap) -> ApiResult<Response> {
    export_csv(state, headers, Kind::Drivers).await
}

/// Import drivers
///
/// Adds the drivers of a `slotpilot.drivers` file; a name that exists
/// already is replaced if listed in `replace`, else skipped. A file of
/// version 1, with one `name` per driver, is taken too: the last of
/// several words becomes the last name.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/drivers/import",
    tag = "drivers",
    operation_id = "importDrivers",
    extensions(("x-stability" = json!("stable"))),
    request_body = DriversImport,
    responses(
        (status = OK, description = "How many were created, replaced and skipped",
         body = ImportCounts),
        (status = BAD_REQUEST, description = "Not the expected JSON or larger than 200 MiB \
                                              (`bad_request`), or the file is no valid drivers \
                                              file (`invalid_roster`)"),
        NeedsLogin,
    )
)]
async fn import_drivers(
    state: State<RosterState>,
    headers: HeaderMap,
    body: Result<Json<ImportBody>, JsonRejection>,
) -> ApiResult<Json<ImportCounts>> {
    import(state, headers, body, Kind::Drivers).await
}

/// Export the cars as JSON
///
/// Every car with its image, as a `slotpilot.cars` file.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/cars/export.json",
    tag = "cars",
    operation_id = "exportCarsJson",
    extensions(("x-stability" = json!("stable"))),
    responses(
        (status = OK, description = "The file, to download", body = CarsFormat,
         content_type = "application/json",
         headers(("Content-Disposition" = String, description = "The file name"))),
        NeedsLogin,
    )
)]
async fn export_cars_json(state: State<RosterState>, headers: HeaderMap) -> ApiResult<Response> {
    export_json(state, headers, Kind::Cars).await
}

/// Export the cars as CSV
///
/// Every car, without images.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/cars/export.csv",
    tag = "cars",
    operation_id = "exportCarsCsv",
    extensions(("x-stability" = json!("stable"))),
    responses(
        (status = OK, description = "The file, to download", body = String,
         content_type = "text/csv",
         headers(("Content-Disposition" = String, description = "The file name"))),
        NeedsLogin,
    )
)]
async fn export_cars_csv(state: State<RosterState>, headers: HeaderMap) -> ApiResult<Response> {
    export_csv(state, headers, Kind::Cars).await
}

/// Import cars
///
/// Adds the cars of a `slotpilot.cars` file; a name that exists already
/// is replaced if listed in `replace`, else skipped.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/cars/import",
    tag = "cars",
    operation_id = "importCars",
    extensions(("x-stability" = json!("stable"))),
    request_body = CarsImport,
    responses(
        (status = OK, description = "How many were created, replaced and skipped",
         body = ImportCounts),
        (status = BAD_REQUEST, description = "Not the expected JSON or larger than 200 MiB \
                                              (`bad_request`), or the file is no valid cars \
                                              file (`invalid_roster`)"),
        NeedsLogin,
    )
)]
async fn import_cars(
    state: State<RosterState>,
    headers: HeaderMap,
    body: Result<Json<ImportBody>, JsonRejection>,
) -> ApiResult<Json<ImportCounts>> {
    import(state, headers, body, Kind::Cars).await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;

    use axum::http::{Method, StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_store::Database;
    use tempfile::TempDir;

    use super::*;
    use crate::test_support;

    use crate::app::tests::{app, snapshot};

    use crate::roster::tests::PNG;

    struct Fixture {
        service: Router,
        app: App,
        /// Race control's session token.
        token: String,
        _folder: TempDir,
    }

    fn fixture() -> Fixture {
        let (app, _events, folder) = app();
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let token = auth.setup("Anna", "anna-password").unwrap().token;
        let (service, _) = router(RosterState {
            auth,
            app: app.clone(),
        })
        .split_for_parts();
        Fixture {
            service,
            app,
            token,
            _folder: folder,
        }
    }

    struct Reply {
        status: StatusCode,
        content_type: Option<String>,
        headers: axum::http::HeaderMap,
        bytes: Vec<u8>,
    }

    impl Reply {
        fn json(&self) -> Value {
            if self.bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&self.bytes).unwrap()
            }
        }
    }

    impl Fixture {
        async fn send(
            &self,
            method: Method,
            path: &str,
            logged_in: bool,
            content_type: &str,
            body: Vec<u8>,
        ) -> Reply {
            let request =
                test_support::request(method, path, logged_in.then_some(self.token.as_str()))
                    .header(header::CONTENT_TYPE, content_type)
                    .body(Body::from(body))
                    .unwrap();
            let reply = test_support::send(&self.service, request).await;
            Reply {
                status: reply.status,
                content_type: reply
                    .headers
                    .get(header::CONTENT_TYPE)
                    .map(|value| value.to_str().unwrap().to_owned()),
                headers: reply.headers.clone(),
                bytes: reply.bytes.to_vec(),
            }
        }

        async fn call(&self, method: Method, path: &str, body: Option<Value>) -> Reply {
            let body = body.map_or_else(Vec::new, |body| body.to_string().into_bytes());
            self.send(method, path, true, "application/json", body)
                .await
        }
    }

    #[tokio::test]
    async fn answers_match_the_specification() {
        use crate::openapi::assert_matches;
        let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
        let list = |name: &str| json!({"type": "array", "items": schema(name)});
        let f = fixture();
        let driver = json!({"first_name": "Anna", "last_name": "Berg", "short_name": "BER"});
        assert_matches(schema("DriverInput"), &driver);
        let reply = f.call(Method::POST, "/api/drivers", Some(driver)).await;
        assert_matches(schema("Driver"), &reply.json());
        let car = json!({"name": "GT3", "maker": "Maker", "scale": 32});
        assert_matches(schema("CarInput"), &car);
        let reply = f.call(Method::POST, "/api/cars", Some(car)).await;
        assert_matches(schema("Car"), &reply.json());
        let team = json!({"name": "Team", "short_name": "TEA", "members": [1]});
        assert_matches(schema("TeamInput"), &team);
        let reply = f.call(Method::POST, "/api/teams", Some(team)).await;
        assert_matches(schema("Team"), &reply.json());

        assert_matches(
            list("Driver"),
            &f.call(Method::GET, "/api/drivers", None).await.json(),
        );
        assert_matches(
            list("Car"),
            &f.call(Method::GET, "/api/cars", None).await.json(),
        );
        assert_matches(
            list("Team"),
            &f.call(Method::GET, "/api/teams", None).await.json(),
        );

        let drivers = f
            .call(Method::GET, "/api/drivers/export.json", None)
            .await
            .json();
        assert_matches(schema("DriversFile"), &drivers);
        let cars = f
            .call(Method::GET, "/api/cars/export.json", None)
            .await
            .json();
        assert_matches(schema("CarsFile"), &cars);
        let import = json!({"file": drivers, "replace": ["Anna Berg"]});
        assert_matches(schema("DriversImport"), &import);
        let reply = f
            .call(Method::POST, "/api/drivers/import", Some(import))
            .await;
        assert_matches(schema("ImportCounts"), &reply.json());
        assert_matches(schema("CarsImport"), &json!({"file": cars}));
    }

    #[tokio::test]
    async fn drivers_are_created_listed_changed_and_deleted() {
        let f = fixture();
        let reply = f
            .call(
                Method::POST,
                "/api/drivers",
                Some(json!({"first_name": "Anna", "last_name": "Berg", "short_name": "ber"})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED);
        assert_eq!(
            reply.json(),
            json!({"id": 1, "name": "Anna Berg", "first_name": "Anna", "last_name": "Berg",
                   "short_name": "BER",
                   "spoken_name": null, "photo": null})
        );

        let reply = f
            .call(
                Method::PUT,
                "/api/drivers/1",
                Some(json!({"first_name": "Anna", "last_name": "Berg", "short_name": "ANN", "spoken_name": "Anna"})),
            )
            .await;
        assert_eq!(reply.json()["short_name"], "ANN");
        assert_eq!(reply.json()["spoken_name"], "Anna");

        let reply = f.call(Method::GET, "/api/drivers", None).await;
        assert_eq!(reply.json().as_array().unwrap().len(), 1);

        let reply = f.call(Method::DELETE, "/api/drivers/1", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = f.call(Method::DELETE, "/api/drivers/1", None).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), json!({"error": "unknown_driver"}));
    }

    #[tokio::test]
    async fn invalid_drivers_and_cars_are_refused_with_a_reason() {
        let f = fixture();
        let reply = f
            .call(
                Method::POST,
                "/api/drivers",
                Some(json!({"first_name": " ", "short_name": "ABC"})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.json(), json!({"error": "empty_name"}));
        let reply = f
            .call(
                Method::POST,
                "/api/drivers",
                Some(json!({"first_name": "Anna", "short_name": "AB"})),
            )
            .await;
        assert_eq!(reply.json(), json!({"error": "invalid_short_name"}));
        let reply = f
            .call(
                Method::POST,
                "/api/cars",
                Some(json!({"name": "GT3", "scale": 0})),
            )
            .await;
        assert_eq!(reply.json(), json!({"error": "invalid_scale"}));
        let reply = f
            .call(
                Method::POST,
                "/api/cars",
                Some(json!({"name": "GT3", "tank_capacity": 100.0})),
            )
            .await;
        assert_eq!(reply.json(), json!({"error": "bad_request"}));
    }

    #[tokio::test]
    async fn teams_are_created_listed_changed_and_deleted() {
        let f = fixture();
        let anna = f
            .call(
                Method::POST,
                "/api/drivers",
                Some(json!({"first_name": "Anna", "short_name": "ANN"})),
            )
            .await
            .json()["id"]
            .clone();
        let team = json!({"name": "Racers", "short_name": "rac", "spoken_name": null,
                          "members": [anna]});
        let reply = f.call(Method::POST, "/api/teams", Some(team)).await;
        assert_eq!(reply.status, StatusCode::CREATED);
        assert_eq!(
            reply.json(),
            json!({"id": 1, "name": "Racers", "short_name": "RAC", "spoken_name": null,
                   "members": [anna]})
        );
        let reply = f
            .call(
                Method::PUT,
                "/api/teams/1",
                Some(json!({"name": "Racers", "short_name": "RAC", "members": [anna, anna]})),
            )
            .await;
        assert_eq!(reply.json(), json!({"error": "driver_twice"}));
        let reply = f
            .call(
                Method::PUT,
                "/api/teams/1",
                Some(json!({"name": "Fast", "short_name": "FST"})),
            )
            .await;
        assert_eq!(reply.json()["members"], json!([]));
        assert_eq!(
            f.call(Method::GET, "/api/teams", None).await.json()[0]["name"],
            "Fast"
        );
        let reply = f.call(Method::DELETE, "/api/teams/1", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = f.call(Method::DELETE, "/api/teams/1", None).await;
        assert_eq!(reply.json(), json!({"error": "unknown_team"}));
    }

    #[tokio::test]
    async fn cars_are_created_listed_changed_and_deleted() {
        let f = fixture();
        let car = json!({"name": "BMW M4", "maker": "Carrera", "model": "M4 GT3",
                         "scale": 32, "class": "GT3"});
        let reply = f.call(Method::POST, "/api/cars", Some(car.clone())).await;
        assert_eq!(reply.status, StatusCode::CREATED);
        let mut expected = car.clone();
        expected["id"] = json!(1);
        expected["photo"] = json!(null);
        assert_eq!(reply.json(), expected);

        let reply = f
            .call(Method::PUT, "/api/cars/1", Some(json!({"name": "BMW"})))
            .await;
        assert_eq!(
            reply.json(),
            json!({"id": 1, "name": "BMW", "maker": null, "model": null, "scale": null,
                   "class": null, "photo": null})
        );
        assert_eq!(
            f.call(Method::GET, "/api/cars", None).await.json()[0]["name"],
            "BMW"
        );
        let reply = f.call(Method::DELETE, "/api/cars/1", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = f
            .call(Method::PUT, "/api/cars/1", Some(json!({"name": "X"})))
            .await;
        assert_eq!(reply.json(), json!({"error": "unknown_car"}));
    }

    #[tokio::test]
    async fn car_images_are_uploaded_served_to_everyone_and_removed() {
        let f = fixture();
        f.call(Method::POST, "/api/cars", Some(json!({"name": "GT3"})))
            .await;
        let put = |path: &'static str, body: Vec<u8>| {
            f.send(Method::PUT, path, true, "application/octet-stream", body)
        };
        let reply = put("/api/cars/1/photo", b"GIF89a".to_vec()).await;
        assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(reply.json(), json!({"error": "unsupported_photo"}));
        let reply = put("/api/cars/9/photo", PNG.to_vec()).await;
        assert_eq!(reply.json(), json!({"error": "unknown_car"}));
        let reply = put(
            "/api/cars/1/photo",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><foreignObject/><rect width="2"/></svg>"#
                .to_vec(),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        let image = reply.json()["photo"].as_str().unwrap().to_owned();
        assert!(image.starts_with("/api/cars/1/photo?v="), "{image}");
        assert_eq!(
            f.call(Method::GET, "/api/cars", None).await.json()[0]["photo"],
            image.as_str()
        );

        // Shown without a login, as drivers' photos.
        let reply = f.send(Method::GET, &image, false, "", Vec::new()).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.content_type.as_deref(), Some("image/svg+xml"));
        assert!(reply.headers.contains_key(header::CONTENT_SECURITY_POLICY));
        assert_eq!(
            String::from_utf8(reply.bytes).unwrap(),
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect width=\"2\"/></svg>\n"
        );

        let reply = f.call(Method::DELETE, "/api/cars/1/photo", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = f
            .send(Method::GET, "/api/cars/1/photo", false, "", Vec::new())
            .await;
        assert_eq!(reply.json(), json!({"error": "unknown_car"}));

        // Deleting the car takes its image along.
        put("/api/cars/1/photo", PNG.to_vec()).await;
        f.call(Method::DELETE, "/api/cars/1", None).await;
        let folder = f.app.roster().car_photos().folder().to_owned();
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn photos_are_uploaded_served_to_everyone_and_removed() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"first_name": "Anna", "short_name": "ANN"})),
        )
        .await;

        let reply = f
            .send(
                Method::PUT,
                "/api/drivers/1/photo",
                true,
                "image/png",
                b"GIF89a".to_vec(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(reply.json(), json!({"error": "unsupported_photo"}));
        let reply = f
            .send(
                Method::PUT,
                "/api/drivers/9/photo",
                true,
                "image/png",
                PNG.to_vec(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);

        let reply = f
            .send(
                Method::PUT,
                "/api/drivers/1/photo",
                true,
                "image/png",
                PNG.to_vec(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        let photo = reply.json()["photo"].as_str().unwrap().to_owned();
        assert!(photo.starts_with("/api/drivers/1/photo?v="), "{photo}");

        // Race views show photos without a login.
        let reply = f.send(Method::GET, &photo, false, "", Vec::new()).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.content_type.as_deref(), Some("image/png"));
        assert_eq!(reply.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert!(!reply.headers.contains_key(header::CONTENT_SECURITY_POLICY));
        assert_eq!(reply.bytes, PNG);

        let reply = f.call(Method::DELETE, "/api/drivers/1/photo", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = f
            .send(Method::GET, "/api/drivers/1/photo", false, "", Vec::new())
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn svg_photos_are_made_safe_and_served_with_a_strict_policy() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"first_name": "Anna", "short_name": "ANN"})),
        )
        .await;
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script><circle r="4"/></svg>"#;
        let reply = f
            .send(
                Method::PUT,
                "/api/drivers/1/photo",
                true,
                "image/svg+xml",
                svg.to_vec(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        let photo = reply.json()["photo"].as_str().unwrap().to_owned();
        let reply = f.send(Method::GET, &photo, false, "", Vec::new()).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.content_type.as_deref(), Some("image/svg+xml"));
        assert_eq!(
            String::from_utf8(reply.bytes.clone()).unwrap(),
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"4\"/></svg>\n"
        );
        let policy = reply.headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(policy.starts_with("default-src 'none'"), "{policy}");
        assert!(policy.contains("sandbox"), "{policy}");
        assert_eq!(reply.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");

        let reply = f
            .send(
                Method::PUT,
                "/api/drivers/1/photo",
                true,
                "image/svg+xml",
                br#"<!DOCTYPE svg [<!ENTITY a "b">]><svg xmlns="http://www.w3.org/2000/svg"/>"#
                    .to_vec(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(reply.json(), json!({"error": "invalid_svg"}));
    }

    #[tokio::test]
    async fn photos_up_to_25_mib_are_taken_and_damaged_ones_refused() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"first_name": "Anna", "short_name": "ANN"})),
        )
        .await;
        let put =
            |body: Vec<u8>| f.send(Method::PUT, "/api/drivers/1/photo", true, "image/png", body);
        // Data after the end of a PNG is ignored when it is decoded.
        let mut largest = PNG.to_vec();
        largest.resize(MAX_PHOTO_BYTES, 0);
        assert_eq!(put(largest.clone()).await.status, StatusCode::OK);
        largest.push(0);
        let reply = put(largest.clone()).await;
        assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(reply.json(), json!({"error": "photo_too_large"}));
        // Beyond the body limit too.
        largest.extend_from_slice(&[0; 1024]);
        let reply = put(largest).await;
        assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(reply.json(), json!({"error": "photo_too_large"}));

        let reply = put(PNG[..20].to_vec()).await;
        assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(reply.json(), json!({"error": "unsupported_photo"}));
    }

    #[tokio::test]
    async fn managing_needs_a_login() {
        let f = fixture();
        let reply = f
            .send(Method::GET, "/api/drivers", false, "", Vec::new())
            .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let body = json!({"first_name": "Anna", "short_name": "ANN"})
            .to_string()
            .into_bytes();
        let reply = f
            .send(
                Method::POST,
                "/api/drivers",
                false,
                "application/json",
                body,
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f
            .send(
                Method::PUT,
                "/api/drivers/1/photo",
                false,
                "image/png",
                PNG.to_vec(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        for method in [Method::PUT, Method::DELETE] {
            let reply = f
                .send(
                    method,
                    "/api/cars/1/photo",
                    false,
                    "image/png",
                    PNG.to_vec(),
                )
                .await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        }
    }

    #[tokio::test]
    async fn renaming_an_assigned_driver_updates_the_race_views() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"first_name": "Anna", "short_name": "ANN"})),
        )
        .await;
        f.app
            .handle(
                r#"{"type":"assign_lane","lane":0,"driver":1,"car":null}"#,
                Some(slotpilot_store::Role::RaceControl),
            )
            .unwrap();
        let mut updates = f.app.subscribe();
        f.call(
            Method::PUT,
            "/api/drivers/1",
            Some(json!({"first_name": "Anna", "last_name": "Berg", "short_name": "BER"})),
        )
        .await;
        assert!(updates.try_recv().is_ok());
        let driver = snapshot(&f.app)["track"]["lanes"][0]["driver"].clone();
        assert_eq!(driver["name"], "Anna Berg");

        f.call(Method::DELETE, "/api/drivers/1", None).await;
        assert_eq!(snapshot(&f.app)["track"]["lanes"][0]["driver"], Value::Null);
    }

    #[tokio::test]
    async fn drivers_and_cars_go_out_as_files_of_their_own_and_come_back() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"first_name": "Anna", "last_name": "Berg", "short_name": "ber"})),
        )
        .await;
        f.send(
            Method::PUT,
            "/api/drivers/1/photo",
            true,
            "image/png",
            PNG.to_vec(),
        )
        .await;
        f.call(
            Method::POST,
            "/api/cars",
            Some(json!({"name": "GT3", "maker": "X", "scale": 32})),
        )
        .await;
        f.send(
            Method::PUT,
            "/api/cars/1/photo",
            true,
            "image/png",
            PNG.to_vec(),
        )
        .await;

        let reply = f.call(Method::GET, "/api/drivers/export.json", None).await;
        assert_eq!(reply.status, StatusCode::OK);
        let drivers_file = reply.json();
        assert_eq!(drivers_file["format"], "slotpilot.drivers");
        assert_eq!(drivers_file["version"], 2);
        assert_eq!(drivers_file["drivers"][0]["first_name"], "Anna");
        assert_eq!(drivers_file["drivers"][0]["last_name"], "Berg");
        assert_eq!(drivers_file["drivers"][0]["photo"]["type"], "image/png");
        assert_eq!(drivers_file.get("cars"), None);

        let reply = f.call(Method::GET, "/api/cars/export.json", None).await;
        let cars_file = reply.json();
        assert_eq!(cars_file["format"], "slotpilot.cars");
        assert_eq!(cars_file.get("drivers"), None);
        assert_eq!(cars_file["cars"][0]["maker"], "X");
        assert_eq!(cars_file["cars"][0]["photo"]["type"], "image/png");

        let reply = f.call(Method::GET, "/api/drivers/export.csv", None).await;
        assert_eq!(
            reply.content_type.as_deref(),
            Some("text/csv; charset=utf-8")
        );
        let csv = String::from_utf8(reply.bytes).unwrap();
        assert_eq!(
            csv,
            "first_name,last_name,short_name,spoken_name\r\nAnna,Berg,BER,\r\n"
        );
        let reply = f.call(Method::GET, "/api/cars/export.csv", None).await;
        let csv = String::from_utf8(reply.bytes).unwrap();
        assert_eq!(csv, "name,maker,model,scale,class\r\nGT3,X,,32,\r\n");

        // Into another service: each file creates its own kind.
        let other = fixture();
        let reply = other
            .call(
                Method::POST,
                "/api/drivers/import",
                Some(json!({"file": drivers_file})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(
            reply.json(),
            json!({"created": 1, "replaced": 0, "skipped": 0})
        );
        let reply = other
            .call(
                Method::POST,
                "/api/cars/import",
                Some(json!({"file": cars_file})),
            )
            .await;
        assert_eq!(reply.json()["created"], 1);
        let drivers = other.call(Method::GET, "/api/drivers", None).await.json();
        assert!(drivers[0]["photo"].is_string());
        let cars = other.call(Method::GET, "/api/cars", None).await.json();
        assert_eq!(cars[0]["name"], "GT3");
        assert!(cars[0]["photo"].is_string());
    }

    #[tokio::test]
    async fn an_import_refuses_a_file_of_the_other_kind() {
        let f = fixture();
        let drivers = json!({"format": "slotpilot.drivers", "version": 2,
            "drivers": [{"first_name": "Anna", "short_name": "ANN"}]});
        let cars = json!({"format": "slotpilot.cars", "version": 1, "cars": [{"name": "GT3"}]});
        let both = json!({"format": "slotpilot.roster", "version": 1,
            "drivers": [{"first_name": "Anna", "short_name": "ANN"}], "cars": [{"name": "GT3"}]});
        for (path, file) in [
            ("/api/drivers/import", &cars),
            ("/api/cars/import", &drivers),
            ("/api/drivers/import", &both),
            ("/api/cars/import", &both),
        ] {
            let reply = f
                .call(Method::POST, path, Some(json!({"file": file})))
                .await;
            assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{path}");
            assert_eq!(reply.json(), json!({"error": "invalid_roster"}));
        }
        let drivers = f.call(Method::GET, "/api/drivers", None).await.json();
        assert_eq!(drivers, json!([]));
        let cars = f.call(Method::GET, "/api/cars", None).await.json();
        assert_eq!(cars, json!([]));
    }

    #[tokio::test]
    async fn an_import_skips_or_replaces_names_that_exist() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"first_name": "Anna", "short_name": "ANN"})),
        )
        .await;
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"first_name": "Bert", "short_name": "BER"})),
        )
        .await;
        f.call(Method::POST, "/api/cars", Some(json!({"name": "GT3"})))
            .await;
        // A file of an earlier version, with one name per driver.
        let drivers = json!({
            "format": "slotpilot.drivers", "version": 1,
            "drivers": [
                {"name": "anna", "short_name": "ANA"},
                {"name": "Bert", "short_name": "BEE"},
                {"name": "Cleo Berg", "short_name": "CLE"},
            ],
        });
        let body = json!({"file": drivers, "replace": ["Anna"]});
        let reply = f
            .call(Method::POST, "/api/drivers/import", Some(body))
            .await;
        assert_eq!(
            reply.json(),
            json!({"created": 1, "replaced": 1, "skipped": 1})
        );
        let list = f.call(Method::GET, "/api/drivers", None).await.json();
        assert_eq!(list[0]["short_name"], "ANA");
        assert_eq!(list[1]["short_name"], "BER");
        assert_eq!(list[2]["first_name"], "Cleo");
        assert_eq!(list[2]["last_name"], "Berg");

        let cars = json!({"format": "slotpilot.cars", "version": 1,
            "cars": [{"name": "GT3", "class": "GT"}]});
        let reply = f
            .call(
                Method::POST,
                "/api/cars/import",
                Some(json!({"file": cars})),
            )
            .await;
        assert_eq!(
            reply.json(),
            json!({"created": 0, "replaced": 0, "skipped": 1})
        );
        let list = f.call(Method::GET, "/api/cars", None).await.json();
        assert_eq!(list[0]["class"], Value::Null);
    }

    #[tokio::test]
    async fn broken_files_change_nothing() {
        let f = fixture();
        let drivers = json!({
            "format": "slotpilot.drivers", "version": 2,
            "drivers": [{"first_name": "Anna", "short_name": "ANN"}, {"first_name": "", "short_name": "BBB"}],
        });
        let cars = json!({"format": "slotpilot.cars", "version": 1,
            "cars": [{"name": "GT3"}, {"name": "X", "scale": "1:32"}]});
        for (path, file) in [("/api/drivers/import", drivers), ("/api/cars/import", cars)] {
            let reply = f
                .call(Method::POST, path, Some(json!({"file": file})))
                .await;
            assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{path}");
            assert_eq!(reply.json(), json!({"error": "invalid_roster"}));
        }
        let drivers = f.call(Method::GET, "/api/drivers", None).await.json();
        assert_eq!(drivers, json!([]));
        let cars = f.call(Method::GET, "/api/cars", None).await.json();
        assert_eq!(cars, json!([]));
    }

    #[tokio::test]
    async fn export_and_import_need_a_login() {
        let f = fixture();
        for (method, path) in [
            (Method::GET, "/api/drivers/export.json"),
            (Method::GET, "/api/drivers/export.csv"),
            (Method::POST, "/api/drivers/import"),
            (Method::GET, "/api/cars/export.json"),
            (Method::GET, "/api/cars/export.csv"),
            (Method::POST, "/api/cars/import"),
        ] {
            let body = br#"{"file": {}}"#.to_vec();
            let reply = f.send(method, path, false, "application/json", body).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
        }
    }
}
