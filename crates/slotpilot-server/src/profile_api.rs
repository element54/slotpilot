//! The JSON HTTP API for track and race profiles under `/api/tracks` and
//! `/api/races`. `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/profiles/`).
//!
//! A profile travels as `{"id": …, "profile": …}`, where `profile` is the
//! content of its file, exactly as `schemas/` describes it; requests send
//! just the file content. Race control and administrators may read every
//! profile and edit race profiles; track profiles describe the hardware,
//! so only administrators edit them. The service uses changed profiles at
//! once in setup, else at the next return to setup.
//!
//! `POST /api/tracks/import` and `/api/races/import` take a profile file
//! with the id to keep (from its file name): `{"id": …, "profile": …,
//! "replace": false}`. Without `replace`, an existing id is refused with
//! `profile_exists`, so the browser can ask whether to skip or replace it.
//!
//! The `uuid` of a profile says which one it is, on every installation. A
//! client only reads it: a new profile gets a new one and a changed one
//! keeps its own, whatever was sent. Only an import takes the file's, as the
//! same profile of another installation, unless another one here has it.
//!
//! A track profile may have a logo, a file of its own beside the profile
//! (`tracks/<id>.logo.<ext>`): `GET /api/tracks/{id}/logo` serves it to
//! everyone (race views are to show it), administrators replace (`PUT`) and
//! delete it, and track profiles carry its versioned address as `logo`.
//! `GET /api/tracks/{id}/export.json` gives the profile file with the logo
//! embedded, which an import stores as the logo again; a new track profile
//! made as a copy takes the original's logo with `?logo_from=<id>`.

use std::fmt::Write as _;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use slotpilot_store::photo_image::prepare;
use slotpilot_store::uuids::{Uuid, parse_uuid};
use slotpilot_store::{
    ForeignTrackLogo, ForeignTrackLogos, MAX_PHOTO_BYTES, Photo, PhotoError, ProfileDir,
    ProfileError, ProfileKind, Profiles, RaceProfile, Role, SaveError, TrackLogo, TrackProfile,
    is_safe_id,
};

use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{
    ApiError, ApiResult, ErrorCode, credential, large_bodies, login_check, same_origin_only,
};
use crate::app::{App, Chosen};
use crate::auth::Auth;
use crate::openapi::{NeedsLogin, RaceProfileFormat, TrackProfileFormat};
use crate::roster::photo_version;
use crate::roster_api::{photo_body, photo_error, photo_response};

/// The largest track profile file imported: room for a logo of the
/// largest size uploaded, Base64-encoded, and the profile.
const MAX_TRACK_IMPORT_BYTES: usize = MAX_PHOTO_BYTES / 3 * 4 + 1024 * 1024;

/// What the handlers need: the login check and the service state.
#[derive(Clone)]
pub struct ProfileState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: ProfileState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .layer(login_check(state.auth.clone()))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<ProfileState> {
    OpenApiRouter::new()
        .routes(routes!(list_tracks, create_track))
        // Room for a logo, Base64-encoded.
        .routes(large_bodies(
            routes!(import_track),
            TrackProfile::EDIT_ROLE,
            MAX_TRACK_IMPORT_BYTES,
        ))
        .routes(routes!(track, update_track, delete_track))
        .routes(routes!(export_track))
        // Room for the largest image; bigger ones are refused below.
        .routes(large_bodies(
            routes!(track_logo, upload_track_logo, delete_track_logo),
            Role::Admin,
            MAX_PHOTO_BYTES + 1,
        ))
        .routes(routes!(foreign_track_logo))
        .routes(routes!(list_races, create_race))
        .routes(routes!(import_race))
        .routes(routes!(race, update_race, delete_race))
}

/// What differs between track and race profiles.
trait Kind: Sized + Send + 'static {
    const KIND: ProfileKind;
    /// The least role that may create, change and delete profiles.
    const EDIT_ROLE: Role;
    fn parse(id: &str, json: &str) -> Result<Self, ProfileError>;
    fn id(&self) -> &str;
    fn set_id(&mut self, id: String);
    /// Leaves it to the store which UUID the profile gets.
    fn drop_uuid(&mut self);
    fn name(&self) -> &str;
    fn to_json(&self) -> String;
    fn all(profiles: Profiles) -> Vec<Self>;
    fn create(dir: &ProfileDir, profile: &Self) -> Result<Self, SaveError>;
    fn update(dir: &ProfileDir, profile: &Self) -> Result<Self, SaveError>;
    fn chosen(chosen: &Chosen) -> &str;
    /// Holds the profile to the rules only new input follows, which files
    /// written before them need not: `kept` is the profile it replaces,
    /// whose values may stay.
    fn check_new(&self, _kept: Option<&Self>) -> Result<(), ProfileError> {
        Ok(())
    }
    /// Where the profile's logo is served, for kinds with logos: `Some(None)`
    /// for a profile without one.
    fn logo(_dir: &ProfileDir, _id: &str) -> Option<Option<String>> {
        None
    }
    /// The logo an imported file carries, made ready to store (decoded,
    /// checked, scaled) before the profiles are locked; `None` without one.
    fn imported_logo(_file: &Value) -> Result<Option<Photo>, ApiError> {
        Ok(None)
    }
    /// The logo of the profile `id` as stored, read before the profiles
    /// are locked, e.g. for a copy; `None` without one.
    fn read_logo(_dir: &ProfileDir, _id: &str) -> Result<Option<Photo>, ApiError> {
        Ok(None)
    }
    /// Gives the profile `id` the logo, ready to store, or none: only
    /// writes, since the profiles are locked meanwhile.
    fn set_logo(_dir: &ProfileDir, _id: &str, _logo: Option<Photo>) -> Result<(), ApiError> {
        Ok(())
    }
}

impl Kind for TrackProfile {
    const KIND: ProfileKind = ProfileKind::Track;
    const EDIT_ROLE: Role = Role::Admin;
    fn parse(id: &str, json: &str) -> Result<Self, ProfileError> {
        TrackProfile::from_json(id, json)
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn set_id(&mut self, id: String) {
        self.id = id;
    }
    fn drop_uuid(&mut self) {
        self.uuid = None;
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn to_json(&self) -> String {
        TrackProfile::to_json(self)
    }
    fn all(profiles: Profiles) -> Vec<Self> {
        profiles.tracks
    }
    fn create(dir: &ProfileDir, profile: &Self) -> Result<Self, SaveError> {
        dir.create_track(profile)
    }
    fn update(dir: &ProfileDir, profile: &Self) -> Result<Self, SaveError> {
        dir.update_track(profile)
    }
    fn chosen(chosen: &Chosen) -> &str {
        &chosen.track
    }
    fn logo(dir: &ProfileDir, id: &str) -> Option<Option<String>> {
        Some(track_logo_url(dir, id))
    }
    fn imported_logo(file: &Value) -> Result<Option<Photo>, ApiError> {
        TrackProfile::exported_logo(&file.to_string())
            .map_err(|error| invalid_profile(&error))?
            .map(|bytes| {
                let (image_type, prepared) = prepare(&bytes).map_err(|_| {
                    ApiError::Code(ErrorCode::InvalidProfile)
                        .with_detail("logo: not an image of its type")
                })?;
                if prepared.len() > MAX_PHOTO_BYTES {
                    return Err(photo_error(PhotoError::TooLarge));
                }
                Ok(Photo {
                    image_type,
                    bytes: prepared.into_owned(),
                })
            })
            .transpose()
    }
    fn read_logo(dir: &ProfileDir, id: &str) -> Result<Option<Photo>, ApiError> {
        let owner = TrackLogo::of(id).ok_or(ApiError::Code(ErrorCode::BadRequest))?;
        dir.track_logos().read(owner).map_err(internal)
    }
    fn set_logo(dir: &ProfileDir, id: &str, logo: Option<Photo>) -> Result<(), ApiError> {
        let owner = TrackLogo::of(id).ok_or(ApiError::Code(ErrorCode::BadRequest))?;
        let logos = dir.track_logos();
        match logo {
            Some(logo) => logos.put(owner, &logo).map_err(internal),
            None => logos.remove(owner).map_err(internal),
        }
    }
}

/// Where the logo of the track profile `id` is served; `None` without one.
pub fn track_logo_url(dir: &ProfileDir, id: &str) -> Option<String> {
    let owner = TrackLogo::of(id)?;
    photo_version(&dir.track_logos(), owner).map(|version| logo_url(id, version))
}

/// Where the logo of the track of another installation `uuid` is served;
/// `None` without one.
pub fn foreign_track_logo_url(logos: &ForeignTrackLogos, uuid: Uuid) -> Option<String> {
    let version = photo_version(logos, ForeignTrackLogo(uuid))?;
    Some(format!("/api/foreign-tracks/{uuid}/logo?v={version}"))
}

/// Where the logo of the track profile `id` is served: the id
/// percent-encoded as a path segment, and the logo's version, which
/// changes with every new logo so browsers never show a cached old one.
fn logo_url(id: &str, version: u128) -> String {
    let mut segment = String::new();
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            segment.push(char::from(byte));
        } else {
            let _ = write!(segment, "%{byte:02X}");
        }
    }
    format!("/api/tracks/{segment}/logo?v={version}")
}

impl Kind for RaceProfile {
    const KIND: ProfileKind = ProfileKind::Race;
    const EDIT_ROLE: Role = Role::RaceControl;
    fn parse(id: &str, json: &str) -> Result<Self, ProfileError> {
        RaceProfile::from_json(id, json)
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn set_id(&mut self, id: String) {
        self.id = id;
    }
    fn drop_uuid(&mut self) {
        self.uuid = None;
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn to_json(&self) -> String {
        RaceProfile::to_json(self)
    }
    fn all(profiles: Profiles) -> Vec<Self> {
        profiles.races
    }
    fn create(dir: &ProfileDir, profile: &Self) -> Result<Self, SaveError> {
        dir.create_race(profile)
    }
    fn update(dir: &ProfileDir, profile: &Self) -> Result<Self, SaveError> {
        dir.update_race(profile)
    }
    fn chosen(chosen: &Chosen) -> &str {
        &chosen.race
    }
    fn check_new(&self, kept: Option<&Self>) -> Result<(), ProfileError> {
        self.penalties
            .check_new_names(kept.map(|kept| &kept.penalties))
    }
}

/// A profile with its id; `profile` is the file content. A track profile
/// also has `logo`, its logo's address or `null`.
#[derive(Debug, Serialize)]
struct ProfileDto {
    id: String,
    profile: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    logo: Option<Option<String>>,
}

fn dto<K: Kind>(profile: &K, dir: &ProfileDir) -> ProfileDto {
    ProfileDto {
        id: profile.id().to_owned(),
        // The file is JSON written by serde_json.
        profile: serde_json::from_str(&profile.to_json()).expect("profile files are JSON"),
        logo: K::logo(dir, profile.id()),
    }
}

/// The usable profile `id` of a kind.
fn find<K: Kind>(dir: &ProfileDir, id: &str) -> Result<K, ApiError> {
    K::all(dir.load())
        .into_iter()
        .find(|profile| profile.id() == id)
        .ok_or(ApiError::Code(ErrorCode::UnknownProfile))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// A profile refused, with the rule it breaks as the problem's `detail`.
fn invalid_profile(error: &ProfileError) -> ApiError {
    ApiError::Code(ErrorCode::InvalidProfile).with_detail(error.to_string())
}

fn parse<K: Kind>(id: &str, body: &Value) -> Result<K, ApiError> {
    K::parse(id, &body.to_string()).map_err(|error| invalid_profile(&error))
}

/// [`Kind::check_new`] against the stored profile `replaced`, if any.
fn check_new<K: Kind>(
    dir: &ProfileDir,
    profile: &K,
    replaced: Option<&str>,
) -> Result<(), ApiError> {
    let kept = replaced.and_then(|id| find::<K>(dir, id).ok());
    profile
        .check_new(kept.as_ref())
        .map_err(|error| invalid_profile(&error))
}

fn save_error(error: SaveError) -> ApiError {
    match error {
        // An id that cannot be a file name names no profile either.
        SaveError::NotFound | SaveError::InvalidId => ApiError::Code(ErrorCode::UnknownProfile),
        SaveError::Invalid(error) => invalid_profile(&error),
        SaveError::Exists => ApiError::Code(ErrorCode::ProfileExists),
        error => internal(error),
    }
}

/// Runs `work` where it may block (files), after checking that the login
/// has at least `role`.
async fn run<T: Send + 'static>(
    state: &ProfileState,
    headers: &HeaderMap,
    role: Role,
    work: impl FnOnce(&App) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let auth = state.auth.clone();
    let app = state.app.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require_role(token.as_deref(), role)?;
        work(&app)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// Every usable profile of a kind, sorted by name. Files that cannot be
/// read are left out, as when choosing a profile.
async fn list<K: Kind>(
    State(state): State<ProfileState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<ProfileDto>>> {
    run(&state, &headers, Role::RaceControl, |app| {
        let dir = app.profile_dir();
        let profiles = K::all(dir.load());
        Ok(Json(
            profiles.iter().map(|profile| dto(profile, dir)).collect(),
        ))
    })
    .await
}

async fn one<K: Kind>(
    State(state): State<ProfileState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<ProfileDto>> {
    run(&state, &headers, Role::RaceControl, move |app| {
        let dir = app.profile_dir();
        let profile: K = find(dir, &id)?;
        Ok(Json(dto(&profile, dir)))
    })
    .await
}

/// Creates a profile; its id is made from its name. With `logo_from`, it
/// gets the logo of that profile.
async fn create<K: Kind>(
    State(state): State<ProfileState>,
    headers: HeaderMap,
    logo_from: Option<String>,
    body: Result<Json<Value>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ProfileDto>)> {
    let Json(body) = body?;
    if logo_from.as_deref().is_some_and(|id| !is_safe_id(id)) {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    run(&state, &headers, K::EDIT_ROLE, move |app| {
        let mut profile: K = parse("new", &body)?;
        profile.drop_uuid();
        let logo = match &logo_from {
            Some(from) => Some(K::read_logo(app.profile_dir(), from)?),
            None => None,
        };
        app.change_profiles(|dir, _| {
            check_new(dir, &profile, None)?;
            profile.set_id(dir.free_id(K::KIND, profile.name()));
            let created = K::create(dir, &profile).map_err(save_error)?;
            if let Some(logo) = logo {
                K::set_logo(dir, created.id(), logo)?;
            }
            Ok((StatusCode::CREATED, Json(dto(&created, dir))))
        })
    })
    .await
}

async fn update<K: Kind>(
    State(state): State<ProfileState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<Value>, JsonRejection>,
) -> ApiResult<Json<ProfileDto>> {
    let Json(body) = body?;
    run(&state, &headers, K::EDIT_ROLE, move |app| {
        let mut profile: K = parse(&id, &body)?;
        profile.drop_uuid();
        app.change_profiles(|dir, _| {
            check_new(dir, &profile, Some(profile.id()))?;
            let updated = K::update(dir, &profile).map_err(save_error)?;
            Ok(Json(dto(&updated, dir)))
        })
    })
    .await
}

/// A profile file to import under the id it had.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportBody {
    id: String,
    profile: Value,
    /// Replace the profile with this id; else an existing id is refused.
    #[serde(default)]
    replace: bool,
}

/// Imports a profile file under its own id, as a new profile or, if asked
/// to, replacing the one with that id.
async fn import<K: Kind>(
    State(state): State<ProfileState>,
    headers: HeaderMap,
    body: Result<Json<ImportBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ProfileDto>)> {
    let Json(body) = body?;
    run(&state, &headers, K::EDIT_ROLE, move |app| {
        if !is_safe_id(&body.id) {
            return Err(ApiError::Code(ErrorCode::BadRequest));
        }
        let profile: K = parse(&body.id, &body.profile)?;
        let logo = K::imported_logo(&body.profile)?;
        app.change_profiles(|dir, _| {
            check_new(dir, &profile, body.replace.then_some(profile.id()))?;
            let (status, saved) = if body.replace {
                (StatusCode::OK, K::update(dir, &profile))
            } else {
                (StatusCode::CREATED, K::create(dir, &profile))
            };
            let saved = saved.map_err(save_error)?;
            K::set_logo(dir, saved.id(), logo)?;
            Ok((status, Json(dto(&saved, dir))))
        })
    })
    .await
}

/// Deletes a profile, unless it is chosen or the last usable one.
async fn delete<K: Kind>(
    State(state): State<ProfileState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    run(&state, &headers, K::EDIT_ROLE, move |app| {
        app.change_profiles(|dir, chosen| {
            if K::chosen(chosen) == id {
                return Err(ApiError::Code(ErrorCode::ProfileInUse));
            }
            let usable = K::all(dir.load());
            if usable.len() <= 1 && usable.iter().any(|profile| profile.id() == id) {
                return Err(ApiError::Code(ErrorCode::LastProfile));
            }
            dir.delete(K::KIND, &id).map_err(save_error)?;
            Ok(StatusCode::NO_CONTENT)
        })
    })
    .await
}

/// A track profile with its id.
#[derive(ToSchema)]
#[allow(dead_code)]
struct SavedTrackProfile {
    /// The profile's id: its file name without `.json`.
    id: String,
    /// The profile's file content.
    profile: TrackProfileFormat,
    /// Where the track's logo is served, with a version that changes with
    /// every new logo; `null` without a logo.
    #[schema(required = true)]
    logo: Option<String>,
}

/// What a new track profile takes along.
#[derive(Debug, Deserialize)]
struct CreateTrackQuery {
    logo_from: Option<String>,
}

/// A track profile file to import under the id it had.
#[derive(ToSchema)]
#[allow(dead_code)]
struct TrackProfileImport {
    /// The id to keep, from the file name: letters, digits, `-` and `_`.
    id: String,
    /// The file content.
    profile: TrackProfileFormat,
    /// Replace the profile with this id; else an existing id is refused.
    #[schema(default = false, required = false)]
    replace: bool,
}

/// List track profiles
///
/// Every usable track profile, sorted by name; files that cannot be read are left
/// out.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/tracks",
    tag = "profiles",
    operation_id = "listTrackProfiles",
    extensions(("x-stability" = json!("stable"))),
    responses(
        (status = OK, description = "Every usable track profile", body = Vec<SavedTrackProfile>),
        NeedsLogin,
    )
)]
async fn list_tracks(
    state: State<ProfileState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<ProfileDto>>> {
    list::<TrackProfile>(state, headers).await
}

/// Read a track profile
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}",
    tag = "profiles",
    operation_id = "getTrackProfile",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = String, Path, description = "The profile's id")),
    responses(
        (status = OK, description = "The track profile", body = SavedTrackProfile),
        (status = NOT_FOUND, description = "No usable track profile with that id (`unknown_profile`)"),
        NeedsLogin,
    )
)]
async fn track(
    state: State<ProfileState>,
    headers: HeaderMap,
    id: Path<String>,
) -> ApiResult<Json<ProfileDto>> {
    one::<TrackProfile>(state, headers, id).await
}

/// Create a track profile
///
/// Its id is made from its name. Track profiles describe the hardware, so only administrators edit them.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/tracks",
    tag = "profiles",
    operation_id = "createTrackProfile",
    extensions(("x-stability" = json!("stable"))),
    params(("logo_from" = Option<String>, Query, description = "The id of a track profile \
                                                               whose logo the new one gets, \
                                                               e.g. when copying it")),
    request_body(content = TrackProfileFormat, description = "The profile's file content"),
    responses(
        (status = CREATED, description = "The new track profile", body = SavedTrackProfile),
        (status = BAD_REQUEST, description = "Not JSON or a `logo_from` that cannot be an id \
                                              (`bad_request`), or not a valid track profile \
                                              (`invalid_profile`)"),
        NeedsLogin,
    )
)]
async fn create_track(
    state: State<ProfileState>,
    headers: HeaderMap,
    Query(query): Query<CreateTrackQuery>,
    body: Result<Json<Value>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ProfileDto>)> {
    create::<TrackProfile>(state, headers, query.logo_from, body).await
}

/// Change a track profile
///
/// The service uses it at once in setup, else at the next return to
/// setup. Track profiles describe the hardware, so only administrators edit them.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/tracks/{id}",
    tag = "profiles",
    operation_id = "updateTrackProfile",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = String, Path, description = "The profile's id")),
    request_body(content = TrackProfileFormat, description = "The profile's file content"),
    responses(
        (status = OK, description = "The track profile as saved", body = SavedTrackProfile),
        (status = BAD_REQUEST, description = "Not JSON (`bad_request`), or not a valid track profile \
                                              (`invalid_profile`)"),
        (status = NOT_FOUND, description = "No track profile with that id (`unknown_profile`)"),
        NeedsLogin,
    )
)]
async fn update_track(
    state: State<ProfileState>,
    headers: HeaderMap,
    id: Path<String>,
    body: Result<Json<Value>, JsonRejection>,
) -> ApiResult<Json<ProfileDto>> {
    update::<TrackProfile>(state, headers, id, body).await
}

/// Import a track profile
///
/// A profile file under the id it had, as a new profile or, with
/// `replace`, replacing the one with that id. A logo in the file (`logo`,
/// as a download carries it) is stored as an uploaded one; replacing a
/// profile with a file without a logo deletes its logo.
///
/// The profile takes the `uuid` of the file, as the same track on another
/// installation. Where another track profile here has it already, a new
/// profile gets a new one, as a copy, and a replaced one keeps its own; a
/// file without one changes nothing about it. Track profiles describe the hardware, so only administrators edit them.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/tracks/import",
    tag = "profiles",
    operation_id = "importTrackProfile",
    extensions(("x-stability" = json!("stable"))),
    request_body = TrackProfileImport,
    responses(
        (status = OK, description = "Replaced", body = SavedTrackProfile),
        (status = CREATED, description = "Created", body = SavedTrackProfile),
        (status = BAD_REQUEST, description = "Not the expected JSON or an id that cannot be a \
                                              file name (`bad_request`), or not a valid \
                                              track profile or its logo no image \
                                              of its type (`invalid_profile`)"),
        (status = NOT_FOUND, description = "No track profile with that id to replace \
                                            (`unknown_profile`)"),
        (status = CONFLICT, description = "A track profile with that id exists, and `replace` is not \
                                           set (`profile_exists`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than a profile with the largest \
                                                    logo (`too_large`)"),
        NeedsLogin,
    )
)]
async fn import_track(
    state: State<ProfileState>,
    headers: HeaderMap,
    body: Result<Json<ImportBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ProfileDto>)> {
    import::<TrackProfile>(state, headers, body).await
}

/// Delete a track profile
///
/// Not the chosen one, nor the last usable one. Track profiles describe the hardware, so only administrators edit them.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/tracks/{id}",
    tag = "profiles",
    operation_id = "deleteTrackProfile",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = String, Path, description = "The profile's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No track profile with that id (`unknown_profile`)"),
        (status = CONFLICT, description = "The chosen profile (`profile_in_use`) or the last \
                                           usable one (`last_profile`)"),
        NeedsLogin,
    )
)]
async fn delete_track(
    state: State<ProfileState>,
    headers: HeaderMap,
    id: Path<String>,
) -> ApiResult<StatusCode> {
    delete::<TrackProfile>(state, headers, id).await
}

/// Download a track profile
///
/// The profile's file with its logo embedded (`logo`), if it has one, as
/// the import takes it.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/export.json",
    tag = "profiles",
    operation_id = "exportTrackProfile",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The profile's id")),
    responses(
        (status = OK, description = "The file, to download", content_type = "application/json",
         body = TrackProfileFormat,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No usable track profile with that id (`unknown_profile`)"),
        NeedsLogin,
    )
)]
async fn export_track(
    State(state): State<ProfileState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    run(&state, &headers, Role::RaceControl, move |app| {
        let dir = app.profile_dir();
        let profile: TrackProfile = find(dir, &id)?;
        let logo = match TrackLogo::of(&id) {
            Some(owner) => dir.track_logos().read(owner).map_err(internal)?,
            None => None,
        };
        let mut response = profile.to_export_json(logo.as_ref()).into_response();
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        // Ids that are no plain text go without a name; browsers name the
        // file themselves.
        if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{id}.json\"")) {
            headers.insert(header::CONTENT_DISPOSITION, value);
        }
        Ok(response)
    })
    .await
}

/// A track profile's logo
///
/// For everyone, since race views are to show it without a login. The
/// address the profile's `logo` gives carries a version, so it may be
/// cached.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/tracks/{id}/logo",
    tag = "profiles",
    operation_id = "getTrackLogo",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The profile's id"),
        ("v" = Option<String>, Query, description = "The logo's version, as the profile's \
                                                     `logo` gives it; ignored"),
    ),
    responses(
        (status = OK, description = "The logo; an SVG image with a `Content-Security-Policy` \
                                       that keeps it from running or loading anything",
         content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))),
        (status = NOT_FOUND, description = "No such track profile, or no logo \
                                            (`unknown_profile`)"),
    )
)]
async fn track_logo(State(state): State<ProfileState>, Path(id): Path<String>) -> Response {
    let app = state.app.clone();
    let logo = tokio::task::spawn_blocking(move || match TrackLogo::of(&id) {
        Some(owner) => app.profile_dir().track_logos().read(owner),
        None => Ok(None),
    })
    .await;
    photo_response(logo, ErrorCode::UnknownProfile)
}

/// The logo of a track of another installation
///
/// Of a track without a profile here that came with the package of a
/// series, by the UUID a race day (`foreign_track`) or a result
/// (`track.uuid`) names it by. For everyone, as that of a track profile.
/// The `track_logo` of a result and of a race evening gives this address
/// with a version, so it may be cached.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/foreign-tracks/{uuid}/logo",
    tag = "profiles",
    operation_id = "getForeignTrackLogo",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("uuid" = String, Path, description = "The track's UUID"),
        ("v" = Option<String>, Query, description = "The logo's version, as `track_logo` gives \
                                                     it; ignored"),
    ),
    responses(
        (status = OK, description = "The logo; an SVG image with a `Content-Security-Policy` \
                                       that keeps it from running or loading anything",
         content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))),
        (status = NOT_FOUND, description = "No such track known here, or no logo \
                                            (`unknown_track`)"),
    )
)]
async fn foreign_track_logo(
    State(state): State<ProfileState>,
    Path(uuid): Path<String>,
) -> Response {
    let app = state.app.clone();
    let logo = tokio::task::spawn_blocking(move || match parse_uuid(&uuid) {
        Some(uuid) => {
            let logos = app.roster().photos().foreign_tracks();
            logos.read(ForeignTrackLogo(uuid))
        }
        None => Ok(None),
    })
    .await;
    photo_response(logo, ErrorCode::UnknownTrack)
}

/// Replace a track profile's logo
///
/// The request body is the image, as for a driver's photo: JPEG, PNG, WebP
/// or SVG, up to 25 MiB, stored upright, without metadata and at most 1024
/// pixels wide and high, or as SVG with only what draws. Track profiles
/// describe the hardware, so only administrators edit them.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/tracks/{id}/logo",
    tag = "profiles",
    operation_id = "uploadTrackLogo",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The profile's id")),
    request_body(
        description = "The image",
        content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))
    ),
    responses(
        (status = OK, description = "The track profile with the new logo", body = SavedTrackProfile),
        (status = NOT_FOUND, description = "No usable track profile with that id \
                                            (`unknown_profile`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 25 MiB (`photo_too_large`)"),
        (status = UNSUPPORTED_MEDIA_TYPE, description = "No JPEG, PNG, WebP or SVG image the \
                                                         service can read \
                                                         (`unsupported_photo`), or an SVG \
                                                         image it cannot make safe \
                                                         (`invalid_svg`)"),
        NeedsLogin,
    )
)]
async fn upload_track_logo(
    State(state): State<ProfileState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<Json<ProfileDto>> {
    let body = photo_body(body)?;
    run(&state, &headers, Role::Admin, move |app| {
        let dir = app.profile_dir();
        let profile: TrackProfile = find(dir, &id)?;
        let owner = TrackLogo::of(&id).ok_or(ApiError::Code(ErrorCode::UnknownProfile))?;
        dir.track_logos().save(owner, &body).map_err(photo_error)?;
        app.track_logos_changed();
        Ok(Json(dto(&profile, dir)))
    })
    .await
}

/// Delete a track profile's logo
///
/// Track profiles describe the hardware, so only administrators edit them.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/tracks/{id}/logo",
    tag = "profiles",
    operation_id = "deleteTrackLogo",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The profile's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted, or there was none"),
        (status = NOT_FOUND, description = "No usable track profile with that id \
                                            (`unknown_profile`)"),
        NeedsLogin,
    )
)]
async fn delete_track_logo(
    State(state): State<ProfileState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    run(&state, &headers, Role::Admin, move |app| {
        let dir = app.profile_dir();
        let _: TrackProfile = find(dir, &id)?;
        let owner = TrackLogo::of(&id).ok_or(ApiError::Code(ErrorCode::UnknownProfile))?;
        dir.track_logos().remove(owner).map_err(internal)?;
        app.track_logos_changed();
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// A race profile with its id.
#[derive(ToSchema)]
#[allow(dead_code)]
struct SavedRaceProfile {
    /// The profile's id: its file name without `.json`.
    id: String,
    /// The profile's file content.
    profile: RaceProfileFormat,
}

/// A race profile file to import under the id it had.
#[derive(ToSchema)]
#[allow(dead_code)]
struct RaceProfileImport {
    /// The id to keep, from the file name: letters, digits, `-` and `_`.
    id: String,
    /// The file content.
    profile: RaceProfileFormat,
    /// Replace the profile with this id; else an existing id is refused.
    #[schema(default = false, required = false)]
    replace: bool,
}

/// List race profiles
///
/// Every usable race profile, sorted by name; files that cannot be read are left
/// out.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/races",
    tag = "profiles",
    operation_id = "listRaceProfiles",
    extensions(("x-stability" = json!("stable"))),
    responses(
        (status = OK, description = "Every usable race profile", body = Vec<SavedRaceProfile>),
        NeedsLogin,
    )
)]
async fn list_races(
    state: State<ProfileState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<ProfileDto>>> {
    list::<RaceProfile>(state, headers).await
}

/// Read a race profile
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/races/{id}",
    tag = "profiles",
    operation_id = "getRaceProfile",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = String, Path, description = "The profile's id")),
    responses(
        (status = OK, description = "The race profile", body = SavedRaceProfile),
        (status = NOT_FOUND, description = "No usable race profile with that id (`unknown_profile`)"),
        NeedsLogin,
    )
)]
async fn race(
    state: State<ProfileState>,
    headers: HeaderMap,
    id: Path<String>,
) -> ApiResult<Json<ProfileDto>> {
    one::<RaceProfile>(state, headers, id).await
}

/// Create a race profile
///
/// Its id is made from its name.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/races",
    tag = "profiles",
    operation_id = "createRaceProfile",
    extensions(("x-stability" = json!("stable"))),
    request_body(content = RaceProfileFormat, description = "The profile's file content"),
    responses(
        (status = CREATED, description = "The new race profile", body = SavedRaceProfile),
        (status = BAD_REQUEST, description = "Not JSON (`bad_request`), or not a valid race profile \
                                              (`invalid_profile`)"),
        NeedsLogin,
    )
)]
async fn create_race(
    state: State<ProfileState>,
    headers: HeaderMap,
    body: Result<Json<Value>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ProfileDto>)> {
    create::<RaceProfile>(state, headers, None, body).await
}

/// Change a race profile
///
/// The service uses it at once in setup, else at the next return to
/// setup.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/races/{id}",
    tag = "profiles",
    operation_id = "updateRaceProfile",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = String, Path, description = "The profile's id")),
    request_body(content = RaceProfileFormat, description = "The profile's file content"),
    responses(
        (status = OK, description = "The race profile as saved", body = SavedRaceProfile),
        (status = BAD_REQUEST, description = "Not JSON (`bad_request`), or not a valid race profile \
                                              (`invalid_profile`)"),
        (status = NOT_FOUND, description = "No race profile with that id (`unknown_profile`)"),
        NeedsLogin,
    )
)]
async fn update_race(
    state: State<ProfileState>,
    headers: HeaderMap,
    id: Path<String>,
    body: Result<Json<Value>, JsonRejection>,
) -> ApiResult<Json<ProfileDto>> {
    update::<RaceProfile>(state, headers, id, body).await
}

/// Import a race profile
///
/// A profile file under the id it had, as a new profile or, with
/// `replace`, replacing the one with that id.
///
/// The profile takes the `uuid` of the file, as the same profile on another
/// installation. Where another race profile here has it already, a new
/// profile gets a new one, as a copy, and a replaced one keeps its own; a
/// file without one changes nothing about it.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/races/import",
    tag = "profiles",
    operation_id = "importRaceProfile",
    extensions(("x-stability" = json!("stable"))),
    request_body = RaceProfileImport,
    responses(
        (status = OK, description = "Replaced", body = SavedRaceProfile),
        (status = CREATED, description = "Created", body = SavedRaceProfile),
        (status = BAD_REQUEST, description = "Not the expected JSON or an id that cannot be a \
                                              file name (`bad_request`), or not a valid \
                                              race profile (`invalid_profile`)"),
        (status = NOT_FOUND, description = "No race profile with that id to replace \
                                            (`unknown_profile`)"),
        (status = CONFLICT, description = "A race profile with that id exists, and `replace` is not \
                                           set (`profile_exists`)"),
        NeedsLogin,
    )
)]
async fn import_race(
    state: State<ProfileState>,
    headers: HeaderMap,
    body: Result<Json<ImportBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ProfileDto>)> {
    import::<RaceProfile>(state, headers, body).await
}

/// Delete a race profile
///
/// Not the chosen one, nor the last usable one.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/races/{id}",
    tag = "profiles",
    operation_id = "deleteRaceProfile",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = String, Path, description = "The profile's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No race profile with that id (`unknown_profile`)"),
        (status = CONFLICT, description = "The chosen profile (`profile_in_use`) or the last \
                                           usable one (`last_profile`)"),
        NeedsLogin,
    )
)]
async fn delete_race(
    state: State<ProfileState>,
    headers: HeaderMap,
    id: Path<String>,
) -> ApiResult<StatusCode> {
    delete::<RaceProfile>(state, headers, id).await
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};

    use axum::Router;
    use axum::body::Body;

    use axum::http::{Method, header};
    use serde_json::json;
    use slotpilot_store::Database;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::roster::tests::PNG;
    use crate::test_support;
    use slotpilot_core::MAX_PENALTY_NAME_CHARS;
    use slotpilot_store::ImageType;

    use crate::app::tests::{app, snapshot, status as live_status};

    struct Fixture {
        service: Router,
        app: App,
        admin: String,
        race_control: String,
        folder: TempDir,
    }

    fn fixture() -> Fixture {
        let (app, _events, folder) = app();
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", IpAddr::V4(Ipv4Addr::LOCALHOST))
            .unwrap()
            .token;
        let (service, _) = router(ProfileState {
            auth,
            app: app.clone(),
        })
        .split_for_parts();
        Fixture {
            service,
            app,
            admin,
            race_control,
            folder,
        }
    }

    struct Reply {
        status: StatusCode,
        json: Value,
    }

    /// Who sends a request.
    enum As<'a> {
        Nobody,
        User(&'a str),
    }

    impl Fixture {
        async fn send(
            &self,
            who: As<'_>,
            method: Method,
            path: &str,
            body: Option<Value>,
        ) -> Reply {
            let token = match who {
                As::Nobody => None,
                As::User(token) => Some(token),
            };
            let (status, json) = test_support::call(&self.service, method, path, token, body).await;
            Reply { status, json }
        }

        /// A request by the administrator.
        async fn admin(&self, method: Method, path: &str, body: Option<Value>) -> Reply {
            self.send(As::User(&self.admin), method, path, body).await
        }

        /// A request by race control.
        async fn staff(&self, method: Method, path: &str, body: Option<Value>) -> Reply {
            self.send(As::User(&self.race_control), method, path, body)
                .await
        }

        /// A request with a raw body and the whole answer.
        async fn raw(
            &self,
            who: As<'_>,
            method: Method,
            path: &str,
            body: &[u8],
        ) -> test_support::Reply {
            let token = match who {
                As::Nobody => None,
                As::User(token) => Some(token),
            };
            let request = test_support::request(method, path, token)
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .body(Body::from(body.to_vec()))
                .unwrap();
            test_support::send(&self.service, request).await
        }
    }

    /// `PNG`, Base64-encoded.
    const PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";

    const SVG: &[u8] =
        br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><circle r="4"/></svg>"#;

    #[tokio::test]
    async fn imports_and_logos_are_refused_before_their_body_is_read() {
        let f = fixture();
        for (method, path, content_type) in [
            (Method::POST, "/api/tracks/import", "application/json"),
            (Method::PUT, "/api/tracks/home/logo", "image/png"),
        ] {
            test_support::assert_refused_unread(
                &f.service,
                method.clone(),
                path,
                test_support::Login::None,
                content_type,
                ErrorCode::Unauthorized,
            )
            .await;
            // Track profiles are for administrators only.
            test_support::assert_refused_unread(
                &f.service,
                method,
                path,
                test_support::Login::Cookie(&f.race_control),
                content_type,
                ErrorCode::Forbidden,
            )
            .await;
        }
    }

    #[tokio::test]
    async fn answers_match_the_specification() {
        use crate::openapi::assert_matches;
        let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
        let list = |name: &str| json!({"type": "array", "items": schema(name)});
        let f = fixture();
        assert_matches(schema("TrackProfile"), &track("Home"));
        let created = f
            .admin(Method::POST, "/api/tracks", Some(track("Home")))
            .await;
        assert_eq!(created.status, StatusCode::CREATED);
        assert_matches(schema("SavedTrackProfile"), &created.json);
        let tracks = f.staff(Method::GET, "/api/tracks", None).await.json;
        assert_matches(list("SavedTrackProfile"), &tracks);
        let races = f.staff(Method::GET, "/api/races", None).await.json;
        assert_matches(list("SavedRaceProfile"), &races);
        let import = json!({"id": "copy", "profile": races[0]["profile"]});
        assert_matches(schema("RaceProfileImport"), &import);
        let imported = f
            .staff(Method::POST, "/api/races/import", Some(import))
            .await;
        assert_eq!(imported.status, StatusCode::CREATED);
        assert_matches(schema("SavedRaceProfile"), &imported.json);

        let uploaded = f
            .raw(
                As::User(&f.admin),
                Method::PUT,
                "/api/tracks/standard/logo",
                PNG,
            )
            .await;
        assert_matches(schema("SavedTrackProfile"), &uploaded.json());
        let tracks = f.staff(Method::GET, "/api/tracks", None).await.json;
        let standard = tracks
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == "standard");
        assert!(standard.unwrap()["logo"].is_string(), "{tracks}");
        assert_matches(list("SavedTrackProfile"), &tracks);
        let exported = f
            .raw(
                As::User(&f.race_control),
                Method::GET,
                "/api/tracks/standard/export.json",
                b"",
            )
            .await;
        assert_matches(schema("TrackProfile"), &exported.json());
        let import = json!({"id": "logo", "profile": exported.json()});
        assert_matches(schema("TrackProfileImport"), &import);
        let imported = f
            .admin(Method::POST, "/api/tracks/import", Some(import))
            .await;
        assert_eq!(imported.status, StatusCode::CREATED);
        assert_matches(schema("SavedTrackProfile"), &imported.json);
    }

    #[tokio::test]
    async fn track_logos_are_uploaded_by_administrators_and_shown_to_everyone() {
        let f = fixture();
        let path = "/api/tracks/standard/logo";
        let reply = f.raw(As::Nobody, Method::PUT, path, PNG).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f
            .raw(As::User(&f.race_control), Method::PUT, path, PNG)
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
        let reply = f
            .raw(As::User(&f.admin), Method::PUT, path, b"GIF89a")
            .await;
        assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(
            reply.json(),
            test_support::problem_named("unsupported_photo")
        );
        let reply = f
            .raw(
                As::User(&f.admin),
                Method::PUT,
                "/api/tracks/nope/logo",
                PNG,
            )
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), test_support::problem_named("unknown_profile"));
        let reply = f
            .raw(As::User(&f.admin), Method::GET, "/api/tracks/standard", b"")
            .await;
        assert_eq!(reply.json()["logo"], Value::Null);

        let reply = f.raw(As::User(&f.admin), Method::PUT, path, PNG).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json()["id"], "standard");
        let logo = reply.json()["logo"].as_str().unwrap().to_owned();
        assert!(logo.starts_with("/api/tracks/standard/logo?v="), "{logo}");
        assert!(f.folder.path().join("tracks/standard.logo.png").is_file());
        let reply = f.staff(Method::GET, "/api/tracks/standard", None).await;
        assert_eq!(reply.json["logo"], logo.as_str());
        // The profile file itself holds no logo.
        assert!(reply.json["profile"].get("logo").is_none());

        // Shown without a login, as drivers' photos.
        let reply = f.raw(As::Nobody, Method::GET, &logo, b"").await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.headers[header::CONTENT_TYPE], "image/png");
        assert_eq!(reply.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert!(!reply.headers.contains_key(header::CONTENT_SECURITY_POLICY));
        assert_eq!(reply.bytes, PNG);

        // A drawing is made safe and served with a strict policy.
        let reply = f.raw(As::User(&f.admin), Method::PUT, path, SVG).await;
        assert_eq!(reply.status, StatusCode::OK);
        let reply = f.raw(As::Nobody, Method::GET, path, b"").await;
        assert_eq!(reply.headers[header::CONTENT_TYPE], "image/svg+xml");
        let policy = reply.headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(policy.starts_with("default-src 'none'"), "{policy}");
        assert_eq!(
            String::from_utf8(reply.bytes.to_vec()).unwrap(),
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"4\"/></svg>\n"
        );
        assert!(!f.folder.path().join("tracks/standard.logo.png").exists());

        let reply = f
            .raw(As::User(&f.race_control), Method::DELETE, path, b"")
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
        let reply = f.raw(As::User(&f.admin), Method::DELETE, path, b"").await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = f.raw(As::Nobody, Method::GET, path, b"").await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), test_support::problem_named("unknown_profile"));
        let reply = f
            .raw(
                As::User(&f.admin),
                Method::DELETE,
                "/api/tracks/nope/logo",
                b"",
            )
            .await;
        assert_eq!(reply.json(), test_support::problem_named("unknown_profile"));
    }

    #[tokio::test]
    async fn race_views_get_the_logo_of_the_chosen_track_also_once_it_changes() {
        let f = fixture();
        let shown = || {
            let snapshot: Value = serde_json::from_str(&f.app.snapshot_json()).unwrap();
            snapshot["track"]["logo"].clone()
        };
        assert_eq!(shown(), Value::Null);
        // During a run too: a logo decides nothing.
        f.app
            .handle(r#"{"type":"start"}"#, Some(Role::RaceControl))
            .unwrap();
        let path = "/api/tracks/standard/logo";
        let reply = f.raw(As::User(&f.admin), Method::PUT, path, PNG).await;
        assert_eq!(shown(), reply.json()["logo"]);
        assert!(shown().as_str().unwrap().contains("?v="));
        f.raw(As::User(&f.admin), Method::DELETE, path, b"").await;
        assert_eq!(shown(), Value::Null);
    }

    #[tokio::test]
    async fn ids_with_spaces_have_their_logo_at_an_encoded_address() {
        let f = fixture();
        let body = json!({"id": "home track", "profile": track("Home")});
        f.admin(Method::POST, "/api/tracks/import", Some(body))
            .await;
        let reply = f
            .raw(
                As::User(&f.admin),
                Method::PUT,
                "/api/tracks/home%20track/logo",
                PNG,
            )
            .await;
        let logo = reply.json()["logo"].as_str().unwrap().to_owned();
        assert!(
            logo.starts_with("/api/tracks/home%20track/logo?v="),
            "{logo}"
        );
        let reply = f.raw(As::Nobody, Method::GET, &logo, b"").await;
        assert_eq!(reply.bytes, PNG);
    }

    #[test]
    fn a_logo_is_made_ready_before_the_profiles_are_locked_and_only_written_then() {
        let f = fixture();
        let (folder, dir) = (&f.folder, f.app.profile_dir());
        // Made ready (decoded, checked) while reading the file ...
        let png = Photo {
            image_type: ImageType::Png,
            bytes: PNG.to_vec(),
        };
        let profile: TrackProfile = find(dir, "standard").unwrap();
        let file: Value = serde_json::from_str(&profile.to_export_json(Some(&png))).unwrap();
        let logo = TrackProfile::imported_logo(&file).unwrap().unwrap();
        assert_eq!(logo.image_type, ImageType::Png);
        // ... so that storing it, with the profiles locked, only writes.
        let unchecked = Photo {
            image_type: ImageType::Png,
            bytes: b"not decoded again".to_vec(),
        };
        TrackProfile::set_logo(dir, "standard", Some(unchecked)).unwrap();
        assert_eq!(
            std::fs::read(folder.path().join("tracks/standard.logo.png")).unwrap(),
            b"not decoded again"
        );
        let read = TrackProfile::read_logo(dir, "standard").unwrap().unwrap();
        assert_eq!(read.bytes, b"not decoded again");
        assert!(TrackProfile::read_logo(dir, "other").unwrap().is_none());
    }

    #[tokio::test]
    async fn deleting_a_track_profile_deletes_its_logo_and_a_copy_takes_it_along() {
        let f = fixture();
        f.raw(
            As::User(&f.admin),
            Method::PUT,
            "/api/tracks/standard/logo",
            PNG,
        )
        .await;
        let reply = f
            .admin(
                Method::POST,
                "/api/tracks?logo_from=standard",
                Some(track("Copy")),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED);
        assert_eq!(reply.json["id"], "copy");
        assert!(reply.json["logo"].is_string(), "{}", reply.json);
        assert_eq!(
            std::fs::read(f.folder.path().join("tracks/copy.logo.png")).unwrap(),
            PNG
        );
        let reply = f
            .admin(
                Method::POST,
                "/api/tracks?logo_from=..%2Fx",
                Some(track("Other")),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);

        let reply = f.admin(Method::DELETE, "/api/tracks/copy", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        assert!(!f.folder.path().join("tracks/copy.logo.png").exists());
        assert!(f.folder.path().join("tracks/standard.logo.png").exists());
    }

    #[tokio::test]
    async fn the_old_kinds_of_the_cockpitxp_connectors_are_taken_and_never_given() {
        use crate::openapi::assert_matches;
        let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
        let f = fixture();
        // A profile file of 0.1.0.
        let old: Value = serde_json::from_str(include_str!(
            "../../slotpilot-store/tests/data/v0.1.0/tracks/club.json"
        ))
        .unwrap();
        assert_eq!(
            old["devices"][0]["connection"]["kind"],
            "legacy_arduino_due"
        );
        let given = |reply: &Value| {
            assert_matches(schema("SavedTrackProfile"), reply);
            assert_eq!(
                reply["profile"]["devices"][0]["connection"]["kind"],
                "cockpitxp_arduino_due"
            );
        };

        let import = json!({"id": "club", "profile": old});
        assert_matches(schema("TrackProfileImport"), &import);
        let reply = f
            .admin(Method::POST, "/api/tracks/import", Some(import))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json);
        given(&reply.json);

        assert_matches(schema("TrackProfile"), &old);
        let reply = f
            .admin(Method::PUT, "/api/tracks/club", Some(old.clone()))
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.json);
        given(&reply.json);
        let file = std::fs::read_to_string(f.folder.path().join("tracks/club.json")).unwrap();
        assert!(!file.contains("legacy"), "{file}");

        // A file an older version left is given with the new kind, but only
        // written when it is saved.
        let path = f.folder.path().join("tracks/older.json");
        std::fs::write(&path, old.to_string()).unwrap();
        f.staff(
            Method::POST,
            "/api/command",
            Some(json!({"type": "reload_profiles"})),
        )
        .await;
        let tracks = f.staff(Method::GET, "/api/tracks", None).await.json;
        let older = tracks
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == "older");
        given(older.expect("the older file is listed"));
        // Only a UUID is added to it.
        let mut file: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(file.as_object_mut().unwrap().remove("uuid").is_some());
        assert_eq!(file, old);
        let exported = f
            .raw(
                As::User(&f.admin),
                Method::GET,
                "/api/tracks/older/export.json",
                b"",
            )
            .await
            .json();
        assert_eq!(
            exported["devices"][0]["connection"]["kind"],
            "cockpitxp_arduino_due"
        );
    }

    #[tokio::test]
    async fn an_exported_track_profile_carries_its_logo_and_imports_with_it() {
        let f = fixture();
        let path = "/api/tracks/standard/export.json";
        let reply = f.raw(As::Nobody, Method::GET, path, b"").await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f
            .raw(As::User(&f.race_control), Method::GET, path, b"")
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert!(reply.json().get("logo").is_none(), "none without a logo");
        let reply = f
            .raw(
                As::User(&f.race_control),
                Method::GET,
                "/api/tracks/nope/export.json",
                b"",
            )
            .await;
        assert_eq!(reply.json(), test_support::problem_named("unknown_profile"));

        f.raw(
            As::User(&f.admin),
            Method::PUT,
            "/api/tracks/standard/logo",
            PNG,
        )
        .await;
        let reply = f
            .raw(As::User(&f.race_control), Method::GET, path, b"")
            .await;
        assert_eq!(reply.headers[header::CONTENT_TYPE], "application/json");
        assert_eq!(
            reply.headers[header::CONTENT_DISPOSITION],
            "attachment; filename=\"standard.json\""
        );
        let exported = reply.json();
        assert_eq!(
            exported["logo"],
            json!({"type": "image/png", "data": PNG_BASE64})
        );
        assert_eq!(exported["name"], "2 lanes");

        // Imported as a new profile: the logo becomes a file, the profile
        // file holds none.
        let body = json!({"id": "club", "profile": exported});
        let reply = f
            .admin(Method::POST, "/api/tracks/import", Some(body))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED);
        assert!(reply.json["logo"].is_string());
        assert!(reply.json["profile"].get("logo").is_none());
        assert_eq!(
            std::fs::read(f.folder.path().join("tracks/club.logo.png")).unwrap(),
            PNG
        );
        let file = std::fs::read_to_string(f.folder.path().join("tracks/club.json")).unwrap();
        assert!(!file.contains("logo"), "{file}");

        // Replaced by a file with a drawing, then by one without a logo.
        let mut svg = exported.clone();
        svg["logo"] = json!({
            "type": "image/svg+xml",
            "data": "PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=",
        });
        let body = json!({"id": "club", "profile": svg, "replace": true});
        let reply = f
            .admin(Method::POST, "/api/tracks/import", Some(body))
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert!(f.folder.path().join("tracks/club.logo.svg").is_file());
        assert!(!f.folder.path().join("tracks/club.logo.png").exists());
        let mut plain = exported.clone();
        plain.as_object_mut().unwrap().remove("logo");
        let body = json!({"id": "club", "profile": plain, "replace": true});
        let reply = f
            .admin(Method::POST, "/api/tracks/import", Some(body))
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json["logo"], Value::Null);
        assert!(!f.folder.path().join("tracks/club.logo.svg").exists());

        // A logo that is no image of its type makes the file invalid.
        let mut broken = exported;
        broken["logo"]["type"] = json!("image/jpeg");
        let body = json!({"id": "broken", "profile": broken});
        let reply = f
            .admin(Method::POST, "/api/tracks/import", Some(body))
            .await;
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
        let detail = reply.json["detail"].as_str().unwrap_or_default();
        assert!(detail.starts_with("logo: "), "{detail}");
        assert!(!f.folder.path().join("tracks/broken.json").exists());
    }

    fn track(name: &str) -> Value {
        json!({
            "format": "slotpilot.track",
            "version": 2,
            "name": name,
            "grid": "before_line",
            "devices": [
                {"id": "sim", "name": "Simulator", "main": true, "connection": {"kind": "simulator"}},
            ],
            "lanes": [
                {"name": "Inside", "color": "#22C55E", "min_lap_s": 1.25},
                {"color": "#eab308", "min_lap_s": 2.0},
                {"color": "#a855f7", "min_lap_s": 2.0},
            ],
        })
    }

    fn race(name: &str) -> Value {
        json!({
            "format": "slotpilot.race",
            "version": 1,
            "name": name,
            "mode": {"kind": "time", "duration_s": 90.0},
            "finish": "after_leader",
            "pause": {"running_lap": "restart", "race_clock": "stops"},
            "practice": {"ranking": "laps", "time_limit_s": 300.0},
            "qualifying": {
                "length": {"kind": "laps", "laps": 3},
                "format": "one_at_a_time",
                "lane": 2
            },
        })
    }

    #[tokio::test]
    async fn profiles_are_listed_with_their_file_content() {
        let f = fixture();
        let reply = f.staff(Method::GET, "/api/races", None).await;
        assert_eq!(reply.status, StatusCode::OK);
        let ids: Vec<_> = reply
            .json
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].clone())
            .collect();
        assert_eq!(
            ids,
            [json!("laps-10"), json!("time-5min"), json!("laps-50")]
        );
        assert_eq!(reply.json[0]["profile"]["format"], "slotpilot.race");
        assert_eq!(
            reply.json[0]["profile"]["mode"],
            json!({"kind": "laps", "laps": 10})
        );

        let reply = f.staff(Method::GET, "/api/tracks/standard", None).await;
        assert_eq!(reply.json["id"], "standard");
        assert_eq!(reply.json["profile"]["lanes"][0]["min_lap_s"], 1.5);
        let reply = f.staff(Method::GET, "/api/tracks/nope", None).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json, test_support::problem_named("unknown_profile"));
    }

    #[tokio::test]
    async fn race_control_creates_changes_and_deletes_race_profiles() {
        let f = fixture();
        let reply = f
            .staff(Method::POST, "/api/races", Some(race("Sprint 90 s")))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED);
        let uuid = reply.json["profile"]["uuid"].clone();
        let with_uuid = |mut profile: Value| {
            profile["uuid"] = uuid.clone();
            profile
        };
        assert_eq!(
            reply.json,
            json!({"id": "sprint-90-s", "profile": with_uuid(race("Sprint 90 s"))})
        );
        assert!(f.folder.path().join("races/sprint-90-s.json").is_file());
        // The same name again gets an id of its own.
        let reply = f
            .staff(Method::POST, "/api/races", Some(race("Sprint 90 s")))
            .await;
        assert_eq!(reply.json["id"], "sprint-90-s-2");

        let reply = f
            .staff(Method::PUT, "/api/races/sprint-90-s", Some(race("Sprint")))
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(
            reply.json,
            json!({"id": "sprint-90-s", "profile": with_uuid(race("Sprint"))})
        );

        let reply = f
            .staff(Method::DELETE, "/api/races/sprint-90-s", None)
            .await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        assert!(!f.folder.path().join("races/sprint-90-s.json").exists());
        let reply = f
            .staff(Method::DELETE, "/api/races/sprint-90-s", None)
            .await;
        assert_eq!(reply.json, test_support::problem_named("unknown_profile"));
        let reply = f
            .staff(Method::PUT, "/api/races/gone", Some(race("Gone")))
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn track_profiles_are_edited_by_administrators_only() {
        let f = fixture();
        let reply = f
            .staff(Method::POST, "/api/tracks", Some(track("Club")))
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
        assert_eq!(reply.json, test_support::problem_named("forbidden"));
        let reply = f
            .staff(Method::PUT, "/api/tracks/standard", Some(track("Club")))
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
        let reply = f.staff(Method::DELETE, "/api/tracks/standard", None).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);

        let reply = f
            .admin(Method::POST, "/api/tracks", Some(track("Club")))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED);
        assert_eq!(reply.json["id"], "club");
        // Colours are written in lower case.
        assert_eq!(reply.json["profile"]["lanes"][0]["color"], "#22c55e");
        let reply = f.admin(Method::DELETE, "/api/tracks/club", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn profiles_need_a_login() {
        let f = fixture();
        for (method, path, body) in [
            (Method::GET, "/api/tracks", None),
            (Method::GET, "/api/races/laps-10", None),
            (Method::POST, "/api/races", Some(race("X"))),
            (Method::PUT, "/api/races/laps-10", Some(race("X"))),
            (Method::DELETE, "/api/races/laps-50", None),
        ] {
            let reply = f.send(As::Nobody, method, path, body).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
        }
        assert!(f.folder.path().join("races/laps-50.json").exists());
    }

    #[tokio::test]
    async fn invalid_profiles_are_refused() {
        let f = fixture();
        let mut no_lanes = track("Empty");
        no_lanes["lanes"] = json!([]);
        let mut typo = race("Typo");
        typo["finnish"] = json!("each_driver");
        for (path, body) in [
            ("/api/tracks", no_lanes),
            ("/api/races", typo),
            ("/api/races", race(" ")),
            ("/api/races", track("A track")),
        ] {
            let reply = f.admin(Method::POST, path, Some(body)).await;
            assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{path}");
            assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
        }
        let reply = f
            .admin(Method::PUT, "/api/races/laps-10", Some(race("")))
            .await;
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
        let reply = f.admin(Method::POST, "/api/races", Some(json!("{"))).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn penalty_names_are_bounded_unless_the_profile_had_them() {
        let with_names = |name: &str, names: &[String]| {
            let mut profile = race(name);
            let catalog: Vec<_> = names
                .iter()
                .map(|name| json!({"name": name, "penalty": {"kind": "stop_and_go"}}))
                .collect();
            profile["penalties"] = json!({"catalog": catalog});
            profile
        };
        let f = fixture();
        let fits = "ä".repeat(MAX_PENALTY_NAME_CHARS);
        let too_long = "ä".repeat(MAX_PENALTY_NAME_CHARS + 1);
        let reply = f
            .staff(
                Method::POST,
                "/api/races",
                Some(with_names("Long", std::slice::from_ref(&too_long))),
            )
            .await;
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
        assert_eq!(
            reply.json["detail"],
            "penalties: catalog: a name has at most 60 characters"
        );
        let body =
            json!({"id": "long", "profile": with_names("Long", std::slice::from_ref(&too_long))});
        let reply = f.staff(Method::POST, "/api/races/import", Some(body)).await;
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
        let reply = f
            .staff(
                Method::POST,
                "/api/races",
                Some(with_names("Fits", std::slice::from_ref(&fits))),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED);

        // A file written before the limit: read, and its names may stay
        // when it is changed, but no other long one comes in.
        let old = "o".repeat(MAX_PENALTY_NAME_CHARS + 5);
        let file = with_names("Old", std::slice::from_ref(&old));
        std::fs::write(f.folder.path().join("races/old.json"), file.to_string()).unwrap();
        let reply = f.staff(Method::GET, "/api/races/old", None).await;
        assert_eq!(
            reply.json["profile"]["penalties"]["catalog"][0]["name"],
            json!(old)
        );
        let reply = f
            .staff(
                Method::PUT,
                "/api/races/old",
                Some(with_names("Old changed", &[old.clone(), fits.clone()])),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        let reply = f
            .staff(
                Method::PUT,
                "/api/races/old",
                Some(with_names("Old", &[old.clone(), too_long.clone()])),
            )
            .await;
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
        let body = json!({
            "id": "old", "profile": with_names("Old", std::slice::from_ref(&old)), "replace": true,
        });
        let reply = f.staff(Method::POST, "/api/races/import", Some(body)).await;
        assert_eq!(reply.status, StatusCode::OK);
        // Another profile does not inherit them.
        let reply = f
            .staff(
                Method::PUT,
                "/api/races/fits",
                Some(with_names("Fits", std::slice::from_ref(&old))),
            )
            .await;
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
    }

    #[tokio::test]
    async fn a_refused_profile_says_which_rule_it_breaks() {
        let f = fixture();
        let mut no_laps = race("No laps");
        no_laps["mode"] = json!({"kind": "laps", "laps": 0});
        let reply = f
            .admin(Method::POST, "/api/races", Some(no_laps.clone()))
            .await;
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
        assert_eq!(reply.json["detail"], "laps must be at least 1");
        let reply = f
            .admin(Method::PUT, "/api/races/laps-10", Some(no_laps))
            .await;
        assert_eq!(reply.json["detail"], "laps must be at least 1");
        let mut typo = race("Typo");
        typo["finnish"] = json!("each_driver");
        let reply = f.admin(Method::POST, "/api/races", Some(typo)).await;
        let detail = reply.json["detail"].as_str().unwrap_or_default();
        assert!(detail.contains("finnish"), "{detail}");
    }

    #[tokio::test]
    async fn ids_outside_the_profile_folder_are_unknown() {
        let f = fixture();
        std::fs::write(f.folder.path().join("secret.json"), "{}").unwrap();
        for path in [
            "/api/races/..%2Fsecret",
            "/api/races/%2E%2E",
            "/api/races/.hidden",
        ] {
            let reply = f.admin(Method::DELETE, path, None).await;
            assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
            let reply = f.admin(Method::PUT, path, Some(race("X"))).await;
            assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
        }
        assert!(f.folder.path().join("secret.json").exists());
    }

    #[tokio::test]
    async fn the_chosen_and_the_last_profile_stay() {
        let f = fixture();
        let reply = f.staff(Method::DELETE, "/api/races/laps-10", None).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.json, test_support::problem_named("profile_in_use"));

        f.admin(Method::POST, "/api/tracks", Some(track("Club")))
            .await;
        f.app
            .handle(r#"{"type":"select_track","id":"club"}"#, Some(Role::Admin))
            .unwrap();
        let reply = f.admin(Method::DELETE, "/api/tracks/standard", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);

        // The chosen race profile's file vanished by hand during a race:
        // the one left is the last usable one; a broken file does not count.
        f.app
            .handle(r#"{"type":"start"}"#, Some(Role::RaceControl))
            .unwrap();
        let races = f.folder.path().join("races");
        std::fs::remove_file(races.join("laps-10.json")).unwrap();
        std::fs::remove_file(races.join("laps-50.json")).unwrap();
        std::fs::write(races.join("broken.json"), "{").unwrap();
        let reply = f.staff(Method::DELETE, "/api/races/time-5min", None).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.json, test_support::problem_named("last_profile"));
        assert!(races.join("time-5min.json").exists());
        let reply = f.staff(Method::DELETE, "/api/races/broken", None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn changes_reach_the_race_views() {
        let f = fixture();
        let mut updates = f.app.subscribe();
        f.staff(Method::POST, "/api/races", Some(race("Sprint")))
            .await;
        assert!(updates.try_recv().is_ok());
        let races = live_status(&f.app)["profiles"]["races"].clone();
        assert!(
            races
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == "sprint")
        );

        // During a race the change waits for setup.
        f.app
            .handle(r#"{"type":"start"}"#, Some(Role::RaceControl))
            .unwrap();
        f.staff(Method::PUT, "/api/races/laps-10", Some(race("Changed")))
            .await;
        assert_eq!(snapshot(&f.app)["race_profile"]["name"], "10 laps");
        f.app
            .handle(r#"{"type":"discard"}"#, Some(Role::RaceControl))
            .unwrap();
        assert_eq!(snapshot(&f.app)["race_profile"]["name"], "Changed");
    }

    #[tokio::test]
    async fn changes_from_other_sites_are_refused() {
        let f = fixture();
        let request =
            test_support::request(Method::DELETE, "/api/races/laps-50", Some(f.admin.as_str()))
                .header(header::ORIGIN, "http://evil.example")
                .body(Body::empty())
                .unwrap();
        let response = f.service.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(f.folder.path().join("races/laps-50.json").exists());
    }

    #[tokio::test]
    async fn profile_files_are_imported_under_their_own_id() {
        let f = fixture();
        let body = json!({"id": "club-sprint", "profile": race("Club sprint")});
        let reply = f.staff(Method::POST, "/api/races/import", Some(body)).await;
        assert_eq!(reply.status, StatusCode::CREATED);
        assert_eq!(reply.json["id"], "club-sprint");
        assert!(f.folder.path().join("races/club-sprint.json").is_file());
        assert!(race_names(&f.app).contains(&"Club sprint".to_owned()));

        // The same id again: refused, unless replacing it.
        let body = json!({"id": "club-sprint", "profile": race("Club sprint 2")});
        let reply = f
            .staff(Method::POST, "/api/races/import", Some(body.clone()))
            .await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.json, test_support::problem_named("profile_exists"));
        let mut body = body;
        body["replace"] = json!(true);
        let reply = f.staff(Method::POST, "/api/races/import", Some(body)).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert!(race_names(&f.app).contains(&"Club sprint 2".to_owned()));
    }

    #[tokio::test]
    async fn clients_read_the_uuid_of_a_profile_and_never_set_it() {
        let f = fixture();
        let uuid = |reply: &Reply| {
            let uuid = reply.json["profile"]["uuid"].as_str();
            uuid.unwrap_or_else(|| panic!("{}", reply.json)).to_owned()
        };
        let get = |path: &'static str| f.admin(Method::GET, path, None);
        let standard = uuid(&get("/api/tracks/standard").await);
        let laps_10 = uuid(&get("/api/races/laps-10").await);
        let mine = "0b4ff8a2-6a0d-4f0e-9f5e-0a4c3f1d2e3b";

        for sent in [None, Some(standard.as_str()), Some(mine)] {
            let mut body = track("Club");
            if let Some(sent) = sent {
                body["uuid"] = json!(sent);
            }
            // A new one, e.g. for a copy made of what was read.
            let reply = f
                .admin(Method::POST, "/api/tracks", Some(body.clone()))
                .await;
            assert_eq!(reply.status, StatusCode::CREATED);
            assert_ne!(uuid(&reply), standard);
            assert_ne!(uuid(&reply), mine);
            // A changed one keeps its own, also under another name.
            let reply = f
                .admin(Method::PUT, "/api/tracks/standard", Some(body))
                .await;
            assert_eq!(reply.status, StatusCode::OK);
            assert_eq!(uuid(&reply), standard);
            assert_eq!(uuid(&get("/api/tracks/standard").await), standard);
        }
        let mut body = race("Ten");
        body["uuid"] = json!(mine);
        let reply = f.staff(Method::PUT, "/api/races/laps-10", Some(body)).await;
        assert_eq!(uuid(&reply), laps_10);

        let mut body = race("Ten");
        body["uuid"] = json!("ten");
        let reply = f.staff(Method::PUT, "/api/races/laps-10", Some(body)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
    }

    #[tokio::test]
    async fn an_imported_profile_is_the_same_one_as_where_it_came_from() {
        // The club's track on two computers.
        let (one, other) = (fixture(), fixture());
        let exported = one
            .admin(Method::GET, "/api/tracks/standard/export.json", None)
            .await;
        let theirs = exported.json["uuid"].clone();
        assert!(theirs.is_string());
        let import = |id: &str, replace: bool| {
            let body = json!({"id": id, "profile": exported.json.clone(), "replace": replace});
            other.admin(Method::POST, "/api/tracks/import", Some(body))
        };
        let reply = import("standard", true).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json["profile"]["uuid"], theirs);
        // Beside it, the same file is a copy, also once that is replaced.
        let reply = import("copy", false).await;
        assert_eq!(reply.status, StatusCode::CREATED);
        let copy = reply.json["profile"]["uuid"].clone();
        assert!(copy.is_string());
        assert_ne!(copy, theirs);
        let reply = import("copy", true).await;
        assert_eq!(reply.json["profile"]["uuid"], copy);
        let reply = other.admin(Method::GET, "/api/tracks/standard", None).await;
        assert_eq!(reply.json["profile"]["uuid"], theirs);
    }

    #[tokio::test]
    async fn a_track_profile_with_older_buttons_imports_with_the_one_list() {
        let f = fixture();
        let mut older = track("Older");
        older["lanes"][1]["chaos_button"] =
            json!({"device": "sim", "input": 3, "active": "low", "kind": "switch"});
        older["chaos_buttons"] = json!([{"device": "sim", "input": 4, "active": "low"}]);
        let reply = f
            .admin(
                Method::POST,
                "/api/tracks/import",
                Some(json!({"id": "older", "profile": older.clone()})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED);
        let buttons = json!([
            {"device": "sim", "input": 3, "active": "low", "kind": "switch", "action": "chaos",
             "lane": 2},
            {"device": "sim", "input": 4, "active": "low", "action": "chaos"},
        ]);
        assert_eq!(reply.json["profile"]["buttons"], buttons);
        assert!(reply.json["profile"].get("chaos_buttons").is_none());
        let file: Value = serde_json::from_str(
            &std::fs::read_to_string(f.folder.path().join("tracks/older.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(file["buttons"], buttons);
        assert!(file["lanes"][1].get("chaos_button").is_none());

        // Not mixed with the one list.
        let mut mixed = older;
        mixed["buttons"] = json!([]);
        let reply = f
            .admin(
                Method::POST,
                "/api/tracks/import",
                Some(json!({"id": "mixed", "profile": mixed})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");
    }

    #[tokio::test]
    async fn imported_profiles_are_checked_and_need_the_edit_role() {
        let f = fixture();
        let mut broken = track("Broken");
        broken["lanes"] = json!([]);
        let reply = f
            .admin(
                Method::POST,
                "/api/tracks/import",
                Some(json!({"id": "broken", "profile": broken})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(test_support::code_of(&reply.json), "invalid_profile");

        let reply = f
            .admin(
                Method::POST,
                "/api/tracks/import",
                Some(json!({"id": "../evil", "profile": track("Evil")})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);

        let body = json!({"id": "club", "profile": track("Club")});
        let reply = f
            .staff(Method::POST, "/api/tracks/import", Some(body.clone()))
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
        let reply = f
            .admin(Method::POST, "/api/tracks/import", Some(body))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED);
    }

    fn race_names(app: &App) -> Vec<String> {
        live_status(app)["profiles"]["races"]
            .as_array()
            .unwrap()
            .iter()
            .map(|race| race["name"].as_str().unwrap().to_owned())
            .collect()
    }
}
