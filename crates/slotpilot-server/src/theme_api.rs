//! Themes, the look of the pages: which there are and what each sets,
//! read by anyone, and the theme chosen per area, chosen by
//! administrators. `GET /api/appearance` is what every page loads before
//! it shows itself: the theme of the display (race views and what covers
//! them) and of the interface (every other page), each as the UI applies
//! it ([`ThemeDto`]), with the choice as stored and the revision of the
//! look, which the status carries too. `GET /api/themes` lists the
//! themes, `GET /api/themes/{package}/{part}` gives one of a package
//! (a display's own theme of a preset or link), `GET /api/themes/{package}`
//! the standard or a built-in one by its short id.
//! `PUT /api/settings/appearance` chooses.
//!
//! Administrators make themes (`POST /api/themes`, from a name, maybe as
//! a copy of another; a package of its own) and change those
//! (`PUT /api/themes/{package}/{part}`, a file at a time with
//! `PUT|DELETE /api/themes/{package}/{part}/files/{slot}`). Each change
//! raises the revision of the look; the standard and the built-in themes
//! are refused (`builtin_theme`), a theme of an uploaded package too
//! (`extension_read_only`), values against the rules as well
//! (`theme_invalid` with the `field`).
//!
//! A theme's files are given as addresses of
//! `GET /api/extensions/{id}/files/{*path}` (`extension_api.rs`) with the
//! start of the hash of their content as `v`, so a browser keeps each as
//! long as it is the same. `Api` in `ui/src/lib/api/client.ts` calls it (types
//! in `ui/src/lib/api/themes.ts`); the themes themselves are
//! `slotpilot_store::extensions`.

use std::collections::BTreeMap;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_store::extensions::{MAX_FONT_BYTES, MAX_IMAGE_BYTES};
use slotpilot_store::theme::{Fit, FontStyle, Images, Weight};
use slotpilot_store::{
    Appearance, CheckedPackage, ExtensionError, FontChange, FontFileChange, FontUpload, Role,
    STANDARD_THEME, ThemeChange, ThemeEntry, ThemeSlot, part_id,
};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{
    ApiError, ApiResult, ErrorCode, credential, large_bodies, login_check, same_origin_only,
};
use crate::app::App;
use crate::auth::Auth;
use crate::extension_api::{ExtensionProblem, PackageTargetDto, package_target};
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
        .layer(login_check(state.auth.clone()))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<ThemeState> {
    OpenApiRouter::new()
        .routes(routes!(appearance))
        .routes(routes!(list, create))
        .routes(routes!(builtin_theme))
        .routes(routes!(theme, update))
        .routes(routes!(choose))
        // Room for the largest image; a larger font is refused below.
        .routes(large_bodies(
            routes!(put_file, delete_file),
            Role::Admin,
            usize::try_from(MAX_IMAGE_BYTES).unwrap_or(usize::MAX),
        ))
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = ThemeFit)]
#[serde(rename_all = "snake_case")]
pub enum ThemeFitDto {
    Cover,
    Contain,
    Tile,
}

/// Where the file `path` of the package `id` (not a part's) is served,
/// with the start of the hash of its content.
pub(crate) fn file_url(id: &str, path: &str, checked: &CheckedPackage) -> String {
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

pub(crate) fn weight_text(weight: Weight) -> String {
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
    let Some(theme) = entry.theme() else {
        return Some(dto);
    };
    let id = entry.package.as_str();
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
    /// `standard`, a built-in theme's id, or `<package>/<part>`.
    id: String,
    /// The name its manifest gives (`Standard` for the standard, its id
    /// within the package if the manifest cannot say it).
    name: String,
    /// Its package's version.
    #[schema(required = true)]
    version: Option<String>,
    /// The standard or built into SlotPilot: neither changed nor deleted.
    builtin: bool,
    /// Of a package made with the editor, so it can be changed; a theme of
    /// an uploaded package can only be copied.
    own: bool,
    /// Why it cannot be used; missing for one that can.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    problem: Option<ExtensionProblem>,
}

/// List the themes
///
/// The themes to choose from: the standard (`standard`) first, then those
/// built into SlotPilot, then those of the packages in the data folder
/// (`<package>/<part>`); one of a package with a problem is listed with it
/// and cannot be chosen.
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
        let states = state
            .app
            .roster()
            .db()
            .extension_states()
            .map_err(internal)?;
        Ok(Json(
            themes
                .into_iter()
                .map(|theme| ThemeSummaryDto {
                    own: !theme.builtin && states.package(&theme.package).own,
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

/// A theme built in
///
/// The standard (`standard`), which sets nothing, or a theme built into
/// SlotPilot by its id (`slotpilot-neon`), with the addresses of its
/// files, as the UI applies it. A theme of a package is
/// `GET /api/themes/{package}/{part}`.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/themes/{package}",
    tag = "themes",
    operation_id = "getBuiltinTheme",
    extensions(("x-stability" = json!("experimental"))),
    params(("package" = String, Path, description = "The theme's id: `standard` or one built \
                                                     in")),
    responses(
        (status = OK, description = "The theme", body = ThemeDto),
        (status = NOT_FOUND, description = "No such theme built in (`unknown_theme`)"),
        (status = CONFLICT, description = "The theme has a problem (`theme_unusable`, with \
                                           `reason`)"),
    )
)]
async fn builtin_theme(
    State(state): State<ThemeState>,
    Path(id): Path<String>,
) -> ApiResult<Json<ThemeDto>> {
    blocking(&state, move |state| {
        if id != STANDARD_THEME && !slotpilot_store::builtin_themes::is_builtin(&id) {
            return Err(ApiError::Code(ErrorCode::UnknownTheme));
        }
        usable_theme(state, &id).map(Json)
    })
    .await
}

/// A theme
///
/// What a theme of a package sets, with the addresses of its files, as the
/// UI applies it.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/themes/{package}/{part}",
    tag = "themes",
    operation_id = "getTheme",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the theme's package"),
        ("part" = String, Path, description = "The theme's id within its package"),
    ),
    responses(
        (status = OK, description = "The theme", body = ThemeDto),
        (status = NOT_FOUND, description = "No such theme (`unknown_theme`)"),
        (status = CONFLICT, description = "The theme has a problem (`theme_unusable`, with \
                                           `reason`)"),
    )
)]
async fn theme(
    State(state): State<ThemeState>,
    Path((package, part)): Path<(String, String)>,
) -> ApiResult<Json<ThemeDto>> {
    blocking(&state, move |state| {
        usable_theme(state, &part_id(&package, &part)).map(Json)
    })
    .await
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

/// Runs `work` where it may block, after checking for an administrator.
async fn admin<T: Send + 'static>(
    state: &ThemeState,
    headers: &HeaderMap,
    work: impl FnOnce(&ThemeState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let token = credential(headers);
    blocking(state, move |state| {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        work(state)
    })
    .await
}

/// The answer to an error of a theme being made or changed.
fn refusal(error: ExtensionError) -> ApiError {
    let detail = error.to_string();
    match error {
        ExtensionError::Invalid(invalid) => {
            let mut refused = ApiError::Code(ErrorCode::ThemeInvalid)
                .with_reason(invalid.reason.code())
                .with_detail(invalid.detail);
            if let Some(field) = invalid.field {
                refused = refused.with_field(field);
            }
            refused
        }
        ExtensionError::Unknown(_) => ApiError::Code(ErrorCode::UnknownTheme),
        ExtensionError::UnknownPackage(_) => {
            ApiError::Code(ErrorCode::UnknownExtension).with_detail(detail)
        }
        ExtensionError::Builtin(_) => ApiError::Code(ErrorCode::BuiltinTheme).with_detail(detail),
        ExtensionError::Unusable(invalid) => ApiError::Code(ErrorCode::ThemeUnusable)
            .with_reason(invalid.reason.code())
            .with_detail(detail),
        ExtensionError::ReadOnly(_) => {
            ApiError::Code(ErrorCode::ExtensionReadOnly).with_detail(detail)
        }
        ExtensionError::TooLarge => ApiError::Code(ErrorCode::TooLarge),
        error => internal(error),
    }
}

/// The theme made or changed, as the UI applies it; the look changed, so
/// every page loads it again.
fn changed(state: &ThemeState, entry: &ThemeEntry) -> Result<ThemeDto, ApiError> {
    state.app.themes_changed();
    theme_dto(entry).ok_or_else(|| {
        let problem = entry
            .problem
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        internal(format!(
            "the theme {} has a problem after a change: {problem}",
            entry.id
        ))
    })
}

/// A theme to make.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = NewTheme)]
struct NewThemeDto {
    /// Its name, 1 to 60 characters; its id within its package is made
    /// from it.
    name: String,
    /// The id of a theme to copy, with its values and files: one of
    /// `GET /api/themes` without a problem, also `standard` (which gives
    /// an empty theme, as does none) or one built into SlotPilot.
    #[serde(default)]
    #[schema(nullable = false)]
    copy_of: Option<String>,
    /// Where it goes: a new package (`name`) or a package made with an
    /// editor (`id`). Left out: a new package named as it.
    #[serde(default)]
    #[schema(nullable = false)]
    package: Option<PackageTargetDto>,
}

/// What a theme's name and values become: everything but its files,
/// which change through their slots. The shape of a `Theme` is taken as
/// it is (what is not named here, such as the images, is ignored), so a
/// theme read can be sent back changed.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ThemeChange)]
struct ThemeChangeDto {
    /// 1 to 60 characters.
    name: String,
    /// Colours in the light colour scheme by public design value, in hex
    /// (`#rgb`, `#rrggbb`, `#rrggbbaa`); what is left out comes from the
    /// standard.
    #[serde(default)]
    light: BTreeMap<String, String>,
    /// Colours in the dark colour scheme, as `light`.
    #[serde(default)]
    dark: BTreeMap<String, String>,
    /// Fonts by slot (`text`, `numbers`, `headings`); a slot left out is
    /// the standard's again, and its files are removed.
    #[serde(default)]
    fonts: BTreeMap<String, ThemeFontChangeDto>,
    /// How the background image fills the page.
    #[serde(default)]
    #[schema(nullable = false)]
    background: Option<ThemeBackgroundChangeDto>,
}

/// A font of a theme to change.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ThemeFontChange)]
struct ThemeFontChangeDto {
    /// The family: without files of its own a bundled or generic family.
    family: String,
    /// The weight and style of each of the font's files, in their order;
    /// left out, they stay as they are. Fewer than the font has: the
    /// files past the end are removed (`[]` for a bundled or generic
    /// family); more is refused, as a file is put into its slot first.
    #[serde(default)]
    #[schema(nullable = false)]
    files: Option<Vec<ThemeFontFileChangeDto>>,
}

/// The weight and style of a font file.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ThemeFontFileChange)]
struct ThemeFontFileChangeDto {
    /// The weights it covers, one (`400`) or a range (`100 900`), from 1
    /// to 1000; `null`: not given.
    #[serde(default)]
    weight: Option<WeightDto>,
    /// `normal` or `italic`; `null`: not given.
    #[serde(default)]
    style: Option<FontStyleDto>,
}

/// A weight as a number or as CSS writes it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(untagged)]
#[schema(as = ThemeFontWeight)]
enum WeightDto {
    Number(u64),
    Text(String),
}

impl WeightDto {
    fn text(self) -> String {
        match self {
            WeightDto::Number(number) => number.to_string(),
            WeightDto::Text(text) => text,
        }
    }
}

fn style_of(style: FontStyleDto) -> FontStyle {
    match style {
        FontStyleDto::Normal => FontStyle::Normal,
        FontStyleDto::Italic => FontStyle::Italic,
    }
}

/// How the background image of a theme to change fills the page.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ThemeBackgroundChange)]
struct ThemeBackgroundChangeDto {
    /// `cover` (the default), `contain` or `tile`.
    #[serde(default)]
    #[schema(nullable = false)]
    fit: Option<ThemeFitDto>,
}

impl From<ThemeChangeDto> for ThemeChange {
    fn from(change: ThemeChangeDto) -> Self {
        ThemeChange {
            name: change.name,
            light: change.light,
            dark: change.dark,
            fonts: change
                .fonts
                .into_iter()
                .map(|(slot, font)| {
                    let files = font.files.map(|files| {
                        files
                            .into_iter()
                            .map(|file| FontFileChange {
                                weight: file.weight.map(WeightDto::text),
                                style: file.style.map(style_of),
                            })
                            .collect()
                    });
                    (
                        slot,
                        FontChange {
                            family: font.family,
                            files,
                        },
                    )
                })
                .collect(),
            fit: change
                .background
                .and_then(|background| background.fit)
                .map(|fit| match fit {
                    ThemeFitDto::Cover => Fit::Cover,
                    ThemeFitDto::Contain => Fit::Contain,
                    ThemeFitDto::Tile => Fit::Tile,
                }),
        }
    }
}

/// Make a theme
///
/// A theme of one's own, empty or as a copy of another with its values and
/// files: of the standard (empty too), of one built into SlotPilot or of
/// one uploaded. It goes into a new package or one made with an editor
/// (`package`). A new package's id comes from its name: letters and digits
/// in lower case, the rest `-`, at most 40 characters, `-2`, `-3`, … where
/// it is taken, never one reserved (`standard` gives `standard-2`, a name
/// starting with `SlotPilot` loses it). The theme's id within its package
/// comes from the theme's name the same way, told apart from the
/// package's other parts; files it brings that clash with the package's
/// get other names. The look's revision changes.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/themes",
    tag = "themes",
    operation_id = "createTheme",
    extensions(("x-stability" = json!("experimental"))),
    request_body = NewThemeDto,
    responses(
        (status = CREATED, description = "The theme made", body = ThemeDto),
        (status = BAD_REQUEST, description = "Not the expected JSON, or a package with both \
                                              `id` and `name` (`bad_request`), or a name that \
                                              is blank or too long (`theme_invalid`, with \
                                              `field` `name` or `package.name`)"),
        (status = NOT_FOUND, description = "No theme to copy with that id (`unknown_theme`), \
                                            or no package to add it to (`unknown_extension`)"),
        (status = CONFLICT, description = "The theme to copy or the package to add it to has \
                                           a problem (`theme_unusable`, with `reason`), or the \
                                           package to add it to was uploaded \
                                           (`extension_read_only`)"),
        NeedsLogin,
    )
)]
async fn create(
    State(state): State<ThemeState>,
    headers: HeaderMap,
    body: Result<Json<NewThemeDto>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ThemeDto>)> {
    let body = body.map(|Json(body)| body);
    admin(&state, &headers, move |state| {
        let body = body?;
        let target = package_target(body.package)?;
        let entry = state
            .app
            .extensions()
            .create_theme(
                &state.app.roster().db(),
                &body.name,
                body.copy_of.as_deref(),
                &target,
            )
            .map_err(refusal)?;
        Ok((StatusCode::CREATED, Json(changed(state, &entry)?)))
    })
    .await
}

/// Change a theme
///
/// Its name, colours, fonts and how its background fills the page, all at
/// once: what is left out goes back to the standard. Its images (logo,
/// background) stay, and so do the files of a font it names; files change
/// through their slots (`PUT /api/themes/{package}/{part}/files/{slot}`), so
/// put a font's files first and then describe them here. A font left out
/// loses its files. The theme's package keeps its name. Only a theme of a
/// package made with the editor can be changed. The look's revision
/// changes.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/themes/{package}/{part}",
    tag = "themes",
    operation_id = "updateTheme",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the theme's package"),
        ("part" = String, Path, description = "The theme's id within its package"),
    ),
    request_body = ThemeChangeDto,
    responses(
        (status = OK, description = "The theme as changed", body = ThemeDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a value \
                                              against the rules (`theme_invalid`, with `field`, \
                                              e.g. `dark.accent`, and `reason`)"),
        (status = NOT_FOUND, description = "No such theme (`unknown_theme`)"),
        (status = CONFLICT, description = "A theme of an uploaded package \
                                           (`extension_read_only`), or one with a problem \
                                           (`theme_unusable`)"),
        NeedsLogin,
    )
)]
async fn update(
    State(state): State<ThemeState>,
    headers: HeaderMap,
    Path((package, part)): Path<(String, String)>,
    body: Result<Json<ThemeChangeDto>, JsonRejection>,
) -> ApiResult<Json<ThemeDto>> {
    let body = body.map(|Json(body)| body);
    admin(&state, &headers, move |state| {
        let change = ThemeChange::from(body?);
        let entry = state
            .app
            .extensions()
            .update_theme(&state.app.roster().db(), &part_id(&package, &part), &change)
            .map_err(refusal)?;
        changed(state, &entry).map(Json)
    })
    .await
}

/// What comes with a font file.
#[derive(Debug, Deserialize)]
struct FontFileQuery {
    family: Option<String>,
    weight: Option<String>,
    style: Option<FontStyleDto>,
}

/// The slot named `name`, or `not_found`.
fn slot_of(name: &str) -> Result<ThemeSlot, ApiError> {
    ThemeSlot::parse(name).ok_or_else(|| {
        ApiError::Code(ErrorCode::NotFound).with_detail(format!("no slot {name:?} in a theme"))
    })
}

/// Put a file into a theme
///
/// The request body is the file, its type told by its first bytes: an
/// image (PNG, JPEG, WebP or SVG, at most 10 MiB and 8192 pixels a side;
/// an SVG image is kept with only its harmless parts) for `logo-light`,
/// `logo-dark`, `background-light` and `background-dark`, a font (WOFF2,
/// WOFF, TTF or OTF, at most 5 MiB) for `font-<slot>-<n>`, the `n`th file
/// (from 0) of the font `text`, `numbers` or `headings`: one there is
/// replaced, one past the last is added. A font without a family yet
/// needs `family`; `weight` and `style` describe the file (a file
/// replaced keeps its own unless given). The look's revision changes.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/themes/{package}/{part}/files/{slot}",
    tag = "themes",
    operation_id = "putThemeFile",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the theme's package"),
        ("part" = String, Path, description = "The theme's id within its package"),
        ("slot" = String, Path, description = "`logo-light`, `logo-dark`, `background-light`, \
                                               `background-dark` or `font-<text|numbers|headings>-<n>` \
                                               (`n` from 0 to 15)"),
        ("family" = Option<String>, Query, description = "The font's family; needed when the \
                                                          font has none yet"),
        ("weight" = Option<String>, Query, description = "The weights the font file covers, \
                                                          `400` or `100 900`"),
        ("style" = Option<FontStyleDto>, Query, description = "The style of the font file"),
    ),
    request_body(
        description = "The file",
        content(("image/png"), ("image/jpeg"), ("image/webp"), ("image/svg+xml"), ("font/woff2"),
                ("font/woff"), ("font/ttf"), ("font/otf"))
    ),
    responses(
        (status = OK, description = "The theme with the file", body = ThemeDto),
        (status = BAD_REQUEST, description = "Not a file of the slot's kind, one the rules do \
                                              not take, a font without a family, or a font file \
                                              past the next one (`theme_invalid`, with `field`, \
                                              e.g. `logo.light`, and `reason`)"),
        (status = NOT_FOUND, description = "No such theme (`unknown_theme`), or no such slot \
                                            (`not_found`)"),
        (status = CONFLICT, description = "A theme of an uploaded package \
                                           (`extension_read_only`), or one with a problem \
                                           (`theme_unusable`)"),
        (status = PAYLOAD_TOO_LARGE, description = "An image over 10 MiB or a font over 5 MiB \
                                                    (`too_large`)"),
        NeedsLogin,
    )
)]
async fn put_file(
    State(state): State<ThemeState>,
    headers: HeaderMap,
    Path((package, part, slot)): Path<(String, String, String)>,
    Query(query): Query<FontFileQuery>,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<Json<ThemeDto>> {
    let body = body.map_err(|rejection| {
        ApiError::Code(if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ErrorCode::TooLarge
        } else {
            ErrorCode::BadRequest
        })
    });
    admin(&state, &headers, move |state| {
        let slot = slot_of(&slot)?;
        let body = body?;
        let limit = if matches!(slot, ThemeSlot::Font { .. }) {
            MAX_FONT_BYTES
        } else {
            MAX_IMAGE_BYTES
        };
        if body.len() as u64 > limit {
            return Err(ApiError::Code(ErrorCode::TooLarge));
        }
        let font = FontUpload {
            family: query.family,
            file: FontFileChange {
                weight: query.weight,
                style: query.style.map(style_of),
            },
        };
        let entry = state
            .app
            .extensions()
            .put_theme_file(
                &state.app.roster().db(),
                &part_id(&package, &part),
                &slot,
                &body,
                &font,
            )
            .map_err(refusal)?;
        changed(state, &entry).map(Json)
    })
    .await
}

/// Take a file out of a theme
///
/// The standard's logo, background or font shows again in its place. A
/// font's later files move up by one; a font left without files whose
/// family is neither bundled nor generic is the standard's again. A slot
/// with no file changes nothing. The look's revision changes.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/themes/{package}/{part}/files/{slot}",
    tag = "themes",
    operation_id = "deleteThemeFile",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the theme's package"),
        ("part" = String, Path, description = "The theme's id within its package"),
        ("slot" = String, Path, description = "As for putting a file"),
    ),
    responses(
        (status = OK, description = "The theme without the file", body = ThemeDto),
        (status = NOT_FOUND, description = "No such theme (`unknown_theme`), or no such slot \
                                            (`not_found`)"),
        (status = CONFLICT, description = "A theme of an uploaded package \
                                           (`extension_read_only`), or one with a problem \
                                           (`theme_unusable`)"),
        NeedsLogin,
    )
)]
async fn delete_file(
    State(state): State<ThemeState>,
    headers: HeaderMap,
    Path((package, part, slot)): Path<(String, String, String)>,
) -> ApiResult<Json<ThemeDto>> {
    admin(&state, &headers, move |state| {
        let slot = slot_of(&slot)?;
        let entry = state
            .app
            .extensions()
            .delete_theme_file(&state.app.roster().db(), &part_id(&package, &part), &slot)
            .map_err(refusal)?;
        changed(state, &entry).map(Json)
    })
    .await
}

#[cfg(test)]
mod tests;
