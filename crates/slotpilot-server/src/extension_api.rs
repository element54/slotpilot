//! Extension packages in the data folder under `/api/extensions`, for
//! administrators: list them with their problems, upload one as a ZIP
//! archive, export one (also a theme built into the program, and the
//! standard as a template) and delete one. The files of a package (its
//! fonts and images) are served to anyone at
//! `/api/extensions/{id}/files/{*path}`, from the program for a built-in
//! theme; those of a plugin that is on (its modules, stylesheets, sounds,
//! data, fonts and images) at `/api/extensions/{id}/v/{checksum}/{*path}`,
//! by the checksum of its code and cacheable for good. A layout or a
//! plugin is switched off and on with `PUT /api/extensions/{id}/enabled`.
//! Uploading and deleting a package change the revision of the look and
//! that of the views in the status, switching one that of the views, and
//! deleting a theme chosen for an area gives that area the standard.
//! Uploading, switching and deleting a plugin are written into its log
//! (`plugin_log.rs`), deleting it forgets that. `ui/src/lib/api.ts`
//! mirrors it; the
//! packages themselves are `slotpilot_store::extensions`, whether each is
//! on `slotpilot_store::extension_state`.

use axum::Json;
use axum::body::Body;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use slotpilot_store::extensions::MAX_ARCHIVE_BYTES;
use slotpilot_store::{
    EXTENSION_API, ExtensionError, ExtensionInvalid, ExtensionKind, ExtensionReason, Extensions,
    FileKind, ImageType, Package, PackageFile, Role,
};
use utoipa::ToSchema;
use utoipa::openapi::schema::{Object, ObjectBuilder, SchemaType, Type};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::openapi::NeedsLogin;
use crate::plugin_log::{Level, NewEntry};
use crate::roster_api::SVG_POLICY;

#[derive(Clone)]
pub struct ExtensionState {
    pub auth: Auth,
    /// The packages, with what was checked of them (the app's), and the
    /// theme chosen per area.
    pub app: App,
    /// The largest archive taken: [`MAX_ARCHIVE_BYTES`] (smaller in tests).
    pub max_upload_bytes: u64,
}

impl ExtensionState {
    pub fn new(auth: Auth, app: App) -> Self {
        ExtensionState {
            auth,
            app,
            max_upload_bytes: MAX_ARCHIVE_BYTES,
        }
    }

    fn extensions(&self) -> &Extensions {
        self.app.extensions()
    }
}

pub fn router(state: ExtensionState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<ExtensionState> {
    OpenApiRouter::new()
        .routes(routes!(list, upload))
        .routes(routes!(delete))
        .routes(routes!(export))
        .routes(routes!(set_enabled))
        .routes(routes!(file))
        .routes(routes!(versioned_file))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// The answer to an error of the packages.
fn refusal(error: ExtensionError) -> ApiError {
    let detail = error.to_string();
    match error {
        ExtensionError::TooLarge => ApiError::Code(ErrorCode::TooLarge).with_detail(detail),
        ExtensionError::Invalid(invalid) => invalid_refusal(invalid),
        ExtensionError::KindUnsupported(_) => {
            ApiError::Code(ErrorCode::ExtensionKindUnsupported).with_detail(detail)
        }
        ExtensionError::Exists(_) => ApiError::Code(ErrorCode::ExtensionExists).with_detail(detail),
        ExtensionError::Unknown(_) => ApiError::Code(ErrorCode::UnknownExtension),
        ExtensionError::Builtin(_) => ApiError::Code(ErrorCode::BuiltinTheme).with_detail(detail),
        ExtensionError::Unusable(invalid) => ApiError::Code(ErrorCode::ThemeUnusable)
            .with_reason(invalid.reason.code())
            .with_detail(detail),
        ExtensionError::UnknownFile => ApiError::Code(ErrorCode::NotFound),
        ExtensionError::Io(error) => internal(error),
        ExtensionError::NotSwitchable(_) => {
            ApiError::Code(ErrorCode::ExtensionNotSwitchable).with_detail(detail)
        }
        ExtensionError::Db(error) => internal(error),
    }
}

/// `extension_invalid` with the reason, the file and the field.
fn invalid_refusal(invalid: ExtensionInvalid) -> ApiError {
    let mut refused = ApiError::Code(ErrorCode::ExtensionInvalid)
        .with_reason(invalid.reason.code())
        .with_detail(invalid.detail);
    if let Some(file) = invalid.file {
        refused = refused.with_file(file);
    }
    if let Some(field) = invalid.field {
        refused = refused.with_field(field);
    }
    refused
}

/// Runs `work` where it may block, after checking for an administrator.
async fn admin<T: Send + 'static>(
    state: &ExtensionState,
    headers: &HeaderMap,
    work: impl FnOnce(&ExtensionState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    let token = credential(headers);
    tokio::task::spawn_blocking(move || {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        work(&state)
    })
    .await
    .unwrap_or_else(|error| Err(internal(error)))
}

/// The packages in the data folder.
#[derive(Debug, Serialize, ToSchema)]
struct ExtensionList {
    /// The version of the extension interface this SlotPilot loads
    /// packages for (`api` of a package's manifest).
    api: u32,
    /// Sorted by id; without the themes built into SlotPilot.
    extensions: Vec<ExtensionEntry>,
}

/// An extension package in the data folder. What its manifest says is
/// `null` where a package with a problem does not say it readably.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Extension)]
struct ExtensionEntry {
    /// The name of its folder, which is its id if it has no problem.
    id: String,
    #[schema(schema_with = kind_schema, required = true)]
    kind: Option<&'static str>,
    #[schema(required = true)]
    name: Option<String>,
    #[schema(required = true)]
    version: Option<String>,
    /// The version of the extension interface it was made for.
    #[schema(required = true)]
    api: Option<u32>,
    /// All its files together.
    size_bytes: u64,
    /// Why it is not loaded; missing for a package that is.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    problem: Option<ExtensionProblem>,
}

/// Why a package is not loaded.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ExtensionProblem {
    #[schema(schema_with = reason_schema)]
    code: &'static str,
    /// An English sentence on the case.
    detail: String,
    /// The file of the package the problem is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    file: Option<String>,
    /// The value of the manifest that is not taken, e.g. `dark.accent`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    field: Option<String>,
}

impl From<ExtensionInvalid> for ExtensionProblem {
    fn from(problem: ExtensionInvalid) -> Self {
        ExtensionProblem {
            code: problem.reason.code(),
            detail: problem.detail,
            file: problem.file,
            field: problem.field,
        }
    }
}

fn kind_schema() -> Object {
    let mut kinds: Vec<serde_json::Value> = ExtensionKind::ALL
        .iter()
        .map(|kind| kind.as_str().into())
        .collect();
    kinds.push(serde_json::Value::Null);
    ObjectBuilder::new()
        .schema_type(SchemaType::from_iter([Type::String, Type::Null]))
        .enum_values(Some(kinds))
        .description(Some(
            "What the package holds; `null` if its manifest says no kind this version knows",
        ))
        .build()
}

fn reason_schema() -> Object {
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(
            ExtensionReason::ALL.iter().map(|reason| reason.code()),
        ))
        .description(Some(
            "Why, as a word for programs (as `reason` of `extension_invalid`)",
        ))
        .build()
}

impl From<Package> for ExtensionEntry {
    fn from(package: Package) -> Self {
        ExtensionEntry {
            id: package.id,
            kind: package.kind.map(ExtensionKind::as_str),
            name: package.name,
            version: package.version,
            api: package.api,
            size_bytes: package.size_bytes,
            problem: package.problem.map(ExtensionProblem::from),
        }
    }
}

/// List the extension packages
///
/// The packages in the data folder (`extensions/`), each with its
/// problem if it is not loaded: a package that breaks a rule, one copied
/// in by hand with a file it may not hold, one of a kind this version does
/// not know, a plugin that asks for what this version cannot do. The
/// themes built into SlotPilot are not listed here.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/extensions",
    tag = "extensions",
    operation_id = "listExtensions",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The packages", body = ExtensionList),
        NeedsLogin,
    )
)]
async fn list(
    State(state): State<ExtensionState>,
    headers: HeaderMap,
) -> ApiResult<Json<ExtensionList>> {
    admin(&state, &headers, |state| {
        let packages = state.extensions().list().map_err(internal)?;
        Ok(Json(ExtensionList {
            api: EXTENSION_API,
            extensions: packages.into_iter().map(ExtensionEntry::from).collect(),
        }))
    })
    .await
}

#[derive(Debug, Deserialize)]
struct UploadQuery {
    #[serde(default)]
    replace: bool,
}

/// Upload an extension package
///
/// The request body is the package as a ZIP archive, at most 20 MiB: its
/// files, maybe in one folder at the top. It is checked completely before
/// it goes in; SVG images are stored with only their harmless parts. A
/// package with the same id is replaced only with `replace=true`.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/extensions",
    tag = "extensions",
    operation_id = "uploadExtension",
    extensions(("x-stability" = json!("experimental"))),
    params(("replace" = Option<bool>, Query,
            description = "Whether a package with the same id is replaced")),
    request_body(description = "The package", content(("application/zip"))),
    responses(
        (status = CREATED, description = "Taken", body = ExtensionEntry),
        (status = BAD_REQUEST, description = "The upload broke off (`bad_request`), the \
                                              package breaks a rule (`extension_invalid`, with \
                                              `reason` and maybe `file` and `field`), or it is \
                                              of a kind this version does not know \
                                              (`extension_kind_unsupported`)"),
        (status = CONFLICT, description = "A package with this id is there, and `replace` \
                                           is not set (`extension_exists`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 20 MiB (`too_large`)"),
        NeedsLogin,
    )
)]
async fn upload(
    State(state): State<ExtensionState>,
    headers: HeaderMap,
    Query(query): Query<UploadQuery>,
    body: Body,
) -> ApiResult<(StatusCode, Json<ExtensionEntry>)> {
    // Refuse early, before a large upload is read.
    admin(&state, &headers, |_| Ok(())).await?;
    let limit = state.max_upload_bytes;
    let too_large = || ApiError::Code(ErrorCode::TooLarge);
    let announced = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if announced.is_some_and(|length| length > limit) {
        return Err(too_large());
    }
    let mut archive = Vec::new();
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ApiError::Code(ErrorCode::BadRequest))?;
        if (archive.len() + chunk.len()) as u64 > limit {
            return Err(too_large());
        }
        archive.extend_from_slice(&chunk);
    }
    let package = admin(&state, &headers, move |state| {
        let package = state
            .extensions()
            .import(&archive, query.replace)
            .map_err(refusal)?;
        state.app.themes_changed();
        state.app.views_changed();
        if package.kind == Some(ExtensionKind::Plugin) {
            let version = package.version.as_deref().unwrap_or("?");
            let text = match &package.problem {
                None => format!("version {version} uploaded"),
                Some(problem) => format!("version {version} uploaded with a problem: {problem}"),
            };
            state
                .app
                .plugin_logs()
                .write(&package.id, Level::Info, NewEntry::text(text));
        }
        Ok(package)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(package.into())))
}

/// Export an extension package
///
/// The package as a ZIP archive, its files in one folder named after it,
/// always in the same order, so the same package gives the same archive;
/// also of a package with a problem. A theme built into SlotPilot is
/// exported under its id without `slotpilot-` (`neon`), and the standard
/// theme (`standard`) as a template with every value of the base a theme
/// can set, as `my-theme`: both upload as themes of one's own.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/extensions/{id}/export.zip",
    tag = "extensions",
    operation_id = "exportExtension",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The package's id")),
    responses(
        (status = OK, description = "The package", content(("application/zip")),
         headers(("Content-Disposition" = String, description = "The file name, \
                                                                 `<id>.zip`"))),
        (status = NOT_FOUND, description = "No such package (`unknown_extension`)"),
        NeedsLogin,
    )
)]
async fn export(
    State(state): State<ExtensionState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    admin(&state, &headers, move |state| {
        let archive = state.extensions().export(&id).map_err(refusal)?;
        let name = Extensions::export_name(&id);
        let mut response = archive.into_response();
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/zip"),
        );
        if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{name}.zip\"")) {
            headers.insert(header::CONTENT_DISPOSITION, value);
        }
        Ok(response)
    })
    .await
}

/// Delete an extension package
///
/// Also one with a problem. An area whose chosen theme it was gets the
/// standard; whether a layout was on is forgotten. The standard theme
/// and the themes built into SlotPilot cannot be deleted.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/extensions/{id}",
    tag = "extensions",
    operation_id = "deleteExtension",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The package's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such package (`unknown_extension`)"),
        (status = CONFLICT, description = "The standard theme or one built into SlotPilot \
                                           (`builtin_theme`)"),
        NeedsLogin,
    )
)]
async fn delete(
    State(state): State<ExtensionState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    admin(&state, &headers, move |state| {
        state
            .extensions()
            .delete(&id, &state.app.roster().db())
            .map_err(refusal)?;
        state.app.theme_deleted(&id).map_err(internal)?;
        state.app.plugin_logs().forget(&id);
        state.app.views_changed();
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Whether an extension package is on.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = ExtensionEnabled)]
struct EnabledDto {
    /// On: a layout is shown on displays, a plugin's views and blocks are
    /// given to them (`GET /api/views`) and its files served; off: they
    /// are not, and a link to one of them is one to a view that is not
    /// there.
    enabled: bool,
}

/// Switch an extension package off or on
///
/// Only a layout or a plugin can be switched; a new layout is on, a new
/// plugin off. Switching a plugin on is the administrator's confirmation
/// that its code may run in the browsers of the displays, with the login
/// of whoever looks at them: the UI asks before, saying so. A package
/// stays as it is switched when it is changed or replaced by an upload,
/// and it is forgotten when the package is deleted. Also a package with a
/// problem can be switched. Changes the revision of the views in the
/// status; for a plugin, writes into its log.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/extensions/{id}/enabled",
    tag = "extensions",
    operation_id = "setExtensionEnabled",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The package's id")),
    request_body = EnabledDto,
    responses(
        (status = OK, description = "Switched", body = EnabledDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such package (`unknown_extension`)"),
        (status = CONFLICT, description = "A package that cannot be switched: a theme, a \
                                           certificate design, or one whose kind cannot be \
                                           read (`extension_not_switchable`)"),
        NeedsLogin,
    )
)]
async fn set_enabled(
    State(state): State<ExtensionState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<EnabledDto>, JsonRejection>,
) -> ApiResult<Json<EnabledDto>> {
    let body = body.map(|Json(body)| body);
    admin(&state, &headers, move |state| {
        let enabled = body?.enabled;
        let kind = state
            .extensions()
            .set_enabled(&state.app.roster().db(), &id, enabled)
            .map_err(refusal)?;
        if kind == ExtensionKind::Plugin {
            let text = if enabled {
                "switched on"
            } else {
                "switched off"
            };
            state
                .app
                .plugin_logs()
                .write(&id, Level::Info, NewEntry::text(text));
        }
        state.app.views_changed();
        Ok(Json(EnabledDto { enabled }))
    })
    .await
}

/// A file of an extension package
///
/// A font or an image of a package without a problem, or of a theme built
/// into SlotPilot; the manifest and texts are not served. The type is that
/// of the file's content, checked against its extension. An SVG image is
/// served with only its harmless parts and a `Content-Security-Policy`
/// that keeps it from running or loading anything. Cacheable for a day:
/// the addresses a theme gives carry its version (`v`).
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/extensions/{id}/files/{*path}",
    tag = "extensions",
    operation_id = "getExtensionFile",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The package's id"),
        ("path" = String, Path, description = "The file's path in the package, e.g. \
                                               `images/logo.svg`"),
        ("v" = Option<String>, Query, description = "The version of the file, as the theme \
                                                     gives it; ignored"),
    ),
    responses(
        (status = OK, description = "The file",
         content(("font/woff2"), ("font/woff"), ("font/ttf"), ("font/otf"), ("image/jpeg"),
                 ("image/png"), ("image/webp"), ("image/svg+xml"))),
        (status = NOT_FOUND, description = "No such package (`unknown_extension`), or no such \
                                            file to serve: not a font or an image, a path \
                                            against the rules, a link, or a package with a \
                                            problem (`not_found`)"),
    )
)]
async fn file(
    State(state): State<ExtensionState>,
    Path((id, path)): Path<(String, String)>,
) -> Response {
    let extensions = state.extensions().clone();
    match tokio::task::spawn_blocking(move || extensions.package_file(&id, &path)).await {
        Ok(Ok(file)) => file_response(file, FOR_A_DAY),
        Ok(Err(error)) => refusal(error).into_response(),
        Err(error) => internal(error).into_response(),
    }
}

/// How long a file of a package may be kept: a day, as the addresses a
/// theme gives carry the version of each file.
const FOR_A_DAY: &str = "public, max-age=86400";

/// How long a file of a plugin by its checksum may be kept: for good, as
/// the address changes with any change to the plugin's files.
const FOR_GOOD: &str = "public, max-age=31536000, immutable";

/// A file of a plugin, by the version of its code
///
/// A file of a plugin that is on and has no problem, by the checksum of
/// its files (`checksum` of the plugin in `GET /api/views`): its modules
/// (`.js`, `.mjs`, served as JavaScript, so a browser imports them),
/// stylesheets, sounds, data, fonts and images; the manifest and texts
/// are not served. Only while the plugin's checksum is the one in the
/// address: an address of an older version of its code names no file. So
/// the file never changes under its address, and it may be kept for good.
/// Relative imports between the plugin's modules stay at its checksum.
/// An SVG image is served with only its harmless parts and a
/// `Content-Security-Policy` that keeps it from running or loading
/// anything.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/extensions/{id}/v/{checksum}/{*path}",
    tag = "extensions",
    operation_id = "getPluginFile",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The plugin's id"),
        ("checksum" = String, Path, description = "The checksum of the plugin's files"),
        ("path" = String, Path, description = "The file's path in the package, e.g. \
                                               `web/board.js`"),
    ),
    responses(
        (status = OK, description = "The file",
         content(("text/javascript"), ("text/css"), ("application/json"), ("audio/ogg"),
                 ("audio/mpeg"), ("audio/wav"), ("font/woff2"), ("font/woff"), ("font/ttf"),
                 ("font/otf"), ("image/jpeg"), ("image/png"), ("image/webp"),
                 ("image/svg+xml"))),
        (status = NOT_FOUND, description = "No such package (`unknown_extension`), or no such \
                                            file to serve: not a plugin, one that is off or has \
                                            a problem, another checksum than the plugin's, a \
                                            manifest or a text, a path against the rules or a \
                                            link (`not_found`)"),
    )
)]
async fn versioned_file(
    State(state): State<ExtensionState>,
    Path((id, checksum, path)): Path<(String, String, String)>,
) -> Response {
    let app = state.app.clone();
    let served = tokio::task::spawn_blocking(move || {
        let file = app.extensions().plugin_file(&id, &checksum, &path)?;
        if app
            .roster()
            .db()
            .extension_enabled(&id, ExtensionKind::Plugin)?
        {
            Ok(file)
        } else {
            Err(ExtensionError::UnknownFile)
        }
    });
    match served.await {
        Ok(Ok(file)) => file_response(file, FOR_GOOD),
        Ok(Err(error)) => refusal(error).into_response(),
        Err(error) => internal(error).into_response(),
    }
}

/// A file of a package as the answer: with its type, cacheable as `cache`
/// says, not to be sniffed; an SVG image with a policy that keeps it from
/// running or loading anything.
fn file_response(file: PackageFile, cache: &'static str) -> Response {
    let Some(content_type) = file.kind.content_type() else {
        return ApiError::Code(ErrorCode::NotFound).into_response();
    };
    let mut response = (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
            (
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
        ],
        file.bytes,
    )
        .into_response();
    if file.kind == FileKind::Image(ImageType::Svg) {
        response.headers_mut().insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(SVG_POLICY),
        );
    }
    response
}

#[cfg(test)]
pub(crate) mod tests;
