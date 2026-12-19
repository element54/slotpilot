//! Certificate designs of packages, read by anyone: anyone may print
//! certificates. `GET /api/certificate-designs` lists the designs of the
//! packages in the data folder (`<package>/<part>`), each with its
//! package's problem if it has one;
//! `GET /api/certificate-designs/{package}/{part}` gives one as the UI
//! draws it. The five designs built into the UI are no packages and not
//! listed: the UI knows them itself. Which design is printed is the
//! setting `GET|PUT /api/settings/certificates` (`result_api.rs`), which
//! may name one of these by its id.
//!
//! Administrators make designs (`POST /api/certificate-designs`, from a
//! name: the starter layout or a copy of another design; each a package of
//! its own) and change those: the name and the whole design at once with
//! `PUT /api/certificate-designs/{package}/{part}`, a file at a time by its
//! path in the package with
//! `PUT|DELETE /api/certificate-designs/{package}/{part}/files/{*path}`. A
//! design of an uploaded package is refused (`extension_read_only`): it
//! can only be copied. A file is put first and named by the design after.
//! What is not taken is `certificate_design_invalid` with the `reason` and
//! the `field` in the body (`design.fields[3].x`, `name`) or the `file`.
//! Each answers with the design as `GET` gives it. Nothing else is told:
//! pages read the designs when they print or edit, and no page shows them
//! live. Deleting a design's package is `DELETE /api/extensions/{package}`
//! (`extension_api.rs`).
//!
//! A design's files are given as addresses of its package's files,
//! `GET /api/extensions/{package}/files/{*path}` (`extension_api.rs`) with the
//! start of the hash of their content as `v`, as a theme's are.
//! `ui/src/lib/api.ts` mirrors it; the designs themselves are
//! `slotpilot_store::extensions` and `slotpilot_store::certificate_file`.

use std::collections::BTreeMap;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use slotpilot_store::certificate_file::{
    Align, CertificateFile, Field, FieldContent, ImageFit, ImageSource, Page, Tenths, TextSource,
    TextStyle, ValuesLayout,
};
use slotpilot_store::extensions::CertificateEntry;
use slotpilot_store::extensions::{CertificateChange, FileKind, MAX_IMAGE_BYTES, kind_of};
use slotpilot_store::theme::FontStyle;
use slotpilot_store::{ExtensionError, Extensions, Role, part_id};
use utoipa::ToSchema;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::extension_api::ExtensionProblem;
use crate::openapi::NeedsLogin;
use crate::theme_api::{FontStyleDto, file_url, weight_text};

#[derive(Clone)]
pub struct CertificateState {
    pub auth: Auth,
    /// The certificate designs (the app's extension packages).
    pub app: App,
}

pub fn router(state: CertificateState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<CertificateState> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(design, update))
        // Room for the largest image; a larger font is refused below.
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
    state: &CertificateState,
    work: impl FnOnce(&CertificateState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    tokio::task::spawn_blocking(move || work(&state))
        .await
        .unwrap_or_else(|error| Err(internal(error)))
}

/// The page of a certificate design: A4, upright (210 × 297 mm) or on its
/// side (297 × 210 mm).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificatePage)]
#[serde(rename_all = "snake_case")]
pub enum PageDto {
    Portrait,
    Landscape,
}

impl From<Page> for PageDto {
    fn from(page: Page) -> Self {
        match page {
            Page::Portrait => PageDto::Portrait,
            Page::Landscape => PageDto::Landscape,
        }
    }
}

/// A certificate design in the list of designs.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = CertificateDesignSummary)]
struct SummaryDto {
    /// `<package>/<part>`.
    id: String,
    /// The name its manifest gives (its id within the package if the
    /// manifest cannot say it).
    name: String,
    /// Its package's version.
    #[schema(required = true)]
    version: Option<String>,
    /// Of a package made with the editor, so it can be changed; a design
    /// of an uploaded package can only be copied.
    own: bool,
    /// Its page; missing for a design with a problem.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    page: Option<PageDto>,
    /// Why it cannot be used; missing for one that can.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    problem: Option<ExtensionProblem>,
}

/// A certificate design of one's own as the UI draws it: the design as its
/// manifest holds it, every default filled in, and the address of each
/// file it names.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = CertificateDesignDetail)]
pub struct DetailDto {
    /// `<package>/<part>`.
    pub id: String,
    /// The name its manifest gives.
    pub name: String,
    /// Its package's version.
    pub version: String,
    /// Of a package made with the editor, so it can be changed; a design
    /// of an uploaded package can only be copied.
    pub own: bool,
    pub design: LayoutDto,
    /// Where each file the design names is served, by its path in the
    /// package: `/api/extensions/<package>/files/<path>?v=<hash>`.
    pub files: BTreeMap<String, String>,
}

/// What a certificate design shows, as the manifest's `certificate` holds
/// it, with every default filled in; files are paths in the package (their
/// addresses are in the design's `files`).
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = CertificateLayout)]
pub struct LayoutDto {
    pub page: PageDto,
    /// The colour under the background, in hex.
    pub paper: String,
    /// An image that covers the whole page; missing for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub background: Option<BackgroundDto>,
    /// The design's own logo, an image; missing for none, when the field
    /// `logo` shows the logo for printouts or the track's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub logo: Option<String>,
    /// Font families of the design's own, each with its files.
    pub fonts: Vec<FontDto>,
    /// The fields in the order they are drawn.
    pub fields: Vec<FieldDto>,
}

/// The background image of a certificate design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateBackground)]
pub struct BackgroundDto {
    /// The path in the package.
    pub file: String,
}

/// A font family of a certificate design's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateFont)]
pub struct FontDto {
    pub family: String,
    pub files: Vec<FontFileDto>,
}

/// A file of a certificate design's own font.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateFontFile)]
pub struct FontFileDto {
    /// The path in the package.
    pub file: String,
    /// The weights it covers as CSS writes them, one (`400`) or a range
    /// (`100 900`); missing: not given.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub weight: Option<String>,
    /// Missing: not given.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub style: Option<FontStyleDto>,
}

/// Where a field is, in mm from the page's top left corner, to a tenth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateFieldFrame)]
pub struct FrameDto {
    #[schema(value_type = f64)]
    pub x: Tenths,
    #[schema(value_type = f64)]
    pub y: Tenths,
    #[schema(value_type = f64)]
    pub width: Tenths,
    #[schema(value_type = f64)]
    pub height: Tenths,
}

/// How a text field's text looks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateTextStyle)]
pub struct TextStyleDto {
    pub font: FieldFontDto,
    /// In pt, to a tenth.
    #[schema(value_type = f64)]
    pub size: Tenths,
    /// In pt, to a tenth: how small the text may get before it is wrapped.
    #[schema(value_type = f64)]
    pub min_size: Tenths,
    /// In hex.
    pub color: String,
    pub align: AlignDto,
}

/// A text field's font: a bundled or generic family or one of the
/// design's `fonts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateFieldFont)]
pub struct FieldFontDto {
    pub family: String,
    pub weight: u16,
    pub style: FontStyleDto,
}

/// How a text sits in its field across; down, it is always in the middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateAlign)]
#[serde(rename_all = "snake_case")]
pub enum AlignDto {
    Left,
    Center,
    Right,
}

/// How an image fills its field: all of it as large as fits (`contain`),
/// or the whole field, cut where it sticks out (`cover`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateImageFit)]
#[serde(rename_all = "snake_case")]
pub enum ImageFitDto {
    Contain,
    Cover,
}

/// How the values block lays out its values: side by side, each value
/// over its label (`row`), or a line each, "label: value" (`column`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateValuesLayout)]
#[serde(rename_all = "snake_case")]
pub enum ValuesLayoutDto {
    Row,
    Column,
}

/// A field placed on the page, told apart by `kind`: a text (`text`, a
/// free text, and what the certificate says) or an image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateField)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FieldDto {
    /// A text of the design's own, line breaks kept.
    Text {
        text: String,
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
    },
    /// The place as an ordinal ("1st").
    Place {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
    },
    /// The driver's or the team's name.
    Name {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
    },
    /// A team's drivers, joined by " · "; empty for a driver alone.
    Drivers {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
    },
    Car {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
    },
    /// What the run was (a race, a qualifying, a series, an evening).
    Run {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
    },
    Event {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
    },
    Location {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
    },
    Date {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
    },
    /// A line at the top of the field, the signature's caption under it.
    Signature {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
        /// The line's colour, in hex.
        line_color: String,
    },
    /// The values of the run the built-in designs show, each with its
    /// label.
    Values {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
        layout: ValuesLayoutDto,
        /// In pt, to a tenth.
        #[schema(value_type = f64)]
        label_size: Tenths,
        /// In hex.
        label_color: String,
    },
    /// The design's logo, else the logo for printouts, else the track's.
    Logo {
        #[serde(flatten)]
        frame: FrameDto,
        fit: ImageFitDto,
    },
    DriverPhoto {
        #[serde(flatten)]
        frame: FrameDto,
        fit: ImageFitDto,
    },
    CarImage {
        #[serde(flatten)]
        frame: FrameDto,
        fit: ImageFitDto,
    },
    /// An image of the package.
    Image {
        /// The path in the package.
        file: String,
        #[serde(flatten)]
        frame: FrameDto,
        fit: ImageFitDto,
    },
}

fn font_style(style: FontStyle) -> FontStyleDto {
    match style {
        FontStyle::Normal => FontStyleDto::Normal,
        FontStyle::Italic => FontStyleDto::Italic,
    }
}

fn style_dto(style: &TextStyle) -> TextStyleDto {
    TextStyleDto {
        font: FieldFontDto {
            family: style.font.family.clone(),
            weight: style.font.weight,
            style: font_style(style.font.style),
        },
        size: style.size,
        min_size: style.min_size,
        color: style.color.clone(),
        align: match style.align {
            Align::Left => AlignDto::Left,
            Align::Center => AlignDto::Center,
            Align::Right => AlignDto::Right,
        },
    }
}

fn field_dto(field: &Field) -> FieldDto {
    let frame = FrameDto {
        x: field.x,
        y: field.y,
        width: field.width,
        height: field.height,
    };
    match &field.content {
        FieldContent::Text { source, style } => {
            let style = style_dto(style);
            match source {
                TextSource::Text(text) => FieldDto::Text {
                    text: text.clone(),
                    frame,
                    style,
                },
                TextSource::Place => FieldDto::Place { frame, style },
                TextSource::Name => FieldDto::Name { frame, style },
                TextSource::Drivers => FieldDto::Drivers { frame, style },
                TextSource::Car => FieldDto::Car { frame, style },
                TextSource::Run => FieldDto::Run { frame, style },
                TextSource::Event => FieldDto::Event { frame, style },
                TextSource::Location => FieldDto::Location { frame, style },
                TextSource::Date => FieldDto::Date { frame, style },
                TextSource::Signature { line_color } => FieldDto::Signature {
                    frame,
                    style,
                    line_color: line_color.clone(),
                },
                TextSource::Values {
                    layout,
                    label_size,
                    label_color,
                } => FieldDto::Values {
                    frame,
                    style,
                    layout: match layout {
                        ValuesLayout::Row => ValuesLayoutDto::Row,
                        ValuesLayout::Column => ValuesLayoutDto::Column,
                    },
                    label_size: *label_size,
                    label_color: label_color.clone(),
                },
            }
        }
        FieldContent::Image { source, fit } => {
            let fit = match fit {
                ImageFit::Contain => ImageFitDto::Contain,
                ImageFit::Cover => ImageFitDto::Cover,
            };
            match source {
                ImageSource::Logo => FieldDto::Logo { frame, fit },
                ImageSource::DriverPhoto => FieldDto::DriverPhoto { frame, fit },
                ImageSource::CarImage => FieldDto::CarImage { frame, fit },
                ImageSource::Image(file) => FieldDto::Image {
                    file: file.clone(),
                    frame,
                    fit,
                },
            }
        }
    }
}

fn layout_dto(design: &CertificateFile) -> LayoutDto {
    LayoutDto {
        page: design.page.into(),
        paper: design.paper.clone(),
        background: design.background.as_ref().map(|background| BackgroundDto {
            file: background.file.clone(),
        }),
        logo: design.logo.clone(),
        fonts: design
            .fonts
            .iter()
            .map(|font| FontDto {
                family: font.family.clone(),
                files: font
                    .files
                    .iter()
                    .map(|file| FontFileDto {
                        file: file.file.clone(),
                        weight: file.weight.map(weight_text),
                        style: file.style.map(font_style),
                    })
                    .collect(),
            })
            .collect(),
        fields: design.fields.iter().map(field_dto).collect(),
    }
}

/// The design `entry` as the UI draws it, `own` whether an editor made its
/// package; `None` for one with a problem.
pub fn detail_dto(entry: &CertificateEntry, own: bool) -> Option<DetailDto> {
    let checked = entry.checked.as_ref()?;
    let design = entry.design()?;
    let files = design
        .files()
        .into_iter()
        .map(|used| {
            let url = file_url(&entry.package, &used.path, checked);
            (used.path, url)
        })
        .collect();
    Some(DetailDto {
        id: entry.id.clone(),
        name: entry.name.clone(),
        version: checked.manifest.version.clone(),
        own,
        design: layout_dto(design),
        files,
    })
}

/// The certificate design `id` (`<package>/<part>`) that can be used:
/// `unknown_certificate_design` if there is no such design,
/// `certificate_design_unusable` (with the `reason`) if its package has a
/// problem.
pub fn usable_design(extensions: &Extensions, id: &str) -> Result<CertificateEntry, ApiError> {
    let entry = extensions
        .certificate_design(id)
        .map_err(internal)?
        .ok_or(ApiError::Code(ErrorCode::UnknownCertificateDesign))?;
    if let Some(problem) = &entry.problem {
        return Err(ApiError::Code(ErrorCode::CertificateDesignUnusable)
            .with_reason(problem.reason.code())
            .with_detail(format!(
                "the certificate design {id:?} has a problem: {problem}"
            )));
    }
    Ok(entry)
}

/// List the certificate designs
///
/// The certificate designs of the packages in the data folder
/// (`<package>/<part>`), sorted by id, each with its page and whether its
/// package was made with the editor; one of a package with a problem is
/// listed with it and without its page, and can be neither chosen nor
/// printed. The five designs built into the UI
/// (`classic`, `motorsport`, `minimal`, `retro`, `kids`) are not listed.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/certificate-designs",
    tag = "certificates",
    operation_id = "listCertificateDesigns",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The designs of one's own", body = Vec<SummaryDto>))
)]
async fn list(State(state): State<CertificateState>) -> ApiResult<Json<Vec<SummaryDto>>> {
    blocking(&state, |state| {
        let designs = state
            .app
            .extensions()
            .certificate_designs()
            .map_err(internal)?;
        let states = state
            .app
            .roster()
            .db()
            .extension_states()
            .map_err(internal)?;
        Ok(Json(
            designs
                .into_iter()
                .map(|design| SummaryDto {
                    own: states.package(&design.package).own,
                    page: design.page().map(PageDto::from),
                    id: design.id,
                    name: design.name,
                    version: design.version,
                    problem: design.problem.map(ExtensionProblem::from),
                })
                .collect(),
        ))
    })
    .await
}

/// A certificate design
///
/// The design as the UI draws it: its page, paper,
/// background, logo, fonts and fields as the manifest holds them, every
/// default filled in, and the address of each file it names.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/certificate-designs/{package}/{part}",
    tag = "certificates",
    operation_id = "getCertificateDesign",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the design's package"),
        ("part" = String, Path, description = "The design's id within its package"),
    ),
    responses(
        (status = OK, description = "The design", body = DetailDto),
        (status = NOT_FOUND, description = "No such design (`unknown_certificate_design`)"),
        (status = CONFLICT, description = "The design has a problem \
                                           (`certificate_design_unusable`, with `reason`)"),
    )
)]
async fn design(
    State(state): State<CertificateState>,
    Path((package, part)): Path<(String, String)>,
) -> ApiResult<Json<DetailDto>> {
    blocking(&state, move |state| {
        let entry = usable_design(state.app.extensions(), &part_id(&package, &part))?;
        let own = state
            .app
            .roster()
            .db()
            .package_state(&entry.package)
            .map_err(internal)?
            .own;
        detail_dto(&entry, own)
            .map(Json)
            .ok_or(ApiError::Code(ErrorCode::CertificateDesignUnusable))
    })
    .await
}

/// Runs `work` where it may block, after checking for an administrator.
async fn admin<T: Send + 'static>(
    state: &CertificateState,
    headers: &HeaderMap,
    work: impl FnOnce(&CertificateState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let token = credential(headers);
    blocking(state, move |state| {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        work(state)
    })
    .await
}

/// The field `field` of the store, which names it in the manifest
/// (`certificate.fields[3].x`), as the body of a change names it
/// (`design.fields[3].x`).
fn body_field(field: String) -> String {
    match field.strip_prefix("certificate") {
        Some(rest) if rest.is_empty() || rest.starts_with(['.', '[']) => format!("design{rest}"),
        _ => field,
    }
}

/// The answer to an error of a certificate design being made or changed.
fn refusal(error: ExtensionError) -> ApiError {
    let detail = error.to_string();
    match error {
        ExtensionError::Invalid(invalid) => {
            let mut refused = ApiError::Code(ErrorCode::CertificateDesignInvalid)
                .with_reason(invalid.reason.code())
                .with_detail(invalid.detail);
            if let Some(file) = invalid.file {
                refused = refused.with_file(file);
            }
            if let Some(field) = invalid.field {
                refused = refused.with_field(body_field(field));
            }
            refused
        }
        ExtensionError::Unknown(_) => ApiError::Code(ErrorCode::UnknownCertificateDesign),
        ExtensionError::Unusable(invalid) => ApiError::Code(ErrorCode::CertificateDesignUnusable)
            .with_reason(invalid.reason.code())
            .with_detail(detail),
        ExtensionError::ReadOnly(_) => {
            ApiError::Code(ErrorCode::ExtensionReadOnly).with_detail(detail)
        }
        ExtensionError::TooLarge => ApiError::Code(ErrorCode::TooLarge),
        error => internal(error),
    }
}

/// The design made or changed, as `GET` gives it: of a package an editor
/// made.
fn changed(entry: &CertificateEntry) -> Result<DetailDto, ApiError> {
    detail_dto(entry, true).ok_or_else(|| {
        let problem = entry
            .problem
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        internal(format!(
            "the certificate design {} has a problem after a change: {problem}",
            entry.id
        ))
    })
}

/// A certificate design to make.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = NewCertificateDesign)]
struct NewDesignDto {
    /// Its name, 1 to 60 characters; its id is made from it.
    name: String,
    /// The id of a design to copy (`<package>/<part>`), with its design and
    /// the files it names: one of `GET /api/certificate-designs` without a
    /// problem, also one of an uploaded package. Left out: the starter
    /// layout.
    #[serde(default)]
    #[schema(nullable = false)]
    copy_of: Option<String>,
}

/// What a certificate design's name and design become. The shape of a
/// `CertificateDesignDetail` is taken as it is (`id`, `version`, `own` and
/// `files` are ignored), so a design read can be sent back changed.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = CertificateDesignChange)]
struct DesignChangeDto {
    /// 1 to 60 characters.
    name: String,
    /// The whole design, as `GET` gives it; a value with a default may be
    /// left out. Files are paths in the package, put there first.
    #[schema(value_type = LayoutDto)]
    design: Value,
}

/// Make a certificate design
///
/// A design of one's own, in a package of its own: the starter layout
/// (upright, with a title, the place, the name, the drivers, the car, the
/// values, the event, place and date, a signature and the logo), or a copy
/// of another design with its design and the files it names. The
/// package's id comes from the name: letters and digits in lower case, the
/// rest `-`, at most 40 characters, `-2`, `-3`, … where it is taken, never
/// one reserved; the design's id is `<package>/certificate`.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/certificate-designs",
    tag = "certificates",
    operation_id = "createCertificateDesign",
    extensions(("x-stability" = json!("experimental"))),
    request_body = NewDesignDto,
    responses(
        (status = CREATED, description = "The design made", body = DetailDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a name \
                                              that is blank or too long \
                                              (`certificate_design_invalid`, with `field` `name`)"),
        (status = NOT_FOUND, description = "No design to copy with that id \
                                            (`unknown_certificate_design`)"),
        (status = CONFLICT, description = "The design to copy has a problem \
                                           (`certificate_design_unusable`, with `reason`)"),
        NeedsLogin,
    )
)]
async fn create(
    State(state): State<CertificateState>,
    headers: HeaderMap,
    body: Result<Json<NewDesignDto>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<DetailDto>)> {
    let body = body.map(|Json(body)| body);
    admin(&state, &headers, move |state| {
        let body = body?;
        let entry = state
            .app
            .extensions()
            .create_certificate_design(
                &state.app.roster().db(),
                &body.name,
                body.copy_of.as_deref(),
            )
            .map_err(refusal)?;
        Ok((StatusCode::CREATED, Json(changed(&entry)?)))
    })
    .await
}

/// Change a certificate design
///
/// Its name and the whole design at once: page, paper, background, logo,
/// fonts and fields; a value with a default left out gets it. The design
/// names files by their path in the package, so put a file first
/// (`PUT /api/certificate-designs/{package}/{part}/files/{*path}`) and name
/// it here. The files the design named and names no longer are removed.
/// Its package's version, author, description and licence stay; the
/// package is named as the design. Only a design of a package made with
/// the editor can be changed.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/certificate-designs/{package}/{part}",
    tag = "certificates",
    operation_id = "updateCertificateDesign",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the design's package"),
        ("part" = String, Path, description = "The design's id within its package"),
    ),
    request_body = DesignChangeDto,
    responses(
        (status = OK, description = "The design as changed", body = DetailDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a value \
                                              against the rules (`certificate_design_invalid`, \
                                              with `field`, e.g. `design.fields[3].x` or `name`, \
                                              and `reason`)"),
        (status = NOT_FOUND, description = "No such design (`unknown_certificate_design`)"),
        (status = CONFLICT, description = "A design of an uploaded package \
                                           (`extension_read_only`), or one with a problem \
                                           (`certificate_design_unusable`, with `reason`)"),
        NeedsLogin,
    )
)]
async fn update(
    State(state): State<CertificateState>,
    headers: HeaderMap,
    Path((package, part)): Path<(String, String)>,
    body: Result<Json<DesignChangeDto>, JsonRejection>,
) -> ApiResult<Json<DetailDto>> {
    let body = body.map(|Json(body)| body);
    admin(&state, &headers, move |state| {
        let body = body?;
        let change = CertificateChange {
            name: body.name,
            design: body.design,
        };
        let entry = state
            .app
            .extensions()
            .update_certificate_design(&state.app.roster().db(), &part_id(&package, &part), &change)
            .map_err(refusal)?;
        changed(&entry).map(Json)
    })
    .await
}

/// Put a file into a certificate design
///
/// The request body is the file, its type told by its first bytes, which
/// must fit the extension of the path: an image (`.png`, `.jpg`, `.jpeg`,
/// `.webp`, `.svg`; at most 10 MiB and 8192 pixels a side; an SVG image is
/// kept with only its harmless parts) or a font (`.woff2`, `.woff`,
/// `.ttf`, `.otf`; at most 5 MiB). A file at the path is replaced. The
/// design is not changed: name the file with
/// `PUT /api/certificate-designs/{package}/{part}` after; until then the answer does
/// not list it. Paths such as `images/background.svg`,
/// `images/logo.png` and `fonts/club-serif-0.woff2` are suggested.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/certificate-designs/{package}/{part}/files/{*path}",
    tag = "certificates",
    operation_id = "putCertificateDesignFile",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the design's package"),
        ("part" = String, Path, description = "The design's id within its package"),
        ("path" = String, Path, description = "The file's path in the package, e.g. \
                                               `images/frame.svg`: letters, digits, `.`, `_` and \
                                               `-` in each part, no part starting with `.`"),
    ),
    request_body(
        description = "The file",
        content(("image/png"), ("image/jpeg"), ("image/webp"), ("image/svg+xml"), ("font/woff2"),
                ("font/woff"), ("font/ttf"), ("font/otf"))
    ),
    responses(
        (status = OK, description = "The design; its `files` have the file's new address once \
                                     the design names it", body = DetailDto),
        (status = BAD_REQUEST, description = "A path against the rules, not of an image or a \
                                              font, content that does not fit its extension, or \
                                              an image too large in pixels \
                                              (`certificate_design_invalid`, with `file` and \
                                              `reason`)"),
        (status = NOT_FOUND, description = "No such design (`unknown_certificate_design`)"),
        (status = CONFLICT, description = "A design of an uploaded package \
                                           (`extension_read_only`), or one with a problem \
                                           (`certificate_design_unusable`, with `reason`)"),
        (status = PAYLOAD_TOO_LARGE, description = "An image over 10 MiB or a font over 5 MiB \
                                                    (`too_large`)"),
        NeedsLogin,
    )
)]
async fn put_file(
    State(state): State<CertificateState>,
    headers: HeaderMap,
    Path((package, part, path)): Path<(String, String, String)>,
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
        // A font has a lower limit than the body's; other kinds are
        // refused by the store.
        if let Some(kind @ FileKind::Font(_)) = kind_of(&path)
            && body.len() as u64 > kind.max_bytes()
        {
            return Err(ApiError::Code(ErrorCode::TooLarge));
        }
        let entry = state
            .app
            .extensions()
            .put_certificate_file(
                &state.app.roster().db(),
                &part_id(&package, &part),
                &path,
                &body,
            )
            .map_err(refusal)?;
        changed(&entry).map(Json)
    })
    .await
}

/// Take a file out of a certificate design
///
/// The file at the path, an image or a font, is removed; one the design
/// still names is refused, so change the design first. A path with no
/// file changes nothing.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/certificate-designs/{package}/{part}/files/{*path}",
    tag = "certificates",
    operation_id = "deleteCertificateDesignFile",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("package" = String, Path, description = "The id of the design's package"),
        ("part" = String, Path, description = "The design's id within its package"),
        ("path" = String, Path, description = "The file's path in the package"),
    ),
    responses(
        (status = OK, description = "The design without the file", body = DetailDto),
        (status = BAD_REQUEST, description = "A path against the rules or not of an image or a \
                                              font, or a file the design still names \
                                              (`certificate_design_invalid`, with `file`, \
                                              `reason` and, for one named, `missing_file` with \
                                              the `field` that names it)"),
        (status = NOT_FOUND, description = "No such design (`unknown_certificate_design`)"),
        (status = CONFLICT, description = "A design of an uploaded package \
                                           (`extension_read_only`), or one with a problem \
                                           (`certificate_design_unusable`, with `reason`)"),
        NeedsLogin,
    )
)]
async fn delete_file(
    State(state): State<CertificateState>,
    headers: HeaderMap,
    Path((package, part, path)): Path<(String, String, String)>,
) -> ApiResult<Json<DetailDto>> {
    admin(&state, &headers, move |state| {
        let entry = state
            .app
            .extensions()
            .delete_certificate_file(&state.app.roster().db(), &part_id(&package, &part), &path)
            .map_err(refusal)?;
        changed(&entry).map(Json)
    })
    .await
}

#[cfg(test)]
mod tests;
