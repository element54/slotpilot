//! Layouts, race views of one's own, read by anyone: every display may
//! show one. `GET /api/layouts` lists the packages of the kind `layout` in
//! the data folder, each with whether it is on and its problem if it has
//! one; `GET /api/layouts/{id}` gives one as the UI draws it. The race
//! views built into the UI are no packages and not listed. What a display
//! shows is `GET /api/views` (`views_api.rs`): the layouts that are on and
//! usable, with the revision the status carries.
//!
//! Administrators make layouts (`POST /api/layouts`, from a name: the
//! starter layout, a copy of another layout or a layout given whole, such
//! as one of the race views built into the UI as a template) and change
//! them: the name and the whole layout at once with
//! `PUT /api/layouts/{id}`, an image at a time by its path in the package
//! with `PUT|DELETE /api/layouts/{id}/files/{*path}`. An image is put
//! first and named by the layout after. What is not taken is
//! `layout_invalid` with the `reason` and the `field` in the body
//! (`layout.variants.wide.blocks[3].x`, `name`) or the `file`. Each
//! answers with the layout as `GET` gives it and changes the revision of
//! the views. Switching a layout off and on is
//! `PUT /api/extensions/{id}/enabled`, deleting it
//! `DELETE /api/extensions/{id}` (`extension_api.rs`).
//!
//! A layout's images are given as addresses of
//! `GET /api/extensions/{id}/files/{*path}` (`extension_api.rs`) with the
//! start of the hash of their content as `v`, as a theme's are.
//! `ui/src/lib/api.ts` mirrors it; the layouts themselves are
//! `slotpilot_store::extensions` and `slotpilot_store::layout_file`.

use std::collections::BTreeMap;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use slotpilot_store::extension_state::ExtensionStates;
use slotpilot_store::extensions::{LayoutEntry, MAX_IMAGE_BYTES};
use slotpilot_store::layout_file::{LayoutFile, VariantName};
use slotpilot_store::{ExtensionError, ExtensionKind, LayoutChange, LayoutStart, Role};
use utoipa::ToSchema;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::extension_api::ExtensionProblem;
use crate::openapi::NeedsLogin;
use crate::theme_api::file_url;

#[derive(Clone)]
pub struct LayoutState {
    pub auth: Auth,
    /// The layouts (the app's extension packages), whether each is on (the
    /// app's database), and the revision of the views.
    pub app: App,
}

pub fn router(state: LayoutState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<LayoutState> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(layout, update))
        // Room for the largest image.
        .routes(routes!(put_file, delete_file).layer(DefaultBodyLimit::max(
            usize::try_from(MAX_IMAGE_BYTES).unwrap_or(usize::MAX),
        )))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` where it may block.
async fn blocking<T: Send + 'static>(
    state: &LayoutState,
    work: impl FnOnce(&LayoutState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    tokio::task::spawn_blocking(move || work(&state))
        .await
        .unwrap_or_else(|error| Err(internal(error)))
}

/// Runs `work` where it may block, after checking for an administrator.
async fn admin<T: Send + 'static>(
    state: &LayoutState,
    headers: &HeaderMap,
    work: impl FnOnce(&LayoutState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let token = credential(headers);
    blocking(state, move |state| {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        work(state)
    })
    .await
}

/// Whether each package is on, as the database keeps it.
pub(crate) fn states(app: &App) -> Result<ExtensionStates, ApiError> {
    app.roster().db().extension_states().map_err(internal)
}

/// A layout in the list of layouts.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = LayoutSummary)]
struct SummaryDto {
    id: String,
    /// The name its manifest gives (the folder's name if the manifest
    /// cannot say it).
    name: String,
    #[schema(required = true)]
    version: Option<String>,
    /// Whether it is on: only a layout that is on is shown on displays
    /// (`GET /api/views`). A new layout is on.
    enabled: bool,
    /// The variants it has, in the order `wide`, `tall`, `phone`; none for
    /// a layout with a problem.
    variants: Vec<VariantName>,
    /// Why it cannot be used; missing for one that can.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    problem: Option<ExtensionProblem>,
}

/// A layout as the UI draws it: the layout as its manifest holds it, every
/// default filled in, whether it is on, and the address of each image it
/// names.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = LayoutDetail)]
pub struct DetailDto {
    pub id: String,
    /// The name its manifest gives.
    pub name: String,
    /// Its manifest's version.
    pub version: String,
    /// Whether it is on: only a layout that is on is shown on displays.
    pub enabled: bool,
    #[schema(value_type = slotpilot_store::layout_file::LayoutFile)]
    pub layout: LayoutFile,
    /// Where each image the layout names is served, by its path in the
    /// package: `/api/extensions/<id>/files/<path>?v=<hash>`.
    pub files: BTreeMap<String, String>,
}

/// The layout `entry` as the UI draws it; `None` for one with a problem.
pub fn detail_dto(entry: &LayoutEntry, enabled: bool) -> Option<DetailDto> {
    let checked = entry.checked.as_ref()?;
    let layout = entry.layout()?;
    let files = layout
        .files()
        .into_iter()
        .map(|used| {
            let url = file_url(&entry.id, &used.path, checked);
            (used.path, url)
        })
        .collect();
    Some(DetailDto {
        id: entry.id.clone(),
        name: entry.name.clone(),
        version: checked.manifest.version.clone(),
        enabled,
        layout: layout.clone(),
        files,
    })
}

/// The answer to an error of a layout being read, made or changed.
fn refusal(error: ExtensionError) -> ApiError {
    let detail = error.to_string();
    match error {
        ExtensionError::Invalid(invalid) => {
            // The store names a field as the manifest does, which is the
            // body's form too: `layout.variants.wide.blocks[3].x`, `name`.
            let mut refused = ApiError::Code(ErrorCode::LayoutInvalid)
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
        ExtensionError::Unknown(_) => ApiError::Code(ErrorCode::UnknownLayout),
        ExtensionError::Unusable(invalid) => ApiError::Code(ErrorCode::LayoutUnusable)
            .with_reason(invalid.reason.code())
            .with_detail(detail),
        ExtensionError::TooLarge => ApiError::Code(ErrorCode::TooLarge),
        error => internal(error),
    }
}

/// The layout `id` that can be used: `unknown_layout` if there is no
/// package of the kind `layout` with this id, `layout_unusable` (with the
/// `reason`) if it has a problem.
fn usable_layout(state: &LayoutState, id: &str) -> Result<LayoutEntry, ApiError> {
    let entry = state
        .app
        .extensions()
        .layout(id)
        .map_err(internal)?
        .ok_or(ApiError::Code(ErrorCode::UnknownLayout))?;
    if let Some(problem) = &entry.problem {
        return Err(ApiError::Code(ErrorCode::LayoutUnusable)
            .with_reason(problem.reason.code())
            .with_detail(format!("the layout {id:?} has a problem: {problem}")));
    }
    Ok(entry)
}

/// The layout `entry` as `GET` gives it, with whether it is on.
fn detail_of(state: &LayoutState, entry: &LayoutEntry) -> Result<DetailDto, ApiError> {
    let enabled = states(&state.app)?.is_enabled(&entry.id, ExtensionKind::Layout);
    detail_dto(entry, enabled).ok_or_else(|| {
        let problem = entry
            .problem
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        internal(format!("the layout {} has a problem: {problem}", entry.id))
    })
}

/// The layout made or changed, as `GET` gives it; every display hears of
/// the change.
fn changed(state: &LayoutState, entry: &LayoutEntry) -> Result<DetailDto, ApiError> {
    state.app.views_changed();
    detail_of(state, entry)
}

/// List the layouts
///
/// The layouts, race views of one's own: the packages of the kind
/// `layout` in the data folder, sorted by id, each with whether it is on
/// and the variants it has; one with a problem is listed with it and
/// without variants, and can be neither shown nor changed. The race views
/// built into the UI are not listed.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/layouts",
    tag = "layouts",
    operation_id = "listLayouts",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The layouts", body = Vec<SummaryDto>))
)]
async fn list(State(state): State<LayoutState>) -> ApiResult<Json<Vec<SummaryDto>>> {
    blocking(&state, |state| {
        let layouts = state.app.extensions().layouts().map_err(internal)?;
        let states = states(&state.app)?;
        Ok(Json(
            layouts
                .into_iter()
                .map(|layout| SummaryDto {
                    enabled: states.is_enabled(&layout.id, ExtensionKind::Layout),
                    variants: layout
                        .layout()
                        .map(|file| file.variants.present().map(|(name, _)| name).collect())
                        .unwrap_or_default(),
                    id: layout.id,
                    name: layout.name,
                    version: layout.version,
                    problem: layout.problem.map(ExtensionProblem::from),
                })
                .collect(),
        ))
    })
    .await
}

/// A layout
///
/// The layout as the UI draws it: its variants with their grids and
/// blocks as the manifest holds them, every default filled in, whether it
/// is on, and the address of each image it names. Also a layout that is
/// off.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/layouts/{id}",
    tag = "layouts",
    operation_id = "getLayout",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The layout's id")),
    responses(
        (status = OK, description = "The layout", body = DetailDto),
        (status = NOT_FOUND, description = "No such layout (`unknown_layout`)"),
        (status = CONFLICT, description = "The layout has a problem (`layout_unusable`, with \
                                           `reason`)"),
    )
)]
async fn layout(
    State(state): State<LayoutState>,
    Path(id): Path<String>,
) -> ApiResult<Json<DetailDto>> {
    blocking(&state, move |state| {
        let entry = usable_layout(state, &id)?;
        detail_of(state, &entry).map(Json)
    })
    .await
}

/// A layout to make.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = NewLayout)]
struct NewLayoutDto {
    /// Its name, 1 to 60 characters; its id is made from it.
    name: String,
    /// The id of a layout to copy, with its layout and images: one of
    /// `GET /api/layouts` without a problem, also one that is off. Not
    /// together with `layout`.
    #[serde(default)]
    #[schema(nullable = false)]
    copy_of: Option<String>,
    /// The layout to start from, given whole, as `GET` gives one, such as
    /// a race view built into the UI as a template; it can name no image.
    /// Not together with `copy_of`. Neither: the starter layout.
    #[serde(default)]
    #[schema(value_type = Option<slotpilot_store::layout_file::LayoutFile>, nullable = false)]
    layout: Option<Value>,
}

/// What a layout's name and layout become. The shape of a `LayoutDetail`
/// is taken as it is (`id`, `version`, `enabled` and `files` are ignored),
/// so a layout read can be sent back changed.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = LayoutChange)]
struct LayoutChangeDto {
    /// 1 to 60 characters.
    name: String,
    /// The whole layout, as `GET` gives it; a value with a default may be
    /// left out. Images are paths in the package, put there first.
    #[schema(value_type = slotpilot_store::layout_file::LayoutFile)]
    layout: Value,
}

/// Make a layout
///
/// A layout of one's own, on at once: the starter layout (the logo, the
/// clock, the lane cards and the standings, in all three variants), a
/// copy of another layout with its layout and images (`copy_of`), or the
/// layout given (`layout`, such as a race view built into the UI as a
/// template). Its id comes from the name: letters and digits in lower
/// case, the rest `-`, at most 40 characters, `-2`, `-3`, … where it is
/// taken, never one reserved, so never the id of a race view built into
/// the UI (`TV` gives `tv-2`).
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/layouts",
    tag = "layouts",
    operation_id = "createLayout",
    extensions(("x-stability" = json!("experimental"))),
    request_body = NewLayoutDto,
    responses(
        (status = CREATED, description = "The layout made", body = DetailDto),
        (status = BAD_REQUEST, description = "Not the expected JSON, or both `copy_of` and \
                                              `layout` (`bad_request`), or a name that is \
                                              blank or too long, or a layout given against the \
                                              rules (`layout_invalid`, with `field`, e.g. \
                                              `name` or `layout.variants.wide.blocks[3].x`, and \
                                              `reason`)"),
        (status = NOT_FOUND, description = "No layout to copy with that id (`unknown_layout`)"),
        (status = CONFLICT, description = "The layout to copy has a problem \
                                           (`layout_unusable`, with `reason`)"),
        NeedsLogin,
    )
)]
async fn create(
    State(state): State<LayoutState>,
    headers: HeaderMap,
    body: Result<Json<NewLayoutDto>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<DetailDto>)> {
    let body = body.map(|Json(body)| body);
    admin(&state, &headers, move |state| {
        let body = body?;
        let start = match (&body.copy_of, &body.layout) {
            (Some(_), Some(_)) => {
                return Err(ApiError::Code(ErrorCode::BadRequest)
                    .with_detail("give `copy_of` or `layout`, not both"));
            }
            (Some(id), None) => LayoutStart::CopyOf(id),
            (None, Some(layout)) => LayoutStart::Given(layout),
            (None, None) => LayoutStart::Starter,
        };
        let entry = state
            .app
            .extensions()
            .create_layout(&body.name, start)
            .map_err(refusal)?;
        Ok((StatusCode::CREATED, Json(changed(state, &entry)?)))
    })
    .await
}

/// Change a layout
///
/// Its name and the whole layout at once: every variant with its grid
/// and blocks; a variant left out is gone, a value with a default left out
/// gets it. The layout names images by their path in the package, so put
/// an image first (`PUT /api/layouts/{id}/files/{*path}`) and name it
/// here. The images the layout named and names no longer are removed. Its
/// version, author, description and licence stay, and so does whether it
/// is on.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/layouts/{id}",
    tag = "layouts",
    operation_id = "updateLayout",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The layout's id")),
    request_body = LayoutChangeDto,
    responses(
        (status = OK, description = "The layout as changed", body = DetailDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a value \
                                              against the rules (`layout_invalid`, with `field`, \
                                              e.g. `layout.variants.wide.blocks[3].x` or `name`, \
                                              and `reason`)"),
        (status = NOT_FOUND, description = "No such layout (`unknown_layout`)"),
        (status = CONFLICT, description = "The layout has a problem (`layout_unusable`, with \
                                           `reason`)"),
        NeedsLogin,
    )
)]
async fn update(
    State(state): State<LayoutState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<LayoutChangeDto>, JsonRejection>,
) -> ApiResult<Json<DetailDto>> {
    let body = body.map(|Json(body)| body);
    admin(&state, &headers, move |state| {
        let body = body?;
        let change = LayoutChange {
            name: body.name,
            layout: body.layout,
        };
        let entry = state
            .app
            .extensions()
            .update_layout(&id, &change)
            .map_err(refusal)?;
        changed(state, &entry).map(Json)
    })
    .await
}

/// Put an image into a layout
///
/// The request body is the image, its type told by its first bytes, which
/// must fit the extension of the path: `.png`, `.jpg`, `.jpeg`, `.webp`
/// or `.svg`, at most 10 MiB and 8192 pixels a side; an SVG image is kept
/// with only its harmless parts. An image at the path is replaced. The
/// layout is not changed: name the image with `PUT /api/layouts/{id}`
/// after (blocks `image` and `logo`); until then the answer does not list
/// it. Paths such as `images/sponsor.png` are suggested.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/layouts/{id}/files/{*path}",
    tag = "layouts",
    operation_id = "putLayoutFile",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The layout's id"),
        ("path" = String, Path, description = "The image's path in the package, e.g. \
                                               `images/sponsor.png`: letters, digits, `.`, `_` and \
                                               `-` in each part, no part starting with `.`"),
    ),
    request_body(
        description = "The image",
        content(("image/png"), ("image/jpeg"), ("image/webp"), ("image/svg+xml"))
    ),
    responses(
        (status = OK, description = "The layout; its `files` have the image's new address once \
                                     the layout names it", body = DetailDto),
        (status = BAD_REQUEST, description = "A path against the rules or not of an image, \
                                              content that does not fit its extension, or an \
                                              image too large in pixels (`layout_invalid`, with \
                                              `file` and `reason`)"),
        (status = NOT_FOUND, description = "No such layout (`unknown_layout`)"),
        (status = CONFLICT, description = "The layout has a problem (`layout_unusable`, with \
                                           `reason`)"),
        (status = PAYLOAD_TOO_LARGE, description = "An image over 10 MiB (`too_large`)"),
        NeedsLogin,
    )
)]
async fn put_file(
    State(state): State<LayoutState>,
    headers: HeaderMap,
    Path((id, path)): Path<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<Json<DetailDto>> {
    let body = body.map_err(|rejection| {
        ApiError::Code(if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ErrorCode::TooLarge
        } else {
            ErrorCode::BadRequest
        })
    });
    admin(&state, &headers, move |state| {
        let body = body?;
        let entry = state
            .app
            .extensions()
            .put_layout_file(&id, &path, &body)
            .map_err(refusal)?;
        changed(state, &entry).map(Json)
    })
    .await
}

/// Take an image out of a layout
///
/// The image at the path is removed; one the layout still names is
/// refused, so change the layout first. A path with no image changes
/// nothing.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/layouts/{id}/files/{*path}",
    tag = "layouts",
    operation_id = "deleteLayoutFile",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The layout's id"),
        ("path" = String, Path, description = "The image's path in the package"),
    ),
    responses(
        (status = OK, description = "The layout without the image", body = DetailDto),
        (status = BAD_REQUEST, description = "A path against the rules or not of an image, or \
                                              an image the layout still names \
                                              (`layout_invalid`, with `file`, `reason` and, for \
                                              one named, `missing_file` with the `field` that \
                                              names it)"),
        (status = NOT_FOUND, description = "No such layout (`unknown_layout`)"),
        (status = CONFLICT, description = "The layout has a problem (`layout_unusable`, with \
                                           `reason`)"),
        NeedsLogin,
    )
)]
async fn delete_file(
    State(state): State<LayoutState>,
    headers: HeaderMap,
    Path((id, path)): Path<(String, String)>,
) -> ApiResult<Json<DetailDto>> {
    admin(&state, &headers, move |state| {
        let entry = state
            .app
            .extensions()
            .delete_layout_file(&id, &path)
            .map_err(refusal)?;
        changed(state, &entry).map(Json)
    })
    .await
}

#[cfg(test)]
mod tests;
