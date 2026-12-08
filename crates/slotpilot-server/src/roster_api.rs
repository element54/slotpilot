//! The JSON HTTP API for drivers, cars and driver photos under
//! `/api/drivers` and `/api/cars`, for race control and administrators,
//! and their export and import as one file under `/api/roster` (the
//! `slotpilot.roster` JSON with photos, or a CSV without).
//! Photos are served to everyone, since race views show them without a
//! login. `ui/src/lib/api.ts` mirrors it. After every change, the browsers
//! get a new snapshot, so lanes show the new names at once.

use axum::body::Bytes;
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use slotpilot_store::{
    Car, CarDetails, CarId, CarInput, Driver, DriverId, DriverInput, ImportReport, Invalid,
    MAX_PHOTO_BYTES, PhotoError, RecordError, Replace, RosterFile, utc_timestamp,
};

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only, session_token};
use crate::app::App;
use crate::auth::Auth;

/// What the handlers need: the login check and the service state.
#[derive(Clone)]
pub struct RosterState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: RosterState) -> Router {
    Router::new()
        .route("/api/drivers", get(drivers).post(create_driver))
        .route(
            "/api/drivers/{id}",
            put(update_driver).delete(delete_driver),
        )
        .route(
            "/api/drivers/{id}/photo",
            get(photo)
                .put(upload_photo)
                .delete(delete_photo)
                // Room for the largest photo; bigger ones are refused below.
                .layer(DefaultBodyLimit::max(MAX_PHOTO_BYTES + 1)),
        )
        .route("/api/cars", get(cars).post(create_car))
        .route("/api/cars/{id}", put(update_car).delete(delete_car))
        .route("/api/roster/export.json", get(export_json))
        .route("/api/roster/export.csv", get(export_csv))
        .route(
            "/api/roster/import",
            post(import)
                // Room for many drivers with photos, Base64-encoded.
                .layer(DefaultBodyLimit::max(MAX_ROSTER_BYTES)),
        )
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The largest roster file accepted for an import.
const MAX_ROSTER_BYTES: usize = 200 * 1024 * 1024;

/// A driver as the management pages see them.
#[derive(Debug, Serialize)]
struct DriverDto {
    id: i64,
    name: String,
    short_name: String,
    spoken_name: Option<String>,
    /// Where the photo is served, versioned; `None` without a photo.
    photo: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DriverBody {
    name: String,
    short_name: String,
    #[serde(default)]
    spoken_name: Option<String>,
}

impl From<DriverBody> for DriverInput {
    fn from(body: DriverBody) -> Self {
        DriverInput {
            name: body.name,
            short_name: body.short_name,
            spoken_name: body.spoken_name,
        }
    }
}

/// A car, in and out: the same fields both ways.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CarBody {
    name: String,
    #[serde(default)]
    maker: Option<String>,
    #[serde(default)]
    model: Option<String>,
    /// The denominator of 1:n.
    #[serde(default)]
    scale: Option<u32>,
    #[serde(default)]
    class: Option<String>,
}

#[derive(Debug, Serialize)]
struct CarDto {
    id: i64,
    #[serde(flatten)]
    car: CarBody,
}

impl From<CarBody> for CarInput {
    fn from(body: CarBody) -> Self {
        CarInput {
            name: body.name,
            details: CarDetails {
                maker: body.maker,
                model: body.model,
                scale: body.scale,
                class: body.class,
            },
        }
    }
}

impl From<Car> for CarDto {
    fn from(car: Car) -> Self {
        let details = car.details;
        CarDto {
            id: car.id.0,
            car: CarBody {
                name: car.name,
                maker: details.maker,
                model: details.model,
                scale: details.scale,
                class: details.class,
            },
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
    let token = session_token(headers);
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
        short_name: shown.short_name,
        spoken_name: driver.spoken_name.clone(),
        photo: shown.photo,
    }
}

fn find_driver(app: &App, id: DriverId) -> Result<Driver, ApiError> {
    app.roster()
        .db()
        .driver(id)
        .map_err(|error| ApiError::Code(internal(error)))?
        .ok_or(ApiError::Code(ErrorCode::UnknownDriver))
}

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

async fn create_driver(
    State(state): State<RosterState>,
    headers: HeaderMap,
    body: Result<Json<DriverBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<DriverDto>)> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let driver = app
            .roster()
            .db()
            .create_driver(&body.into())
            .map_err(|e| record_error(e, ErrorCode::UnknownDriver))?;
        Ok((StatusCode::CREATED, Json(driver_dto(app, &driver))))
    })
    .await
}

async fn update_driver(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<DriverBody>, JsonRejection>,
) -> ApiResult<Json<DriverDto>> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let driver = app
            .roster()
            .db()
            .update_driver(DriverId(id), &body.into())
            .map_err(|e| record_error(e, ErrorCode::UnknownDriver))?;
        Ok(Json(driver_dto(app, &driver)))
    })
    .await
}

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

/// A driver's photo, for everyone: race views show it without a login.
async fn photo(State(state): State<RosterState>, Path(id): Path<i64>) -> Response {
    let app = state.app.clone();
    let photo = tokio::task::spawn_blocking(move || app.roster().photos().read(DriverId(id))).await;
    match photo {
        Ok(Ok(Some(photo))) => (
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
            ],
            photo.bytes,
        )
            .into_response(),
        Ok(Ok(None)) => ApiError::Code(ErrorCode::UnknownDriver).into_response(),
        Ok(Err(error)) => ApiError::Code(internal(error)).into_response(),
        Err(error) => ApiError::Code(internal(error)).into_response(),
    }
}

/// Replaces a driver's photo with the request body (JPEG, PNG or WebP).
async fn upload_photo(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Bytes,
) -> ApiResult<Json<DriverDto>> {
    staff(&state, &headers, Access::Change, move |app| {
        let driver = find_driver(app, DriverId(id))?;
        app.roster()
            .photos()
            .save(driver.id, &body)
            .map_err(|error| {
                ApiError::Code(match error {
                    PhotoError::UnsupportedType | PhotoError::Unreadable => {
                        ErrorCode::UnsupportedPhoto
                    }
                    PhotoError::TooLarge => ErrorCode::PhotoTooLarge,
                    error => internal(error),
                })
            })?;
        Ok(Json(driver_dto(app, &driver)))
    })
    .await
}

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
        Ok(Json(cars.into_iter().map(CarDto::from).collect()))
    })
    .await
}

async fn create_car(
    State(state): State<RosterState>,
    headers: HeaderMap,
    body: Result<Json<CarBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<CarDto>)> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let car = app
            .roster()
            .db()
            .create_car(&body.into())
            .map_err(|e| record_error(e, ErrorCode::UnknownCar))?;
        Ok((StatusCode::CREATED, Json(car.into())))
    })
    .await
}

async fn update_car(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<CarBody>, JsonRejection>,
) -> ApiResult<Json<CarDto>> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let car = app
            .roster()
            .db()
            .update_car(CarId(id), &body.into())
            .map_err(|e| record_error(e, ErrorCode::UnknownCar))?;
        Ok(Json(car.into()))
    })
    .await
}

async fn delete_car(
    State(state): State<RosterState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    staff(&state, &headers, Access::Change, move |app| {
        app.roster()
            .db()
            .delete_car(CarId(id))
            .map_err(|e| record_error(e, ErrorCode::UnknownCar))?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// A roster file as a download named after the time it was made.
fn download(extension: &str, content_type: &'static str, body: String) -> Response {
    let stamp: String = utc_timestamp(std::time::SystemTime::now())
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let disposition = format!("attachment; filename=\"slotpilot-roster-{stamp}.{extension}\"");
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

fn roster_file(app: &App) -> Result<RosterFile, ApiError> {
    let roster = app.roster();
    let now = utc_timestamp(std::time::SystemTime::now());
    roster
        .db()
        .export_roster(roster.photos(), &now)
        .map_err(|error| ApiError::Code(internal(error)))
}

/// Every driver with their photo and every car, as a `slotpilot.roster` file.
async fn export_json(State(state): State<RosterState>, headers: HeaderMap) -> ApiResult<Response> {
    staff(&state, &headers, Access::Read, |app| {
        Ok(download(
            "json",
            "application/json",
            roster_file(app)?.to_json(),
        ))
    })
    .await
}

/// Every driver and car as CSV, without photos.
async fn export_csv(State(state): State<RosterState>, headers: HeaderMap) -> ApiResult<Response> {
    staff(&state, &headers, Access::Read, |app| {
        Ok(download(
            "csv",
            "text/csv; charset=utf-8",
            roster_file(app)?.to_csv(),
        ))
    })
    .await
}

/// An import: the roster file and which clashing names to replace; other
/// clashes are skipped.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportBody {
    roster: serde_json::Value,
    #[serde(default)]
    replace: ReplaceBody,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplaceBody {
    #[serde(default)]
    drivers: Vec<String>,
    #[serde(default)]
    cars: Vec<String>,
}

/// Adds the drivers and cars of a roster file; a name that exists already
/// is replaced if the body says so, else skipped.
async fn import(
    State(state): State<RosterState>,
    headers: HeaderMap,
    body: Result<Json<ImportBody>, JsonRejection>,
) -> ApiResult<Json<ImportReport>> {
    let Json(body) = body?;
    staff(&state, &headers, Access::Change, move |app| {
        let file = RosterFile::from_json(&body.roster.to_string()).map_err(|error| {
            tracing::warn!("roster file refused: {error}");
            ApiError::Code(ErrorCode::InvalidRoster)
        })?;
        let replace = Replace::new(
            body.replace.drivers.iter().map(String::as_str),
            body.replace.cars.iter().map(String::as_str),
        );
        let roster = app.roster();
        let report = roster
            .db()
            .import_roster(&file, &replace, roster.photos())
            .map_err(|error| ApiError::Code(internal(error)))?;
        Ok(Json(report))
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::{Method, StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_store::Database;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::api::SESSION_COOKIE;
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
        let service = router(RosterState {
            auth,
            app: app.clone(),
        });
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
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::HOST, "track.local:8080")
                .header(header::CONTENT_TYPE, content_type);
            if logged_in {
                request =
                    request.header(header::COOKIE, format!("{SESSION_COOKIE}={}", self.token));
            }
            let response = self
                .service
                .clone()
                .oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let content_type = response
                .headers()
                .get(header::CONTENT_TYPE)
                .map(|value| value.to_str().unwrap().to_owned());
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec();
            Reply {
                status,
                content_type,
                bytes,
            }
        }

        async fn call(&self, method: Method, path: &str, body: Option<Value>) -> Reply {
            let body = body.map_or_else(Vec::new, |body| body.to_string().into_bytes());
            self.send(method, path, true, "application/json", body)
                .await
        }
    }

    #[tokio::test]
    async fn drivers_are_created_listed_changed_and_deleted() {
        let f = fixture();
        let reply = f
            .call(
                Method::POST,
                "/api/drivers",
                Some(json!({"name": "Anna Berg", "short_name": "ber"})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED);
        assert_eq!(
            reply.json(),
            json!({"id": 1, "name": "Anna Berg", "short_name": "BER",
                   "spoken_name": null, "photo": null})
        );

        let reply = f
            .call(
                Method::PUT,
                "/api/drivers/1",
                Some(json!({"name": "Anna Berg", "short_name": "ANN", "spoken_name": "Anna"})),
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
                Some(json!({"name": " ", "short_name": "ABC"})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.json(), json!({"error": "empty_name"}));
        let reply = f
            .call(
                Method::POST,
                "/api/drivers",
                Some(json!({"name": "Anna", "short_name": "AB"})),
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
    async fn cars_are_created_listed_changed_and_deleted() {
        let f = fixture();
        let car = json!({"name": "BMW M4", "maker": "Carrera", "model": "M4 GT3",
                         "scale": 32, "class": "GT3"});
        let reply = f.call(Method::POST, "/api/cars", Some(car.clone())).await;
        assert_eq!(reply.status, StatusCode::CREATED);
        let mut expected = car.clone();
        expected["id"] = json!(1);
        assert_eq!(reply.json(), expected);

        let reply = f
            .call(Method::PUT, "/api/cars/1", Some(json!({"name": "BMW"})))
            .await;
        assert_eq!(
            reply.json(),
            json!({"id": 1, "name": "BMW", "maker": null, "model": null, "scale": null,
                   "class": null})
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
    async fn photos_are_uploaded_served_to_everyone_and_removed() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"name": "Anna", "short_name": "ANN"})),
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
        assert_eq!(reply.bytes, PNG);

        let reply = f.call(Method::DELETE, "/api/drivers/1/photo", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = f
            .send(Method::GET, "/api/drivers/1/photo", false, "", Vec::new())
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn photos_up_to_25_mib_are_taken_and_damaged_ones_refused() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"name": "Anna", "short_name": "ANN"})),
        )
        .await;
        let put =
            |body: Vec<u8>| f.send(Method::PUT, "/api/drivers/1/photo", true, "image/png", body);
        // Data after the end of a PNG is ignored when it is decoded.
        let mut largest = PNG.to_vec();
        largest.resize(MAX_PHOTO_BYTES, 0);
        assert_eq!(put(largest.clone()).await.status, StatusCode::OK);
        largest.push(0);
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
        let body = json!({"name": "Anna", "short_name": "ANN"})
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
    }

    #[tokio::test]
    async fn renaming_an_assigned_driver_updates_the_race_views() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"name": "Anna", "short_name": "ANN"})),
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
            Some(json!({"name": "Anna Berg", "short_name": "BER"})),
        )
        .await;
        assert!(updates.try_recv().is_ok());
        let driver = snapshot(&f.app)["track"]["lanes"][0]["driver"].clone();
        assert_eq!(driver["name"], "Anna Berg");

        f.call(Method::DELETE, "/api/drivers/1", None).await;
        assert_eq!(snapshot(&f.app)["track"]["lanes"][0]["driver"], Value::Null);
    }

    #[tokio::test]
    async fn drivers_and_cars_go_out_as_one_file_and_come_back() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"name": "Anna Berg", "short_name": "ber"})),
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
            Some(json!({"name": "GT3", "maker": "X"})),
        )
        .await;

        let reply = f.call(Method::GET, "/api/roster/export.json", None).await;
        assert_eq!(reply.status, StatusCode::OK);
        let file = reply.json();
        assert_eq!(file["format"], "slotpilot.roster");
        assert_eq!(file["drivers"][0]["name"], "Anna Berg");
        assert_eq!(file["drivers"][0]["photo"]["type"], "image/png");
        assert_eq!(file["cars"][0]["maker"], "X");

        let reply = f.call(Method::GET, "/api/roster/export.csv", None).await;
        assert_eq!(
            reply.content_type.as_deref(),
            Some("text/csv; charset=utf-8")
        );
        let csv = String::from_utf8(reply.bytes).unwrap();
        assert!(csv.contains("driver,Anna Berg,BER,"), "{csv}");

        // Into another service: everything is created.
        let other = fixture();
        let reply = other
            .call(
                Method::POST,
                "/api/roster/import",
                Some(json!({"roster": file})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json()["drivers"]["created"], 1);
        assert_eq!(reply.json()["cars"]["created"], 1);
        let drivers = other.call(Method::GET, "/api/drivers", None).await.json();
        assert!(drivers[0]["photo"].is_string());
    }

    #[tokio::test]
    async fn an_import_skips_or_replaces_names_that_exist() {
        let f = fixture();
        f.call(
            Method::POST,
            "/api/drivers",
            Some(json!({"name": "Anna", "short_name": "ANN"})),
        )
        .await;
        f.call(Method::POST, "/api/cars", Some(json!({"name": "GT3"})))
            .await;
        let file = json!({
            "format": "slotpilot.roster", "version": 1,
            "drivers": [{"name": "anna", "short_name": "ANA"}],
            "cars": [{"name": "GT3", "class": "GT"}],
        });
        let body = json!({"roster": file, "replace": {"drivers": ["Anna"]}});
        let reply = f.call(Method::POST, "/api/roster/import", Some(body)).await;
        assert_eq!(
            reply.json(),
            json!({
                "drivers": {"created": 0, "replaced": 1, "skipped": 0},
                "cars": {"created": 0, "replaced": 0, "skipped": 1},
            })
        );
        let drivers = f.call(Method::GET, "/api/drivers", None).await.json();
        assert_eq!(drivers[0]["short_name"], "ANA");
        let cars = f.call(Method::GET, "/api/cars", None).await.json();
        assert_eq!(cars[0]["class"], Value::Null);
    }

    #[tokio::test]
    async fn broken_roster_files_change_nothing() {
        let f = fixture();
        let file = json!({
            "format": "slotpilot.roster", "version": 1,
            "drivers": [{"name": "Anna", "short_name": "ANN"}, {"name": "", "short_name": "BBB"}],
            "cars": [],
        });
        let reply = f
            .call(
                Method::POST,
                "/api/roster/import",
                Some(json!({"roster": file})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.json(), json!({"error": "invalid_roster"}));
        let drivers = f.call(Method::GET, "/api/drivers", None).await.json();
        assert_eq!(drivers, json!([]));
    }

    #[tokio::test]
    async fn export_and_import_need_a_login() {
        let f = fixture();
        for (method, path) in [
            (Method::GET, "/api/roster/export.json"),
            (Method::GET, "/api/roster/export.csv"),
            (Method::POST, "/api/roster/import"),
        ] {
            let body = br#"{"roster": {}}"#.to_vec();
            let reply = f.send(method, path, false, "application/json", body).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
        }
    }
}
