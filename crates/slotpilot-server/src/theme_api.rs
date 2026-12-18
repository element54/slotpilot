//! Themes, the look of the pages: which there are and what each sets,
//! read by anyone, and the theme chosen per area, chosen by
//! administrators. `GET /api/appearance` is what every page loads before
//! it shows itself: the theme of the display (race views and what covers
//! them) and of the interface (every other page), each as the UI applies
//! it ([`ThemeDto`]), with the choice as stored and the revision of the
//! look, which the status carries too. `GET /api/themes` lists the
//! themes, `GET /api/themes/{id}` gives one (a display's own theme of a
//! preset or link). `PUT /api/settings/appearance` chooses.
//!
//! A theme's files are given as addresses of
//! `GET /api/extensions/{id}/files/{*path}` (`extension_api.rs`) with the
//! start of the hash of their content as `v`, so a browser keeps each as
//! long as it is the same. `ui/src/lib/api.ts` mirrors it; the themes
//! themselves are `slotpilot_store::extensions`.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_store::theme::{Fit, FontStyle, Images, Weight};
use slotpilot_store::{Appearance, CheckedPackage, Role, STANDARD_THEME, ThemeEntry};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::extension_api::ExtensionProblem;
use crate::openapi::NeedsLogin;
use crate::protocol::AppearanceNotice;

#[derive(Clone)]
pub struct ThemeState {
    pub auth: Auth,
    /// The themes (the app's extension packages) and the theme chosen
    /// per area.
    pub app: App,
}

pub fn router(state: ThemeState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<ThemeState> {
    OpenApiRouter::new()
        .routes(routes!(appearance))
        .routes(routes!(list))
        .routes(routes!(theme))
        .routes(routes!(choose))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` where it may block.
async fn blocking<T: Send + 'static>(
    state: &ThemeState,
    work: impl FnOnce(&ThemeState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    tokio::task::spawn_blocking(move || work(&state))
        .await
        .unwrap_or_else(|error| Err(internal(error)))
}

/// A theme as the UI applies it: its values as checked, its fonts and
/// images with the addresses of their files. The standard sets nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Theme)]
pub struct ThemeDto {
    pub id: String,
    /// The name its manifest gives (`Standard` for the standard); the UI
    /// shows its own names for the built-in themes.
    pub name: String,
    /// Its manifest's version; `null` for the standard.
    #[schema(required = true)]
    pub version: Option<String>,
    /// The standard or built into SlotPilot: neither changed nor deleted.
    pub builtin: bool,
    /// Colours in the light colour scheme by design value (the CSS custom
    /// property without `--`), each in hex (`#rgb`, `#rrggbb`,
    /// `#rrggbbaa`). What a theme leaves out comes from the standard.
    pub light: BTreeMap<String, String>,
    /// Colours in the dark colour scheme, as `light`.
    pub dark: BTreeMap<String, String>,
    /// Fonts by slot: `text`, `numbers`, `headings`; a slot left out has
    /// the standard's font.
    pub fonts: BTreeMap<String, ThemeFontDto>,
    /// The logo per colour scheme. Where only one is given, it is shown
    /// in both.
    pub logo: ThemeImagesDto,
    /// The background image of the display area per colour scheme (where
    /// only one is given, it is shown in both), and how it fills the
    /// page.
    pub background: ThemeBackgroundDto,
}

/// A font of a theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ThemeFont)]
pub struct ThemeFontDto {
    /// The family: letters, digits, spaces, `_` and `-`. Without files a
    /// font bundled with SlotPilot (`slotpilot.bundled-fonts.json`) or
    /// one every browser has (`system-ui`, `sans-serif`, `serif`,
    /// `monospace`).
    pub family: String,
    /// The theme's own files of the family; empty for a bundled or
    /// generic family.
    pub files: Vec<ThemeFontFileDto>,
}

/// A file of a theme's own font.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ThemeFontFile)]
pub struct ThemeFontFileDto {
    /// Where it is served: `/api/extensions/<id>/files/<path>?v=<hash>`.
    pub url: String,
    /// The weights it covers as CSS writes them, one (`400`) or a range
    /// (`100 900`); `null`: not given.
    #[schema(required = true)]
    pub weight: Option<String>,
    /// `normal` or `italic`; `null`: not given.
    #[schema(required = true)]
    pub style: Option<FontStyleDto>,
}

/// The style of a font file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ThemeFontStyle)]
#[serde(rename_all = "snake_case")]
pub enum FontStyleDto {
    Normal,
    Italic,
}

/// Images of a theme per colour scheme, as addresses
/// (`/api/extensions/<id>/files/<path>?v=<hash>`); `null`: none given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ThemeImages)]
pub struct ThemeImagesDto {
    #[schema(required = true)]
    pub light: Option<String>,
    #[schema(required = true)]
    pub dark: Option<String>,
}

/// The background image of the display area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ThemeBackground)]
pub struct ThemeBackgroundDto {
    #[serde(flatten)]
    #[schema(inline)]
    pub images: ThemeImagesDto,
    /// How it fills the page: `cover` (the default), `contain` or `tile`.
    pub fit: ThemeFitDto,
}

/// How a background image fills the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ThemeFit)]
#[serde(rename_all = "snake_case")]
pub enum ThemeFitDto {
    Cover,
    Contain,
    Tile,
}

/// Where the file `path` of the package `id` is served, with the start of
/// the hash of its content.
fn file_url(id: &str, path: &str, checked: &CheckedPackage) -> String {
    let hash = checked
        .files
        .get(path)
        .map(|file| file.hash.as_str())
        .unwrap_or_default();
    // Ids and paths are of `A-Z a-z 0-9 . _ -` and `/` only: nothing to
    // encode.
    format!("/api/extensions/{id}/files/{path}?v={hash}")
}

fn images_dto(id: &str, images: &Images, checked: &CheckedPackage) -> ThemeImagesDto {
    let url = |path: &Option<String>| path.as_deref().map(|path| file_url(id, path, checked));
    ThemeImagesDto {
        light: url(&images.light),
        dark: url(&images.dark),
    }
}

fn weight_text(weight: Weight) -> String {
    match weight {
        Weight::One(weight) => weight.to_string(),
        Weight::Range(from, to) => format!("{from} {to}"),
    }
}

/// The theme `entry` as the UI applies it; `None` for one with a problem.
pub fn theme_dto(entry: &ThemeEntry) -> Option<ThemeDto> {
    if entry.problem.is_some() {
        return None;
    }
    let mut dto = ThemeDto {
        id: entry.id.clone(),
        name: entry.name.clone(),
        version: entry.version.clone(),
        builtin: entry.builtin,
        light: BTreeMap::new(),
        dark: BTreeMap::new(),
        fonts: BTreeMap::new(),
        logo: ThemeImagesDto::default(),
        background: ThemeBackgroundDto {
            images: ThemeImagesDto::default(),
            fit: ThemeFitDto::Cover,
        },
    };
    // The standard has no package; it sets nothing.
    let Some(checked) = &entry.checked else {
        return Some(dto);
    };
    let Some(theme) = &checked.manifest.theme else {
        return Some(dto);
    };
    let id = entry.id.as_str();
    dto.light = theme.light.clone();
    dto.dark = theme.dark.clone();
    dto.fonts = theme
        .fonts
        .iter()
        .map(|(slot, font)| {
            let files = font
                .files
                .iter()
                .map(|file| ThemeFontFileDto {
                    url: file_url(id, &file.file, checked),
                    weight: file.weight.map(weight_text),
                    style: file.style.map(|style| match style {
                        FontStyle::Normal => FontStyleDto::Normal,
                        FontStyle::Italic => FontStyleDto::Italic,
                    }),
                })
                .collect();
            (
                slot.clone(),
                ThemeFontDto {
                    family: font.family.clone(),
                    files,
                },
            )
        })
        .collect();
    dto.logo = images_dto(id, &theme.logo, checked);
    dto.background = ThemeBackgroundDto {
        images: images_dto(id, &theme.background.images, checked),
        fit: match theme.background.fit.unwrap_or_default() {
            Fit::Cover => ThemeFitDto::Cover,
            Fit::Contain => ThemeFitDto::Contain,
            Fit::Tile => ThemeFitDto::Tile,
        },
    };
    Some(dto)
}

/// The theme `id` as the UI applies it: `unknown_theme` if there is no
/// such theme, `theme_unusable` if it has a problem.
fn usable_theme(state: &ThemeState, id: &str) -> Result<ThemeDto, ApiError> {
    let entry = state
        .app
        .extensions()
        .theme(id)
        .map_err(internal)?
        .ok_or(ApiError::Code(ErrorCode::UnknownTheme))?;
    if let Some(problem) = &entry.problem {
        return Err(ApiError::Code(ErrorCode::ThemeUnusable)
            .with_reason(problem.reason.code())
            .with_detail(format!("the theme {id:?} has a problem: {problem}")));
    }
    theme_dto(&entry).ok_or(ApiError::Code(ErrorCode::ThemeUnusable))
}

/// The theme chosen per area, as stored: `null` for the standard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = ChosenThemes)]
pub struct ChosenDto {
    /// The id of the theme of the display: the race views and what covers
    /// them.
    #[schema(required = true)]
    pub display: Option<String>,
    /// The id of the theme of the interface: every other page.
    #[schema(required = true)]
    pub interface: Option<String>,
}

/// The look of every page: the theme of each area as the UI applies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Appearance)]
pub struct AppearanceDto {
    /// The theme of the display; `null`: the standard, also when the
    /// theme chosen is gone or has a problem.
    #[schema(required = true)]
    pub display: Option<ThemeDto>,
    /// The theme of the interface, as `display`.
    #[schema(required = true)]
    pub interface: Option<ThemeDto>,
    /// The theme chosen per area as stored: differs from what applies
    /// when the theme chosen is gone or has a problem.
    pub chosen: ChosenDto,
    /// The revision of the look, as the status carries it.
    pub revision: u64,
}

/// What applies with the choice `notice`.
fn appearance_dto(state: &ThemeState, notice: AppearanceNotice) -> Result<AppearanceDto, ApiError> {
    let applied = |chosen: &Option<String>| -> Result<Option<ThemeDto>, ApiError> {
        let Some(id) = chosen else {
            return Ok(None);
        };
        Ok(state
            .app
            .extensions()
            .theme(id)
            .map_err(internal)?
            .as_ref()
            .and_then(theme_dto))
    };
    Ok(AppearanceDto {
        display: applied(&notice.display)?,
        interface: applied(&notice.interface)?,
        chosen: ChosenDto {
            display: notice.display,
            interface: notice.interface,
        },
        revision: notice.revision,
    })
}

/// The look of every page
///
/// The theme of the display (the race views and what covers them) and of
/// the interface (every other page), each with what it sets and the
/// addresses of its files, `null` for the standard. A theme chosen that is
/// gone or has a problem gives the standard; `chosen` names it still.
/// Load it again when `revision` differs from the status's
/// `appearance.revision`.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/appearance",
    tag = "themes",
    operation_id = "getAppearance",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The look", body = AppearanceDto))
)]
async fn appearance(State(state): State<ThemeState>) -> ApiResult<Json<AppearanceDto>> {
    blocking(&state, |state| {
        appearance_dto(state, state.app.appearance()).map(Json)
    })
    .await
}

/// A theme in the list of themes.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ThemeSummary)]
struct ThemeSummaryDto {
    id: String,
    /// The name its manifest gives (`Standard` for the standard, the
    /// folder's name if the manifest cannot say it).
    name: String,
    #[schema(required = true)]
    version: Option<String>,
    /// The standard or built into SlotPilot: neither changed nor deleted.
    builtin: bool,
    /// Why it cannot be used; missing for one that can.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    problem: Option<ExtensionProblem>,
}

/// List the themes
///
/// The themes to choose from: the standard (`standard`) first, then those
/// built into SlotPilot and those uploaded, each sorted by id; one
/// uploaded with a problem is listed with it and cannot be chosen.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/themes",
    tag = "themes",
    operation_id = "listThemes",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The themes", body = Vec<ThemeSummaryDto>))
)]
async fn list(State(state): State<ThemeState>) -> ApiResult<Json<Vec<ThemeSummaryDto>>> {
    blocking(&state, |state| {
        let themes = state.app.extensions().themes().map_err(internal)?;
        Ok(Json(
            themes
                .into_iter()
                .map(|theme| ThemeSummaryDto {
                    id: theme.id,
                    name: theme.name,
                    version: theme.version,
                    builtin: theme.builtin,
                    problem: theme.problem.map(ExtensionProblem::from),
                })
                .collect(),
        ))
    })
    .await
}

/// A theme
///
/// What the theme sets, with the addresses of its files, as the UI
/// applies it; the standard (`standard`) sets nothing.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/themes/{id}",
    tag = "themes",
    operation_id = "getTheme",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The theme's id")),
    responses(
        (status = OK, description = "The theme", body = ThemeDto),
        (status = NOT_FOUND, description = "No such theme (`unknown_theme`)"),
        (status = CONFLICT, description = "The theme has a problem (`theme_unusable`, with \
                                           `reason`)"),
    )
)]
async fn theme(
    State(state): State<ThemeState>,
    Path(id): Path<String>,
) -> ApiResult<Json<ThemeDto>> {
    blocking(&state, move |state| usable_theme(state, &id).map(Json)).await
}

/// Choose the theme of each area
///
/// The theme of the display and of the interface, each an id of
/// `GET /api/themes` without a problem; `null` or `standard` for the
/// standard. Every page takes it at once: the revision of the look
/// changes.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/settings/appearance",
    tag = "themes",
    operation_id = "setAppearance",
    extensions(("x-stability" = json!("experimental"))),
    request_body = ChosenDto,
    responses(
        (status = OK, description = "The look as chosen", body = AppearanceDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such theme (`unknown_theme`, with the area as \
                                            `field`)"),
        (status = CONFLICT, description = "The theme has a problem (`theme_unusable`, with the \
                                           area as `field` and `reason`)"),
        NeedsLogin,
    )
)]
async fn choose(
    State(state): State<ThemeState>,
    headers: HeaderMap,
    body: Result<Json<ChosenDto>, JsonRejection>,
) -> ApiResult<Json<AppearanceDto>> {
    let token = credential(&headers);
    let Json(body) = body?;
    blocking(&state, move |state| {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        let standard = |id: Option<String>| id.filter(|id| id != STANDARD_THEME);
        let chosen = Appearance {
            display: standard(body.display),
            interface: standard(body.interface),
        };
        let notice = state.app.set_appearance(chosen, |chosen| {
            for (area, id) in [
                ("display", &chosen.display),
                ("interface", &chosen.interface),
            ] {
                if let Some(id) = id {
                    usable_theme(state, id).map_err(|refused| refused.with_field(area))?;
                }
            }
            Ok::<(), ApiError>(())
        })?;
        appearance_dto(state, notice).map(Json)
    })
    .await
}

#[cfg(test)]
mod tests;
