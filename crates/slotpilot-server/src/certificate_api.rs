//! Certificate designs of one's own, read by anyone: anyone may print
//! certificates. `GET /api/certificate-designs` lists the packages of the
//! kind `certificate` in the data folder, each with its problem if it has
//! one; `GET /api/certificate-designs/{id}` gives one as the UI draws it.
//! The five designs built into the UI are no packages and not listed: the
//! UI knows them itself. Which design is printed is the setting
//! `GET|PUT /api/settings/certificates` (`result_api.rs`), which may name
//! one of these by its id.
//!
//! A design's files are given as addresses of
//! `GET /api/extensions/{id}/files/{*path}` (`extension_api.rs`) with the
//! start of the hash of their content as `v`, as a theme's are.
//! `ui/src/lib/api.ts` mirrors it; the designs themselves are
//! `slotpilot_store::extensions` and `slotpilot_store::certificate_file`.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, State};
use axum::middleware;
use serde::Serialize;
use slotpilot_store::Extensions;
use slotpilot_store::certificate_file::{
    Align, CertificateFile, Field, FieldContent, ImageFit, ImageSource, Page, Tenths, TextSource,
    TextStyle, ValuesLayout,
};
use slotpilot_store::extensions::CertificateEntry;
use slotpilot_store::theme::FontStyle;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only};
use crate::app::App;
use crate::extension_api::ExtensionProblem;
use crate::theme_api::{FontStyleDto, file_url, weight_text};

#[derive(Clone)]
pub struct CertificateState {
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
        .routes(routes!(list))
        .routes(routes!(design))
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
    id: String,
    /// The name its manifest gives (the folder's name if the manifest
    /// cannot say it).
    name: String,
    #[schema(required = true)]
    version: Option<String>,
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
    pub id: String,
    /// The name its manifest gives.
    pub name: String,
    /// Its manifest's version.
    pub version: String,
    pub design: LayoutDto,
    /// Where each file the design names is served, by its path in the
    /// package: `/api/extensions/<id>/files/<path>?v=<hash>`.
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

/// The design `entry` as the UI draws it; `None` for one with a problem.
pub fn detail_dto(entry: &CertificateEntry) -> Option<DetailDto> {
    let checked = entry.checked.as_ref()?;
    let design = entry.design()?;
    let files = design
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
        design: layout_dto(design),
        files,
    })
}

/// The certificate design `id` of one's own that can be used:
/// `unknown_certificate_design` if there is no package of the kind
/// `certificate` with this id, `certificate_design_unusable` (with the
/// `reason`) if it has a problem.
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
/// The certificate designs of one's own: the packages of the kind
/// `certificate` in the data folder, sorted by id, each with its page; one
/// with a problem is listed with it and without its page, and can be
/// neither chosen nor printed. The five designs built into the UI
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
        Ok(Json(
            designs
                .into_iter()
                .map(|design| SummaryDto {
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
/// The design of one's own as the UI draws it: its page, paper,
/// background, logo, fonts and fields as the manifest holds them, every
/// default filled in, and the address of each file it names.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/certificate-designs/{id}",
    tag = "certificates",
    operation_id = "getCertificateDesign",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The design's id")),
    responses(
        (status = OK, description = "The design", body = DetailDto),
        (status = NOT_FOUND, description = "No such design (`unknown_certificate_design`)"),
        (status = CONFLICT, description = "The design has a problem \
                                           (`certificate_design_unusable`, with `reason`)"),
    )
)]
async fn design(
    State(state): State<CertificateState>,
    Path(id): Path<String>,
) -> ApiResult<Json<DetailDto>> {
    blocking(&state, move |state| {
        let entry = usable_design(state.app.extensions(), &id)?;
        detail_dto(&entry)
            .map(Json)
            .ok_or(ApiError::Code(ErrorCode::CertificateDesignUnusable))
    })
    .await
}

#[cfg(test)]
mod tests;
