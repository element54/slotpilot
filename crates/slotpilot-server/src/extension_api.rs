//! Extension packages in the data folder under `/api/extensions`, for
//! administrators: list them with their parts and problems, upload one as
//! a ZIP archive, export one (also a theme built into the program, and the
//! standard as a template) and delete one with all its parts. The files of
//! a package (its fonts and images) are served to anyone at
//! `/api/extensions/{id}/files/{*path}`, from the program for a built-in
//! theme; those of a package whose plugins run (its modules, stylesheets,
//! sounds, data, fonts and images) at
//! `/api/extensions/{id}/v/{checksum}/{*path}`, by the checksum of its
//! files and cacheable for good. A layout or a plugin of a package is
//! switched off and on with `PUT /api/extensions/{id}/parts/{part}/enabled`,
//! the plugins of a package approved with `PUT /api/extensions/{id}/approval`,
//! a part of a package of one's own removed with
//! `DELETE /api/extensions/{id}/parts/{part}` (the last only with the
//! package). Where a part made by an editor goes is [`PackageTargetDto`],
//! which the theme, layout and certificate design APIs take.
//! Uploading and deleting a package or a part change the revision of the
//! look and that of the views in the status, switching or approving that of
//! the views, and deleting a package or a theme chosen for an area gives
//! that area the standard. Uploading, switching, approving and deleting are
//! written into the log of each plugin concerned (`plugin_log.rs`),
//! deleting forgets those logs. `Api` in `ui/src/lib/api/client.ts` calls it
//! (types in `ui/src/lib/api/extensions.ts`); the packages themselves are
//! `slotpilot_store::extensions`, what is kept of them
//! `slotpilot_store::extension_state`.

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
    ApprovalOnReplace, EXTENSION_API, ExtensionError, ExtensionInvalid, ExtensionKind,
    ExtensionReason, Extensions, FileKind, ImageType, Package, PackageFile, PackageState,
    PackageTarget, RemovedPart, Role, Withdrawn, part_id,
};
use utoipa::ToSchema;
use utoipa::openapi::schema::{Object, ObjectBuilder, Type};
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
        .routes(routes!(remove_part))
        .routes(routes!(approve))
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
        ExtensionError::Unknown(_) | ExtensionError::UnknownPackage(_) => {
            ApiError::Code(ErrorCode::UnknownExtension)
        }
        ExtensionError::Builtin(_) => ApiError::Code(ErrorCode::BuiltinTheme).with_detail(detail),
        ExtensionError::Unusable(invalid) => ApiError::Code(ErrorCode::ThemeUnusable)
            .with_reason(invalid.reason.code())
            .with_detail(detail),
        ExtensionError::UnknownFile => ApiError::Code(ErrorCode::NotFound),
        ExtensionError::Io(error) => internal(error),
        ExtensionError::NotSwitchable(_) => {
            ApiError::Code(ErrorCode::ExtensionNotSwitchable).with_detail(detail)
        }
        ExtensionError::ReadOnly(_) => {
            ApiError::Code(ErrorCode::ExtensionReadOnly).with_detail(detail)
        }
        ExtensionError::LastPart(_) => {
            ApiError::Code(ErrorCode::ExtensionLastPart).with_detail(detail)
        }
        ExtensionError::Db(error) => internal(error),
    }
}

/// Where a part made with an editor goes: a new package, or a package of
/// one's own that is there. Give `id` or `name`, not both; neither is a
/// new package named as the part.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = PackageTarget)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackageTargetDto {
    /// The id of a package made with an editor to add the part to; not an
    /// uploaded one.
    #[serde(default)]
    #[schema(nullable = false)]
    id: Option<String>,
    /// The name of a new package, 1 to 60 characters; its id is made from
    /// it.
    #[serde(default)]
    #[schema(nullable = false)]
    name: Option<String>,
}

impl PackageTargetDto {
    /// The target as the store takes it; `bad_request` for both `id` and
    /// `name`.
    pub(crate) fn target(self) -> Result<PackageTarget, ApiError> {
        match (self.id, self.name) {
            (Some(_), Some(_)) => Err(ApiError::Code(ErrorCode::BadRequest)
                .with_detail("give the package's `id` or a new one's `name`, not both")),
            (Some(id), None) => Ok(PackageTarget::Existing(id)),
            (None, name) => Ok(PackageTarget::New(name)),
        }
    }
}

/// The target of `dto`, a new package named as the part if there is none.
pub(crate) fn package_target(dto: Option<PackageTargetDto>) -> Result<PackageTarget, ApiError> {
    dto.unwrap_or_default().target()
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

/// An extension package in the data folder with its parts. What its
/// manifest says is `null` where a package with a problem does not say it
/// readably.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Extension)]
pub(crate) struct ExtensionEntry {
    /// The name of its folder, which is its id if it has no problem.
    id: String,
    /// The name its manifest gives.
    #[schema(required = true)]
    name: Option<String>,
    /// Its version, as its manifest gives it.
    #[schema(required = true)]
    version: Option<String>,
    /// Who made it, as its manifest says.
    #[schema(required = true)]
    author: Option<String>,
    /// What it is, as its manifest says.
    #[schema(required = true)]
    description: Option<String>,
    /// The version of the extension interface it was made for.
    #[schema(required = true)]
    api: Option<u32>,
    /// All its files together.
    size_bytes: u64,
    /// Its parts in the order of the manifest's lists (themes, layouts,
    /// certificates, plugins); of a package with a problem those whose id
    /// can be read.
    parts: Vec<ExtensionPartDto>,
    /// How many parts of each kind it holds.
    counts: ExtensionCounts,
    /// Made by an editor of the service (themes, layouts, certificate
    /// designs), so its parts can be changed; an uploaded package's parts
    /// can only be copied.
    own: bool,
    /// Whether its plugins are approved to run; `false` for a package
    /// without plugins.
    plugins_approved: bool,
    /// Why it is not loaded; missing for a package that is.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    problem: Option<ExtensionProblem>,
}

/// A part of a package.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ExtensionPart)]
struct ExtensionPartDto {
    /// `<package>/<part>`, its id everywhere (the theme chosen, a layout's
    /// view, a certificate design, a plugin).
    id: String,
    #[schema(schema_with = kind_schema)]
    kind: &'static str,
    /// Its name; its id within the package if the manifest gives none
    /// readably.
    name: String,
}

/// How many parts of each kind a package holds.
#[derive(Debug, Default, Serialize, ToSchema)]
struct ExtensionCounts {
    themes: usize,
    layouts: usize,
    certificates: usize,
    plugins: usize,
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
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(ExtensionKind::ALL.iter().map(|kind| kind.as_str())))
        .description(Some("What the part is"))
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

impl ExtensionEntry {
    /// The package as listed, with what the service keeps of it.
    pub(crate) fn of(package: Package, kept: PackageState) -> Self {
        let mut counts = ExtensionCounts::default();
        let parts = package
            .parts
            .iter()
            .map(|part| {
                *match part.kind {
                    ExtensionKind::Theme => &mut counts.themes,
                    ExtensionKind::Layout => &mut counts.layouts,
                    ExtensionKind::Certificate => &mut counts.certificates,
                    ExtensionKind::Plugin => &mut counts.plugins,
                } += 1;
                ExtensionPartDto {
                    id: part_id(&package.id, &part.id),
                    kind: part.kind.as_str(),
                    name: part.name.clone().unwrap_or_else(|| part.id.clone()),
                }
            })
            .collect();
        ExtensionEntry {
            plugins_approved: kept.approved && counts.plugins > 0,
            own: kept.own,
            parts,
            counts,
            id: package.id,
            name: package.name,
            version: package.version,
            author: package.author,
            description: package.description,
            api: package.api,
            size_bytes: package.size_bytes,
            problem: package.problem.map(ExtensionProblem::from),
        }
    }
}

/// List the extension packages
///
/// The packages in the data folder (`extensions/`), each with its parts
/// (their ids `<package>/<part>`, kinds and names, and how many of each
/// kind), whether an editor made it, whether its plugins are approved,
/// and its problem if it is not loaded: a package that breaks a rule, one
/// copied in by hand with a file it may not hold, one with parts of a kind
/// this version does not know, a plugin that asks for what this version
/// cannot do. The themes built into SlotPilot are not listed here.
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
        let states = state
            .app
            .roster()
            .db()
            .extension_states()
            .map_err(internal)?;
        Ok(Json(ExtensionList {
            api: EXTENSION_API,
            extensions: packages
                .into_iter()
                .map(|package| {
                    let kept = states.package(&package.id);
                    ExtensionEntry::of(package, kept)
                })
                .collect(),
        }))
    })
    .await
}

/// An extension package as an upload took it, and whether the approval of
/// its plugins was withdrawn.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = UploadedExtension)]
struct UploadedDto {
    #[serde(flatten)]
    extension: ExtensionEntry,
    /// Set when the package replaced one whose plugins were approved, and
    /// it brings a plugin not approved or one asks for more rights than
    /// approved: the approval was withdrawn, and its plugins do not run
    /// until an administrator approves the package again. Missing
    /// otherwise: a replaced package with no new plugin and no more rights
    /// (new code only) keeps its approval.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    approval_withdrawn: Option<WithdrawnDto>,
}

/// Why the approval of a replaced package's plugins was withdrawn.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ApprovalWithdrawn)]
struct WithdrawnDto {
    /// The plugins not approved before, by their ids `<package>/<part>`.
    new_plugins: Vec<String>,
    /// The plugins approved before that ask for more rights now (a higher
    /// role, an HTTP target not approved), by their ids.
    more_rights: Vec<String>,
}

impl From<&Withdrawn> for WithdrawnDto {
    fn from(withdrawn: &Withdrawn) -> Self {
        WithdrawnDto {
            new_plugins: withdrawn.new_plugins.clone(),
            more_rights: withdrawn
                .more_rights
                .iter()
                .map(|(plugin, _)| plugin.clone())
                .collect(),
        }
    }
}

/// Why the approval was withdrawn, for the plugins' logs: the new plugins
/// and those that ask for more, with what more.
fn withdrawn_why(withdrawn: &Withdrawn) -> String {
    let mut why = Vec::new();
    match withdrawn.new_plugins.as_slice() {
        [] => {}
        [plugin] => why.push(format!("new plugin: {plugin}")),
        plugins => why.push(format!("new plugins: {}", plugins.join(", "))),
    }
    if !withdrawn.more_rights.is_empty() {
        let more: Vec<String> = withdrawn
            .more_rights
            .iter()
            .map(|(plugin, more)| {
                let mut asks = Vec::new();
                if let Some(role) = more.role {
                    asks.push(format!("role {}", role.as_str()));
                }
                if !more.http.is_empty() {
                    asks.push(format!("HTTP {}", more.http.join(", ")));
                }
                format!("{plugin} ({})", asks.join(", "))
            })
            .collect();
        why.push(format!("more rights: {}", more.join(", ")));
    }
    why.join("; ")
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
/// package with the same id is replaced only with `replace=true`; it keeps
/// whether its parts are on, but is no longer one an editor made (its
/// parts can then only be copied). Its plugins stay approved if no plugin
/// is new (by its id) and none asks for more rights than approved (a
/// higher role, an HTTP target not approved): new code only. Else the
/// approval is withdrawn (`approval_withdrawn`), and the plugins do not run
/// until an administrator approves the package again. Writes into the log
/// of each of its plugins, with what became of the approval.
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
        (status = CREATED, description = "Taken", body = UploadedDto),
        (status = BAD_REQUEST, description = "The upload broke off (`bad_request`), the \
                                              package breaks a rule (`extension_invalid`, with \
                                              `reason` and maybe `file` and `field`), or it \
                                              holds parts of a kind this version does not know \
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
) -> ApiResult<(StatusCode, Json<UploadedDto>)> {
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
    let entry = admin(&state, &headers, move |state| {
        let db = state.app.roster().db();
        let uploaded = state
            .extensions()
            .upload(&db, &archive, query.replace)
            .map_err(refusal)?;
        state.app.themes_changed();
        state.app.views_changed();
        let package = uploaded.package;
        let version = package.version.as_deref().unwrap_or("?");
        let mut text = match &package.problem {
            None => format!("version {version} uploaded"),
            Some(problem) => format!("version {version} uploaded with a problem: {problem}"),
        };
        match &uploaded.approval {
            None => {}
            Some(ApprovalOnReplace::Kept) => {
                text.push_str("; still approved: no new plugin and no more rights");
            }
            Some(ApprovalOnReplace::Withdrawn(withdrawn)) => {
                text.push_str(&format!(
                    "; approval withdrawn ({}): its plugins run once the package is approved again",
                    withdrawn_why(withdrawn)
                ));
            }
        }
        for plugin in package.parts_of(ExtensionKind::Plugin) {
            state.app.plugin_logs().write(
                &part_id(&package.id, &plugin.id),
                Level::Info,
                NewEntry::text(text.clone()),
            );
        }
        let kept = db.package_state(&package.id).map_err(internal)?;
        let approval_withdrawn = match &uploaded.approval {
            Some(ApprovalOnReplace::Withdrawn(withdrawn)) => Some(WithdrawnDto::from(withdrawn)),
            _ => None,
        };
        Ok(UploadedDto {
            extension: ExtensionEntry::of(package, kept),
            approval_withdrawn,
        })
    })
    .await?;
    Ok((StatusCode::CREATED, Json(entry)))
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
/// The package with all its parts, also one with a problem. An area whose
/// chosen theme was one of its themes gets the standard; whether its
/// parts were on and its plugins approved is forgotten, as are its
/// plugins' logs. The standard theme and the themes built into SlotPilot
/// cannot be deleted.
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
        // Its plugins, as far as they can be read, for their logs.
        let plugins: Vec<String> = state
            .extensions()
            .get(&id)
            .map(|package| {
                package
                    .parts_of(ExtensionKind::Plugin)
                    .map(|plugin| part_id(&package.id, &plugin.id))
                    .collect()
            })
            .unwrap_or_default();
        state
            .extensions()
            .delete(&id, &state.app.roster().db())
            .map_err(refusal)?;
        state.app.package_deleted(&id).map_err(internal)?;
        for plugin in plugins {
            state.app.plugin_logs().forget(&plugin);
        }
        state.app.views_changed();
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Whether a part of an extension package is on.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = ExtensionEnabled)]
struct EnabledDto {
    /// On: a layout is shown on displays, a plugin's views and blocks are
    /// given to them (`GET /api/views`) while its package's plugins are
    /// approved; off: they are not, and a link to one of them is one to a
    /// view that is not there.
    enabled: bool,
}

/// Switch a part of an extension package off or on
///
/// Only a layout or a plugin can be switched; a new one is on. A plugin
/// runs only while it is on and its package's plugins are approved
/// (`PUT /api/extensions/{id}/approval`). A part stays as it is switched
/// when its package is changed or replaced by an upload, and it is
/// forgotten when the package is deleted. Also a part of a package with a
/// problem can be switched, as far as its manifest can be read. Changes
/// the revision of the views in the status; for a plugin, writes into its
/// log.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/extensions/{id}/parts/{part}/enabled",
    tag = "extensions",
    operation_id = "setExtensionEnabled",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The package's id"),
        ("part" = String, Path, description = "The part's id within the package"),
    ),
    request_body = EnabledDto,
    responses(
        (status = OK, description = "Switched", body = EnabledDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such package or part (`unknown_extension`)"),
        (status = CONFLICT, description = "A part that cannot be switched: a theme or a \
                                           certificate design (`extension_not_switchable`)"),
        NeedsLogin,
    )
)]
async fn set_enabled(
    State(state): State<ExtensionState>,
    headers: HeaderMap,
    Path((id, part)): Path<(String, String)>,
    body: Result<Json<EnabledDto>, JsonRejection>,
) -> ApiResult<Json<EnabledDto>> {
    let body = body.map(|Json(body)| body);
    admin(&state, &headers, move |state| {
        let enabled = body?.enabled;
        let id = part_id(&id, &part);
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

#[derive(Debug, Deserialize)]
struct RemovePartQuery {
    #[serde(default)]
    delete_package: bool,
}

/// What removing a part did.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = RemovedPart)]
struct RemovedPartDto {
    /// The part was the last of its package, and the whole package went
    /// with it.
    package_deleted: bool,
}

/// Remove a part from an extension package
///
/// A theme, layout or certificate design of a package made with an editor
/// goes, with the files only it names; the package keeps its other parts,
/// its name and its version. Whether the part was on is forgotten. An area
/// whose chosen theme it was gets the standard; what else names it (the
/// certificate design chosen, a preset's view) finds it no more, as a part
/// that is not there. The last part of a package goes only with the whole
/// package, and only with `delete_package=true`, as `DELETE
/// /api/extensions/{id}` does. Changes the revision of the look and that
/// of the views in the status.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/extensions/{id}/parts/{part}",
    tag = "extensions",
    operation_id = "removeExtensionPart",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The package's id"),
        ("part" = String, Path, description = "The part's id within the package"),
        ("delete_package" = Option<bool>, Query,
         description = "Whether the whole package goes if the part is its last"),
    ),
    responses(
        (status = OK, description = "Removed", body = RemovedPartDto),
        (status = NOT_FOUND, description = "No such package or part (`unknown_extension`)"),
        (status = CONFLICT, description = "A part of an uploaded package \
                                           (`extension_read_only`), the last part of its \
                                           package without `delete_package=true` \
                                           (`extension_last_part`), one of a package with a \
                                           problem (`theme_unusable`, with `reason`), or a \
                                           theme built into SlotPilot (`builtin_theme`)"),
        NeedsLogin,
    )
)]
async fn remove_part(
    State(state): State<ExtensionState>,
    headers: HeaderMap,
    Path((id, part)): Path<(String, String)>,
    Query(query): Query<RemovePartQuery>,
) -> ApiResult<Json<RemovedPartDto>> {
    admin(&state, &headers, move |state| {
        let full = part_id(&id, &part);
        let removed = state
            .extensions()
            .remove_part(&state.app.roster().db(), &full, query.delete_package)
            .map_err(refusal)?;
        if removed.kind() == ExtensionKind::Plugin {
            state.app.plugin_logs().forget(&full);
        }
        let package_deleted = matches!(removed, RemovedPart::Package(_));
        if package_deleted {
            state.app.package_deleted(&id).map_err(internal)?;
        } else {
            state.app.part_removed(&full).map_err(internal)?;
        }
        state.app.views_changed();
        Ok(Json(RemovedPartDto { package_deleted }))
    })
    .await
}

/// Whether the plugins of an extension package are approved.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = ExtensionApproval)]
struct ApprovalDto {
    /// Approved: the administrator confirmed that the code of all the
    /// package's plugins may run in the browsers of the displays, with the
    /// login of whoever looks at them; each plugin then runs while it is
    /// on. Not approved: none of them runs.
    approved: bool,
}

/// Approve the plugins of an extension package, or take that back
///
/// The plugins of a package are approved together, once: the
/// administrator's confirmation that their code may run in the browsers
/// of the displays, with the login of whoever looks at them, which the UI
/// asks for, saying so. A new package's plugins are not approved; each of
/// them is on, so all run once approved, and each can be switched off on
/// its own (`PUT /api/extensions/{id}/parts/{part}/enabled`). The approval
/// keeps the plugins and the rights each asks for: it stays when the
/// package is replaced by an upload with no new plugin and no more rights,
/// is withdrawn when the new version asks for more
/// (`POST /api/extensions`), and is forgotten when the package is deleted.
/// Also a package with a problem, as far as its manifest can be read.
/// Changes the revision of the views in the status and writes into the log
/// of each of its plugins.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/extensions/{id}/approval",
    tag = "extensions",
    operation_id = "setExtensionApproval",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The package's id")),
    request_body = ApprovalDto,
    responses(
        (status = OK, description = "Approved or taken back", body = ApprovalDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such package (`unknown_extension`)"),
        (status = CONFLICT, description = "A package without plugins \
                                           (`extension_not_switchable`)"),
        NeedsLogin,
    )
)]
async fn approve(
    State(state): State<ExtensionState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<ApprovalDto>, JsonRejection>,
) -> ApiResult<Json<ApprovalDto>> {
    let body = body.map(|Json(body)| body);
    admin(&state, &headers, move |state| {
        let approved = body?.approved;
        let plugins = state
            .extensions()
            .set_plugins_approved(&state.app.roster().db(), &id, approved)
            .map_err(refusal)?;
        let text = if approved {
            "approved to run"
        } else {
            "approval taken back"
        };
        for plugin in plugins {
            state
                .app
                .plugin_logs()
                .write(&plugin, Level::Info, NewEntry::text(text));
        }
        state.app.views_changed();
        Ok(Json(ApprovalDto { approved }))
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

/// A file of a package's plugins, by the version of its code
///
/// A file of a package without a problem one of whose plugins runs (it is
/// on and the package's plugins are approved), by the checksum of the
/// package's files (`checksum` of its plugins in `GET /api/views`): its
/// modules
/// (`.js`, `.mjs`, served as JavaScript, so a browser imports them),
/// stylesheets, sounds, data, fonts and images; the manifest and texts
/// are not served. Only while the package's checksum is the one in the
/// address: an address of an older version of its code names no file. So
/// the file never changes under its address, and it may be kept for good.
/// Relative imports between the modules of its plugins stay at its
/// checksum.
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
        ("id" = String, Path, description = "The package's id"),
        ("checksum" = String, Path, description = "The checksum of the package's files"),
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
                                            file to serve: a package without a plugin that \
                                            runs, one with a problem, another checksum than the \
                                            package's, a manifest or a text, a path against the \
                                            rules or a link (`not_found`)"),
    )
)]
async fn versioned_file(
    State(state): State<ExtensionState>,
    Path((id, checksum, path)): Path<(String, String, String)>,
) -> Response {
    let app = state.app.clone();
    let served = tokio::task::spawn_blocking(move || {
        let file = app.extensions().plugin_file(&id, &checksum, &path)?;
        let package = app.extensions().get(&id)?;
        let states = app.roster().db().extension_states()?;
        if package
            .parts_of(ExtensionKind::Plugin)
            .any(|plugin| states.plugin_runs(&part_id(&id, &plugin.id)))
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
