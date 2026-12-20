//! Plugins under `/api/plugins`, for administrators: the plugins of the
//! packages in the data folder (`<package>/<part>`), each with whether it
//! is on, whether its package's plugins are approved, the checksum of its
//! package's files, what its manifest carries and the values of its
//! settings; changing those settings; and the log of each plugin.
//!
//! A plugin's package is uploaded, exported and deleted as any package;
//! its plugins are approved together with
//! `PUT /api/extensions/{package}/approval` and each is switched on and off
//! with `PUT /api/extensions/{package}/parts/{part}/enabled`
//! (`extension_api.rs`). A new package's plugins are on but not approved:
//! approving them is the administrator's confirmation that their code may
//! run in the browsers of the displays, with the login of whoever looks at
//! them. A plugin's settings are checked against the form its manifest
//! describes (`Form::check_values`) and kept in the database
//! (`extension_state`, data `settings` of the plugin's row), never in the
//! package, so an export carries none. Its package's files are served by
//! the package's checksum at `/api/extensions/{package}/v/{checksum}/{*path}`,
//! and the displays read the plugins that run from `GET /api/views`
//! (`views_api.rs`), with the values of their settings in effect.
//!
//! The log (`plugin_log.rs`) holds what happened to a plugin in the
//! service and what went wrong with it in a browser:
//! `POST /api/plugins/{package}/{part}/log` is how SlotPilot's own code in
//! an administrator's browser reports an error of a plugin's module. Nothing
//! else of a plugin runs in the service in this version.
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/extensions.ts`).

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use slotpilot_store::extension_state::ExtensionStates;
use slotpilot_store::extensions::{PluginEntry, write_lock};
use slotpilot_store::form::{Form, ValueProblem};
use slotpilot_store::plugin_file::{PluginBlock, PluginFile, PluginView, Role as PluginRole};
use slotpilot_store::{ExtensionKind, Role, part_id};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::extension_api::ExtensionProblem;
use crate::layout_api::states;
use crate::openapi::NeedsLogin;
use crate::plugin_log::{Entry, Level, NewEntry};

/// The key of a plugin's settings in its data (`extension_state`).
pub const SETTINGS: &str = "settings";

#[derive(Clone)]
pub struct PluginState {
    pub auth: Auth,
    /// The plugins (the app's extension packages), whether each is on and
    /// its settings (the app's database), their logs, and the revision of
    /// the views.
    pub app: App,
}

pub fn router(state: PluginState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<PluginState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(plugin))
        .routes(routes!(set_settings))
        .routes(routes!(log, report))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` where it may block, after checking for an administrator.
async fn admin<T: Send + 'static>(
    state: &PluginState,
    headers: &HeaderMap,
    work: impl FnOnce(&PluginState) -> Result<T, ApiError> + Send + 'static,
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

/// The plugin `id`; `unknown_plugin` if there is none.
fn entry(app: &App, id: &str) -> Result<PluginEntry, ApiError> {
    app.extensions()
        .plugin(id)
        .map_err(internal)?
        .ok_or(ApiError::Code(ErrorCode::UnknownPlugin))
}

/// The settings kept of the plugin `id`, as stored.
fn stored_settings(states: &ExtensionStates, id: &str) -> Map<String, Value> {
    states
        .data_of(id, ExtensionKind::Plugin, SETTINGS)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// Stands for the values of a plugin's settings in the specification: an
/// object of texts, numbers and switches by key.
pub(crate) struct SettingValues;

impl utoipa::PartialSchema for SettingValues {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{AdditionalProperties, ObjectBuilder, OneOfBuilder, Type};
        let of = |kind: Type| ObjectBuilder::new().schema_type(kind);
        ObjectBuilder::new()
            .schema_type(Type::Object)
            .additional_properties(Some(AdditionalProperties::RefOr(
                OneOfBuilder::new()
                    .item(of(Type::String))
                    .item(of(Type::Number))
                    .item(of(Type::Boolean))
                    .item(of(Type::Null))
                    .into(),
            )))
            .description(Some(
                "The values of a plugin's settings by key: a text, a choice or a colour as a \
                 string, a number as a number, a switch as `true` or `false`",
            ))
            .into()
    }
}

impl ToSchema for SettingValues {
    fn name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("PluginSettingValues")
    }
}

/// A race view of a plugin, with its id among the race views.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PluginViewEntry)]
pub(crate) struct ViewDto {
    /// Its id among the race views: the plugin's id, or the plugin's id
    /// and its name (`lap-board/board.split`).
    id: String,
    #[serde(flatten)]
    view: PluginView,
}

/// A block of a plugin, with its type.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PluginBlockEntry)]
pub(crate) struct BlockDto {
    /// Its type, as a layout names it: `<plugin id>.<name>`
    /// (`lap-board/board.laps`).
    #[serde(rename = "type")]
    block_type: String,
    #[serde(flatten)]
    block: PluginBlock,
}

fn views_of(id: &str, plugin: &PluginFile) -> Vec<ViewDto> {
    plugin
        .views
        .iter()
        .map(|view| ViewDto {
            id: view.view_id(id),
            view: view.clone(),
        })
        .collect()
}

fn blocks_of(id: &str, plugin: &PluginFile) -> Vec<BlockDto> {
    plugin
        .blocks
        .iter()
        .map(|block| BlockDto {
            block_type: block.block_type(id),
            block: block.clone(),
        })
        .collect()
}

/// What the manifest of a plugin carries, every default filled in.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PluginPart)]
struct PartDto {
    /// The rights it asks for: `read` in this version.
    role: PluginRole,
    /// The additions to the interface it needs.
    features: Vec<String>,
    /// Its own settings, which an administrator fills in.
    #[schema(value_type = slotpilot_store::form::Form)]
    settings: Form,
    /// The race views it brings, each with its id among the race views.
    views: Vec<ViewDto>,
    /// The blocks it brings for layouts, each with its type.
    blocks: Vec<BlockDto>,
}

/// A plugin as administrators see it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Plugin)]
struct PluginDto {
    /// `<package>/<part>`.
    id: String,
    /// The id of its package.
    package: String,
    /// The name its manifest gives (its id within the package if the
    /// manifest cannot say it).
    name: String,
    /// Its package's version.
    #[schema(required = true)]
    version: Option<String>,
    /// Whether it is on. It runs (given to displays, `GET /api/views`, its
    /// package's files served) only while it is on and approved. A new
    /// plugin is on.
    enabled: bool,
    /// Whether it is approved: its package's plugins are approved, and it
    /// was one of them when they were; a new package's are not.
    approved: bool,
    /// The SHA-256 of its package's files (64 hexadecimal digits), which
    /// names this version of its code; `null` for a plugin with a problem.
    #[schema(required = true)]
    checksum: Option<String>,
    /// Why it cannot be used; missing for one that can.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    problem: Option<ExtensionProblem>,
    /// What its manifest carries; `null` for a plugin with a problem.
    #[schema(required = true)]
    plugin: Option<PartDto>,
    /// The values of its settings an administrator gave, by key, those its
    /// form still takes; a field without one has its default.
    #[schema(value_type = SettingValues)]
    settings: BTreeMap<String, Value>,
}

fn plugin_dto(entry: PluginEntry, states: &ExtensionStates) -> PluginDto {
    let enabled = states.is_enabled(&entry.id, ExtensionKind::Plugin);
    let approved = states.plugin_approved(&entry.id);
    let stored = stored_settings(states, &entry.id);
    let checksum = entry.checksum().map(str::to_owned);
    let (plugin, settings) = match entry.plugin() {
        Some(plugin) => (
            Some(PartDto {
                role: plugin.role,
                features: plugin.features.clone(),
                settings: plugin.settings.clone(),
                views: views_of(&entry.id, plugin),
                blocks: blocks_of(&entry.id, plugin),
            }),
            plugin.settings.kept_values(&stored).into_iter().collect(),
        ),
        None => (None, BTreeMap::new()),
    };
    PluginDto {
        id: entry.id,
        package: entry.package,
        name: entry.name,
        version: entry.version,
        enabled,
        approved,
        checksum,
        problem: entry.problem.map(ExtensionProblem::from),
        plugin,
        settings,
    }
}

/// A plugin as displays need it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ViewPlugin)]
pub(crate) struct ViewPluginDto {
    /// `<package>/<part>`.
    id: String,
    /// The name its manifest gives.
    name: String,
    /// Its package's version.
    version: String,
    /// The version of the extension interface it was made for.
    api: u32,
    /// The additions to the interface it needs.
    features: Vec<String>,
    /// The SHA-256 of its package's files, which names this version of its
    /// code.
    checksum: String,
    /// Where its package's files are served, ending with `/`:
    /// `/api/extensions/<package>/v/<checksum>/`. A module's path in the
    /// package goes after it, and relative imports between the package's
    /// modules stay within it.
    base: String,
    views: Vec<ViewDto>,
    blocks: Vec<BlockDto>,
    /// The values of its settings in effect, by key: those an
    /// administrator gave, else the defaults; a field with neither is
    /// left out.
    #[schema(value_type = SettingValues)]
    settings: BTreeMap<String, Value>,
}

/// The plugin `entry` as displays need it; `None` for one with a problem.
pub(crate) fn view_plugin(entry: &PluginEntry, states: &ExtensionStates) -> Option<ViewPluginDto> {
    let checked = entry.checked.as_ref()?;
    let plugin = entry.plugin()?;
    let stored = stored_settings(states, &entry.id);
    Some(ViewPluginDto {
        id: entry.id.clone(),
        name: entry.name.clone(),
        version: checked.manifest.version.clone(),
        api: checked.manifest.api,
        features: plugin.features.clone(),
        checksum: checked.checksum.clone(),
        base: format!("/api/extensions/{}/v/{}/", entry.package, checked.checksum),
        views: views_of(&entry.id, plugin),
        blocks: blocks_of(&entry.id, plugin),
        settings: plugin
            .settings
            .values_in_effect(&stored)
            .into_iter()
            .collect(),
    })
}

/// List the plugins
///
/// The plugins of the packages in the data folder (`<package>/<part>`),
/// sorted by id, each with whether it is on, whether its package's plugins
/// are approved, the checksum of its package's files, what its manifest
/// carries and the values of its settings; one of a package with a problem
/// with its problem.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/plugins",
    tag = "plugins",
    operation_id = "listPlugins",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The plugins", body = Vec<PluginDto>),
        NeedsLogin,
    )
)]
async fn list(
    State(state): State<PluginState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<PluginDto>>> {
    admin(&state, &headers, |state| {
        let plugins = state.app.extensions().plugins().map_err(internal)?;
        let states = states(&state.app)?;
        Ok(Json(
            plugins
                .into_iter()
                .map(|entry| plugin_dto(entry, &states))
                .collect(),
        ))
    })
    .await
}

/// A plugin
///
/// The plugin `<package>/<part>` as the list gives it, also one with a
/// problem.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/plugins/{package}/{part}",
    tag = "plugins",
    operation_id = "getPlugin",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the plugin's package"),
        ("part" = String, Path, description = "The plugin's id within its package"),
    ),
    responses(
        (status = OK, description = "The plugin", body = PluginDto),
        (status = NOT_FOUND, description = "No such plugin (`unknown_plugin`)"),
        NeedsLogin,
    )
)]
async fn plugin(
    State(state): State<PluginState>,
    headers: HeaderMap,
    Path((package, part)): Path<(String, String)>,
) -> ApiResult<Json<PluginDto>> {
    let id = part_id(&package, &part);
    admin(&state, &headers, move |state| {
        let entry = entry(&state.app, &id)?;
        Ok(Json(plugin_dto(entry, &states(&state.app)?)))
    })
    .await
}

/// `plugin_settings_invalid` for a value not taken.
fn settings_refusal(problem: ValueProblem) -> ApiError {
    ApiError::Code(ErrorCode::PluginSettingsInvalid)
        .with_reason(problem.code.as_str())
        .with_field(problem.key)
        .with_detail(problem.detail)
}

/// Change the settings of a plugin
///
/// The body is the value of every setting by its key, all at once: a text,
/// a choice or a colour as a string, a number as a number, a switch as
/// `true` or `false`. A setting left out, `null` or an empty text has
/// none, so its default applies. Each value is checked against the form
/// the plugin's manifest describes; the values are kept in the database,
/// not in the package (an export carries none), and stay when the plugin
/// is replaced by an upload, as far as its new form takes them. Changes
/// the revision of the views in the status, as displays read the values
/// with the plugin.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/plugins/{package}/{part}/settings",
    tag = "plugins",
    operation_id = "setPluginSettings",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the plugin's package"),
        ("part" = String, Path, description = "The plugin's id within its package"),
    ),
    request_body(content = SettingValues,
                 description = "The value of every setting by its key"),
    responses(
        (status = OK, description = "Changed", body = PluginDto),
        (status = BAD_REQUEST, description = "Not a JSON object (`bad_request`), or a value \
                                              not taken (`plugin_settings_invalid`, with \
                                              `field` the key and `reason` why)"),
        (status = NOT_FOUND, description = "No such plugin (`unknown_plugin`)"),
        (status = CONFLICT, description = "The plugin has a problem (`plugin_unusable`, with \
                                           `reason`)"),
        NeedsLogin,
    )
)]
async fn set_settings(
    State(state): State<PluginState>,
    headers: HeaderMap,
    Path((package, part)): Path<(String, String)>,
    body: Result<Json<BTreeMap<String, Value>>, JsonRejection>,
) -> ApiResult<Json<PluginDto>> {
    let body = body.map(|Json(body)| body);
    let id = part_id(&package, &part);
    admin(&state, &headers, move |state| {
        let values: Map<String, Value> = body?.into_iter().collect();
        {
            let db = state.app.roster().db();
            let _writing = write_lock();
            let entry = entry(&state.app, &id)?;
            let Some(plugin) = entry.plugin() else {
                let mut refused = ApiError::Code(ErrorCode::PluginUnusable);
                if let Some(problem) = &entry.problem {
                    refused = refused
                        .with_reason(problem.reason.code())
                        .with_detail(problem.detail.clone());
                }
                return Err(refused);
            };
            let kept = plugin
                .settings
                .check_values(&values)
                .map_err(settings_refusal)?;
            db.put_extension_data(&id, ExtensionKind::Plugin, SETTINGS, Value::Object(kept))
                .map_err(internal)?;
        }
        state
            .app
            .plugin_logs()
            .write(&id, Level::Info, NewEntry::text("settings changed"));
        state.app.views_changed();
        let entry = entry(&state.app, &id)?;
        Ok(Json(plugin_dto(entry, &states(&state.app)?)))
    })
    .await
}

#[derive(Debug, Deserialize)]
struct LogQuery {
    after: Option<u64>,
}

/// The entries of a plugin's log.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PluginLog)]
struct LogDto {
    /// Oldest first; at most the last 1000.
    entries: Vec<Entry>,
}

/// The log of a plugin
///
/// What happened to the plugin in the service (uploaded, approved or the
/// approval taken back, switched on or off, its settings changed) and what went wrong with it in a browser,
/// oldest first: the last 1000 entries since the service started, or
/// those after the number `after`.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/plugins/{package}/{part}/log",
    tag = "plugins",
    operation_id = "getPluginLog",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the plugin's package"),
        ("part" = String, Path, description = "The plugin's id within its package"),

        ("after" = Option<u64>, Query, description = "Only the entries after this number"),
    ),
    responses(
        (status = OK, description = "The entries", body = LogDto),
        (status = BAD_REQUEST, description = "`after` is no whole number (`bad_request`)"),
        (status = NOT_FOUND, description = "No such plugin (`unknown_plugin`)"),
        NeedsLogin,
    )
)]
async fn log(
    State(state): State<PluginState>,
    headers: HeaderMap,
    Path((package, part)): Path<(String, String)>,
    query: Result<Query<LogQuery>, axum::extract::rejection::QueryRejection>,
) -> ApiResult<Json<LogDto>> {
    let after = query
        .map(|Query(query)| query.after.unwrap_or(0))
        .map_err(|_| ApiError::Code(ErrorCode::BadRequest));
    let id = part_id(&package, &part);
    admin(&state, &headers, move |state| {
        let after = after?;
        entry(&state.app, &id)?;
        Ok(Json(LogDto {
            entries: state.app.plugin_logs().after(&id, after),
        }))
    })
    .await
}

/// What went wrong with a plugin in a browser.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = PluginLogReport)]
struct ReportDto {
    level: Level,
    /// What went wrong, e.g. the message of the error thrown; cut after
    /// 2000 characters.
    text: String,
    /// The file of the plugin it happened in, as the browser names it;
    /// cut after 300 characters.
    #[serde(default)]
    file: Option<String>,
    /// The line in `file`, from 1.
    #[serde(default)]
    line: Option<u32>,
    /// The column in `line`, from 1.
    #[serde(default)]
    column: Option<u32>,
}

/// Report a plugin's error in a browser
///
/// Writes an entry into the plugin's log: what SlotPilot's own code in an
/// administrator's browser reports when a module of the plugin cannot be
/// loaded or fails while it mounts. Taken only with an administrator's
/// login from a page of the service itself.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/plugins/{package}/{part}/log",
    tag = "plugins",
    operation_id = "reportPluginError",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the plugin's package"),
        ("part" = String, Path, description = "The plugin's id within its package"),
    ),
    request_body = ReportDto,
    responses(
        (status = NO_CONTENT, description = "Written"),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such plugin (`unknown_plugin`)"),
        NeedsLogin,
    )
)]
async fn report(
    State(state): State<PluginState>,
    headers: HeaderMap,
    Path((package, part)): Path<(String, String)>,
    body: Result<Json<ReportDto>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let body = body.map(|Json(body)| body);
    let id = part_id(&package, &part);
    admin(&state, &headers, move |state| {
        let report = body?;
        entry(&state.app, &id)?;
        state.app.plugin_logs().write(
            &id,
            report.level,
            NewEntry {
                text: report.text,
                file: report.file,
                line: report.line,
                column: report.column,
            },
        );
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests;
