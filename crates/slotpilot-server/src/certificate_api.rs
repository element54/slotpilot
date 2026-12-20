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
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/certificateDesigns.ts`); the designs themselves are
//! `slotpilot_store::extensions` and `slotpilot_store::certificate_file`.

use std::collections::BTreeMap;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use slotpilot_store::certificate_file::{
    Align, BorderStyle, BoxStyle, CertificateFile, Field, FieldContent, FieldFont, Fixed, ImageFit,
    ImageSource, Page, Placement, Size, Tenths, TextSource, TextStyle, VAlign, ValuesLayout,
    ValuesStyle,
};
use slotpilot_store::extensions::CertificateEntry;
use slotpilot_store::extensions::{CertificateChange, FileKind, MAX_IMAGE_BYTES, kind_of};
use slotpilot_store::theme::FontStyle;
use slotpilot_store::{ExtensionError, Extensions, Role, part_id};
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
        .layer(login_check(state.auth.clone()))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<CertificateState> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(design, update))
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
    /// The paths of the files its package's other parts name, sorted: a
    /// file cannot be put at one of them (in any case), nor deleted.
    pub other_files: Vec<String>,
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

/// Where a field is, in mm from the page's top left corner, to a tenth:
/// at `y`, or below an earlier field (`follows`), never both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateFieldFrame)]
pub struct FrameDto {
    /// A name other fields can follow this one by; missing for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub id: Option<String>,
    #[schema(value_type = f64)]
    pub x: Tenths,
    /// Missing for a field that follows another.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<f64>, required = false, nullable = false)]
    pub y: Option<Tenths>,
    /// Missing for a field at its `y`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub follows: Option<FollowsDto>,
    #[schema(value_type = f64)]
    pub width: Tenths,
    #[schema(value_type = f64)]
    pub height: Tenths,
    /// Turned about its middle, in degrees clockwise, to a tenth.
    #[schema(value_type = f64)]
    pub rotate: Fixed<1>,
}

/// A box: behind a text (as large as the text and its padding), around
/// an image or a value, or a field of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateBox)]
pub struct BoxDto {
    /// In hex; missing for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub fill: Option<String>,
    /// In hex.
    pub border_color: String,
    /// In mm, to a hundredth; 0 for none.
    #[schema(value_type = f64)]
    pub border_width: Fixed<2>,
    pub border_style: BorderStyleDto,
    /// Of the corners, in mm, to a tenth.
    #[schema(value_type = f64)]
    pub radius: Tenths,
    /// In degrees, to a tenth: the top moved right, the bottom left.
    #[schema(value_type = f64)]
    pub skew: Fixed<1>,
    /// In mm, to a tenth.
    #[schema(value_type = f64)]
    pub padding_x: Tenths,
    /// In mm, to a tenth.
    #[schema(value_type = f64)]
    pub padding_y: Tenths,
}

/// How a border is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateBorderStyle)]
#[serde(rename_all = "snake_case")]
pub enum BorderStyleDto {
    Solid,
    Dashed,
}

/// A text's shadow: a sharp copy behind it, moved by `x` and `y` mm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateShadow)]
pub struct ShadowDto {
    /// In mm, to a tenth; below zero to the left.
    #[schema(value_type = f64)]
    pub x: Fixed<1>,
    /// In mm, to a tenth; below zero upwards.
    #[schema(value_type = f64)]
    pub y: Fixed<1>,
    /// In hex.
    pub color: String,
}

/// How one value of the values block differs; what is missing is the
/// block's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificatePerValue)]
pub struct PerValueDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub label_color: Option<String>,
    /// Of its cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub fill: Option<String>,
    /// Of its cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub border_color: Option<String>,
    /// Its share of a row's width against the others', to a hundredth.
    #[schema(value_type = f64)]
    pub weight: Fixed<2>,
    /// An image of the package above the value in a row.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub icon: Option<String>,
}

/// A field below an earlier one: `field` (by its id; the field before it
/// if missing) and `gap` mm; a field that shows nothing takes no room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateFollows)]
pub struct FollowsDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub field: Option<String>,
    /// In mm, to a tenth; below zero overlaps the field followed.
    #[schema(value_type = f64)]
    pub gap: Fixed<1>,
}

/// How a text field's text looks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateTextStyle)]
pub struct TextStyleDto {
    pub font: FieldFontDto,
    /// In pt, to a hundredth.
    #[schema(value_type = f64)]
    pub size: Size,
    /// In pt, to a hundredth: how small the text may get when it does not
    /// fit.
    #[schema(value_type = f64)]
    pub min_size: Size,
    /// In pt, to a hundredth: the size it is wrapped at when even
    /// `min_size` does not fit on a line.
    #[schema(value_type = f64)]
    pub wrap_size: Size,
    /// In hex.
    pub color: String,
    pub align: AlignDto,
    pub valign: VAlignDto,
    /// As a share of the size, to a hundredth.
    #[schema(value_type = f64)]
    pub line_height: Fixed<2>,
    /// In em, to a thousandth, added after each letter.
    #[schema(value_type = f64)]
    pub letter_spacing: Fixed<3>,
    /// A centred text's letter spacing balanced: as much room before its
    /// first letter as after its last.
    pub balance_spacing: bool,
    pub uppercase: bool,
    /// Missing for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub shadow: Option<ShadowDto>,
    /// A box behind the text; missing for none.
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub box_style: Option<BoxDto>,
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

/// How a text or an image sits in its field across.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateAlign)]
#[serde(rename_all = "snake_case")]
pub enum AlignDto {
    Left,
    Center,
    Right,
}

/// How a text or an image sits in its field down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateVAlign)]
#[serde(rename_all = "snake_case")]
pub enum VAlignDto {
    Top,
    Middle,
    Bottom,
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

/// How an image field's image sits in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateImageStyle)]
pub struct ImageStyleDto {
    pub fit: ImageFitDto,
    pub align: AlignDto,
    pub valign: VAlignDto,
    /// A frame as large as the field, the image inside its padding and
    /// cut to its shape; missing for none.
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub frame: Option<BoxDto>,
}

/// How the values block lays out its values: side by side, each value
/// over its label (`row`), a line each, "label: value" (`column`), or a
/// line each, the label left and the value right (`table`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateValuesLayout)]
#[serde(rename_all = "snake_case")]
pub enum ValuesLayoutDto {
    Row,
    Column,
    Table,
}

/// The suffix of the place ("st" of "1st").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificatePlaceSuffix)]
pub struct PlaceSuffixDto {
    /// Its size as a share of the number's, to a hundredth.
    #[schema(value_type = f64)]
    pub scale: Fixed<2>,
    /// In hex.
    pub color: String,
    /// The room before it, in em of the suffix, to a thousandth.
    #[schema(value_type = f64)]
    pub gap: Fixed<3>,
}

/// The word "Place" after the place's number, on its line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificatePlaceWord)]
pub struct PlaceWordDto {
    /// In pt, to a hundredth.
    #[schema(value_type = f64)]
    pub size: Size,
    /// In hex.
    pub color: String,
    /// The room before it, in mm, to a tenth.
    #[schema(value_type = f64)]
    pub gap: Tenths,
    /// In em, to a thousandth.
    #[schema(value_type = f64)]
    pub letter_spacing: Fixed<3>,
}

/// How the values block looks besides its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateValuesStyle)]
pub struct ValuesStyleDto {
    pub layout: ValuesLayoutDto,
    /// In pt, to a hundredth.
    #[schema(value_type = f64)]
    pub label_size: Size,
    /// In hex.
    pub label_color: String,
    pub label_font: FieldFontDto,
    /// In em, to a thousandth.
    #[schema(value_type = f64)]
    pub label_letter_spacing: Fixed<3>,
    pub label_uppercase: bool,
    /// The room between a value and its label in a row, in mm.
    #[schema(value_type = f64)]
    pub label_gap: Tenths,
    /// The colour of the lines above and below the block and between its
    /// values, in hex.
    pub rule_color: String,
    /// The lines above and below the block, in mm; 0 for none.
    #[schema(value_type = f64)]
    pub rule_width: Fixed<2>,
    /// The lines between the values, in mm; 0 for none.
    #[schema(value_type = f64)]
    pub divider_width: Fixed<2>,
    /// The room inside the lines (`row`) or above and below each value
    /// (`table`), in mm.
    #[schema(value_type = f64)]
    pub padding: Tenths,
    /// In a row, each label above its value.
    pub label_above: bool,
    /// A box round each value and its label; missing for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub cell: Option<BoxDto>,
    /// The room between the values of a row, in mm.
    #[schema(value_type = f64)]
    pub cell_gap: Tenths,
    /// The size of the values' icons, in mm.
    #[schema(value_type = f64)]
    pub icon_size: Tenths,
    /// How single values differ, by their names (`laps`, `time`, `best`,
    /// `lane`, `heats`, `points`, `wins`, `rounds`, `pole`, `fastest`);
    /// missing for none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[schema(required = false, nullable = false)]
    pub per_value: BTreeMap<String, PerValueDto>,
}

/// A field placed on the page, told apart by `kind`: a text (`text`, a
/// free text with placeholders, and what the certificate says), an image,
/// a line or a box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CertificateField)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FieldDto {
    /// A text of the design's own, line breaks kept, with placeholders in
    /// braces (`{name}`, `{t:title}`); a line whose placeholders are all
    /// empty is left out.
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
        /// Two digits at 70 % of the size, three or more at 50 %.
        scale_by_digits: bool,
        suffix: PlaceSuffixDto,
        /// Missing for none.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schema(required = false, nullable = false)]
        word: Option<PlaceWordDto>,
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
    /// A line at the top of the field, the caption `text` under it.
    Signature {
        /// With placeholders, as of `text`.
        text: String,
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
        /// The line's colour, in hex.
        line_color: String,
        /// In mm, to a hundredth.
        #[schema(value_type = f64)]
        line_width: Fixed<2>,
    },
    /// The values of the run the built-in designs show, each with its
    /// label.
    Values {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        style: TextStyleDto,
        #[serde(flatten)]
        values: ValuesStyleDto,
    },
    /// The design's logo, else the logo for printouts, else the track's.
    Logo {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        image: ImageStyleDto,
    },
    DriverPhoto {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        image: ImageStyleDto,
    },
    CarImage {
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        image: ImageStyleDto,
    },
    /// An image of the package.
    Image {
        /// The path in the package.
        file: String,
        #[serde(flatten)]
        frame: FrameDto,
        #[serde(flatten)]
        image: ImageStyleDto,
    },
    /// A line along the top of the field.
    Line {
        #[serde(flatten)]
        frame: FrameDto,
        /// In hex.
        color: String,
        /// In mm, to a hundredth.
        #[schema(value_type = f64)]
        thickness: Fixed<2>,
    },
    /// The field filled with a colour, maybe with a border, round
    /// corners or slanted.
    Box {
        #[serde(flatten)]
        frame: FrameDto,
        /// In hex.
        color: String,
        /// In hex.
        border_color: String,
        /// In mm, to a hundredth; 0 for none.
        #[schema(value_type = f64)]
        border_width: Fixed<2>,
        border_style: BorderStyleDto,
        /// In mm, to a tenth.
        #[schema(value_type = f64)]
        radius: Tenths,
        /// In degrees, to a tenth.
        #[schema(value_type = f64)]
        skew: Fixed<1>,
    },
}

fn font_style(style: FontStyle) -> FontStyleDto {
    match style {
        FontStyle::Normal => FontStyleDto::Normal,
        FontStyle::Italic => FontStyleDto::Italic,
    }
}

fn font_dto(font: &FieldFont) -> FieldFontDto {
    FieldFontDto {
        family: font.family.clone(),
        weight: font.weight,
        style: font_style(font.style),
    }
}

fn align_dto(align: Align) -> AlignDto {
    match align {
        Align::Left => AlignDto::Left,
        Align::Center => AlignDto::Center,
        Align::Right => AlignDto::Right,
    }
}

fn valign_dto(valign: VAlign) -> VAlignDto {
    match valign {
        VAlign::Top => VAlignDto::Top,
        VAlign::Middle => VAlignDto::Middle,
        VAlign::Bottom => VAlignDto::Bottom,
    }
}

fn style_dto(style: &TextStyle) -> TextStyleDto {
    TextStyleDto {
        font: font_dto(&style.font),
        size: style.size,
        min_size: style.min_size,
        wrap_size: style.wrap_size,
        color: style.color.clone(),
        align: align_dto(style.align),
        valign: valign_dto(style.valign),
        line_height: style.line_height,
        letter_spacing: style.letter_spacing,
        balance_spacing: style.balance_spacing,
        uppercase: style.uppercase,
        shadow: style.shadow.as_ref().map(|shadow| ShadowDto {
            x: shadow.x,
            y: shadow.y,
            color: shadow.color.clone(),
        }),
        box_style: style.box_style.as_ref().map(box_dto),
    }
}

fn box_dto(style: &BoxStyle) -> BoxDto {
    BoxDto {
        fill: style.fill.clone(),
        border_color: style.border_color.clone(),
        border_width: style.border_width,
        border_style: border_style_dto(style.border_style),
        radius: style.radius,
        skew: style.skew,
        padding_x: style.padding_x,
        padding_y: style.padding_y,
    }
}

fn border_style_dto(style: BorderStyle) -> BorderStyleDto {
    match style {
        BorderStyle::Solid => BorderStyleDto::Solid,
        BorderStyle::Dashed => BorderStyleDto::Dashed,
    }
}

fn values_dto(values: &ValuesStyle) -> ValuesStyleDto {
    ValuesStyleDto {
        layout: match values.layout {
            ValuesLayout::Row => ValuesLayoutDto::Row,
            ValuesLayout::Column => ValuesLayoutDto::Column,
            ValuesLayout::Table => ValuesLayoutDto::Table,
        },
        label_size: values.label_size,
        label_color: values.label_color.clone(),
        label_font: font_dto(&values.label_font),
        label_letter_spacing: values.label_letter_spacing,
        label_uppercase: values.label_uppercase,
        label_gap: values.label_gap,
        rule_color: values.rule_color.clone(),
        rule_width: values.rule_width,
        divider_width: values.divider_width,
        padding: values.padding,
        label_above: values.label_above,
        cell: values.cell.as_ref().map(box_dto),
        cell_gap: values.cell_gap,
        icon_size: values.icon_size,
        per_value: values
            .per_value
            .iter()
            .map(|(id, look)| {
                (
                    id.clone(),
                    PerValueDto {
                        color: look.color.clone(),
                        label_color: look.label_color.clone(),
                        fill: look.fill.clone(),
                        border_color: look.border_color.clone(),
                        weight: look.weight,
                        icon: look.icon.clone(),
                    },
                )
            })
            .collect(),
    }
}

fn field_dto(field: &Field) -> FieldDto {
    let (y, follows) = match &field.y {
        Placement::At(y) => (Some(*y), None),
        Placement::Follows(follows) => (
            None,
            Some(FollowsDto {
                field: follows.field.clone(),
                gap: follows.gap,
            }),
        ),
    };
    let frame = FrameDto {
        id: field.id.clone(),
        x: field.x,
        y,
        follows,
        width: field.width,
        height: field.height,
        rotate: field.rotate,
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
                TextSource::Place(place) => FieldDto::Place {
                    frame,
                    style,
                    scale_by_digits: place.scale_by_digits,
                    suffix: PlaceSuffixDto {
                        scale: place.suffix.scale,
                        color: place.suffix.color.clone(),
                        gap: place.suffix.gap,
                    },
                    word: place.word.as_ref().map(|word| PlaceWordDto {
                        size: word.size,
                        color: word.color.clone(),
                        gap: word.gap,
                        letter_spacing: word.letter_spacing,
                    }),
                },
                TextSource::Name => FieldDto::Name { frame, style },
                TextSource::Drivers => FieldDto::Drivers { frame, style },
                TextSource::Car => FieldDto::Car { frame, style },
                TextSource::Run => FieldDto::Run { frame, style },
                TextSource::Event => FieldDto::Event { frame, style },
                TextSource::Location => FieldDto::Location { frame, style },
                TextSource::Date => FieldDto::Date { frame, style },
                TextSource::Signature {
                    text,
                    line_color,
                    line_width,
                } => FieldDto::Signature {
                    text: text.clone(),
                    frame,
                    style,
                    line_color: line_color.clone(),
                    line_width: *line_width,
                },
                TextSource::Values(values) => FieldDto::Values {
                    frame,
                    style,
                    values: values_dto(values),
                },
            }
        }
        FieldContent::Image {
            source,
            fit,
            align,
            valign,
            frame: image_frame,
        } => {
            let image = ImageStyleDto {
                fit: match fit {
                    ImageFit::Contain => ImageFitDto::Contain,
                    ImageFit::Cover => ImageFitDto::Cover,
                },
                align: align_dto(*align),
                valign: valign_dto(*valign),
                frame: image_frame.as_ref().map(box_dto),
            };
            match source {
                ImageSource::Logo => FieldDto::Logo { frame, image },
                ImageSource::DriverPhoto => FieldDto::DriverPhoto { frame, image },
                ImageSource::CarImage => FieldDto::CarImage { frame, image },
                ImageSource::Image(file) => FieldDto::Image {
                    file: file.clone(),
                    frame,
                    image,
                },
            }
        }
        FieldContent::Line { color, thickness } => FieldDto::Line {
            frame,
            color: color.clone(),
            thickness: *thickness,
        },
        FieldContent::Box(style) => FieldDto::Box {
            frame,
            color: style.fill.clone().unwrap_or_default(),
            border_color: style.border_color.clone(),
            border_width: style.border_width,
            border_style: border_style_dto(style.border_style),
            radius: style.radius,
            skew: style.skew,
        },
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
        other_files: checked.manifest.files_of_others(&entry.part),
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
        ExtensionError::UnknownPackage(_) => {
            ApiError::Code(ErrorCode::UnknownExtension).with_detail(detail)
        }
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
    /// Its name, 1 to 60 characters; its id within its package is made
    /// from it.
    name: String,
    /// The id of a design to copy (`<package>/<part>`), with its design and
    /// the files it names: one of `GET /api/certificate-designs` without a
    /// problem, also one of an uploaded package. Left out: the starter
    /// layout.
    #[serde(default)]
    #[schema(nullable = false)]
    copy_of: Option<String>,
    /// Where it goes: a new package (`name`) or a package made with an
    /// editor (`id`). Left out: a new package named as it.
    #[serde(default)]
    #[schema(nullable = false)]
    package: Option<PackageTargetDto>,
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
/// A design of one's own: the starter layout (upright, with a title, the
/// place, the name, the drivers, the car, the values, the event, place and
/// date, a signature and the logo), or a copy of another design with its
/// design and the files it names. It goes into a new package or one made
/// with an editor (`package`). A new package's id comes from its name:
/// letters and digits in lower case, the rest `-`, at most 40 characters,
/// `-2`, `-3`, … where it is taken, never one reserved. The design's id
/// within its package comes from the design's name the same way, told
/// apart from the package's other parts (`<package>/<part>`); files it
/// brings that clash with the package's get other names.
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
        (status = BAD_REQUEST, description = "Not the expected JSON, or a package with both \
                                              `id` and `name` (`bad_request`), or a name that \
                                              is blank or too long \
                                              (`certificate_design_invalid`, with `field` \
                                              `name` or `package.name`)"),
        (status = NOT_FOUND, description = "No design to copy with that id \
                                            (`unknown_certificate_design`), or no package to \
                                            add it to (`unknown_extension`)"),
        (status = CONFLICT, description = "The design to copy or the package to add it to has \
                                           a problem (`certificate_design_unusable`, with \
                                           `reason`), or the package to add it to was uploaded \
                                           (`extension_read_only`)"),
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
        let target = package_target(body.package)?;
        let entry = state
            .app
            .extensions()
            .create_certificate_design(
                &state.app.roster().db(),
                &body.name,
                body.copy_of.as_deref(),
                &target,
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
/// Its package's name, version, author, description and licence stay.
/// Only a design of a package made with the editor can be changed.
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
