//! A certificate design, a part of an extension package (an entry of the
//! manifest's `certificates`) ([`CertificateFile`]), and the rules it
//! follows.
//!
//! A design is one A4 page, portrait or landscape ([`Page`]): a paper
//! colour, a background image that covers the page, a logo of its own,
//! fonts of its own, and fields placed on the page in millimetres
//! ([`Field`]). A field shows a text ([`TextSource`]: a free text, or
//! something of the certificate such as the place, the name or the values
//! of the run) or an image ([`ImageSource`]); the fields are drawn in their
//! order. A text is made smaller down to its minimum size when it does not
//! fit its field, then wrapped; nothing is cut off.
//!
//! The values follow the rules of themes ([`crate::theme`]): colours only
//! in hex, font families only of letters, digits, spaces, `_` and `-`,
//! fonts bundled, generic or of the package's own, files only as paths
//! inside the package. Lengths and sizes have at most one decimal
//! ([`Tenths`]). Every value has its field in an [`Invalid`], named as in
//! the manifest (`certificate.fields[3].x`).

use serde::{Serialize, Serializer, ser::SerializeMap};
use serde_json::{Map, Value};

use crate::extensions::{Invalid, Reason};
use crate::theme::{
    FileUse, FontChoice, FontStyle, MAX_FONT_FILES, file_path, font, font_style, invalid, is_color,
    is_family, is_known_family, join, object, only_keys,
};

/// The most fields of a design.
pub const MAX_FIELDS: usize = 60;

/// The most font families of a design's own.
pub const MAX_FONTS: usize = 8;

/// The most characters of a free text.
pub const MAX_TEXT_CHARS: usize = 500;

/// The smallest size of a text, in pt.
pub const MIN_TEXT_SIZE: Tenths = Tenths::whole(4);

/// The largest size of a text, in pt.
pub const MAX_TEXT_SIZE: Tenths = Tenths::whole(200);

/// The smallest width and height of a field, in mm.
pub const MIN_FIELD_EDGE: Tenths = Tenths::whole(1);

/// The paper's colour if the design gives none.
pub const DEFAULT_PAPER: &str = "#ffffff";

/// A text's colour if its field gives none.
pub const DEFAULT_COLOR: &str = "#000000";

/// A text's font if its field gives none: a bundled family.
pub const DEFAULT_FAMILY: &str = "Inter";

/// A text's weight if its field gives none.
pub const DEFAULT_WEIGHT: u16 = 400;

/// Where in the manifest the design is.
const AT: &str = "certificate";

/// A length in mm or a size in pt to a tenth, as a count of tenths:
/// `Tenths(125)` is 12.5. Written as a number, whole where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Tenths(pub u32);

impl Tenths {
    /// `n` whole units.
    pub const fn whole(n: u32) -> Tenths {
        Tenths(n * 10)
    }

    /// The value as a number (`12.5`).
    pub fn get(self) -> f64 {
        f64::from(self.0) / 10.0
    }

    /// Half of it, to a tenth below, but not less than `floor`.
    fn half(self, floor: Tenths) -> Tenths {
        Tenths(self.0 / 2).max(floor)
    }
}

impl std::fmt::Display for Tenths {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 % 10 {
            0 => write!(f, "{}", self.0 / 10),
            tenth => write!(f, "{}.{tenth}", self.0 / 10),
        }
    }
}

impl Serialize for Tenths {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.is_multiple_of(10) {
            serializer.serialize_u32(self.0 / 10)
        } else {
            serializer.serialize_f64(self.get())
        }
    }
}

/// The page: A4, upright or on its side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    /// 210 × 297 mm.
    Portrait,
    /// 297 × 210 mm.
    Landscape,
}

impl Page {
    pub const ALL: [Page; 2] = [Page::Portrait, Page::Landscape];

    pub fn as_str(self) -> &'static str {
        match self {
            Page::Portrait => "portrait",
            Page::Landscape => "landscape",
        }
    }

    pub fn parse(text: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|page| page.as_str() == text)
    }

    /// The width in mm.
    pub fn width(self) -> Tenths {
        match self {
            Page::Portrait => Tenths::whole(210),
            Page::Landscape => Tenths::whole(297),
        }
    }

    /// The height in mm.
    pub fn height(self) -> Tenths {
        match self {
            Page::Portrait => Tenths::whole(297),
            Page::Landscape => Tenths::whole(210),
        }
    }
}

/// A certificate design, as the manifest's `certificate` holds it, with
/// every default filled in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CertificateFile {
    pub page: Page,
    /// The colour under the background, in hex.
    pub paper: String,
    /// An image of the package that covers the whole page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
    /// The design's own logo, an image of the package; without it the
    /// logo field shows the logo for printouts or the track's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// Font families of the design's own, each with its files.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<FontChoice>,
    /// The fields in the order they are drawn.
    pub fields: Vec<Field>,
}

/// The background image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Background {
    /// The path in the package.
    pub file: String,
}

/// A field placed on the page: where it is, in mm from the top left
/// corner, and what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub x: Tenths,
    pub y: Tenths,
    pub width: Tenths,
    pub height: Tenths,
    pub content: FieldContent,
}

/// What a field shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldContent {
    Text {
        source: TextSource,
        style: TextStyle,
    },
    Image {
        source: ImageSource,
        fit: ImageFit,
    },
}

/// Where a text field's text comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSource {
    /// A text of the design's own, as the club wrote it (line breaks
    /// kept), in no particular language.
    Text(String),
    /// The place as an ordinal ("1st").
    Place,
    /// The driver's or the team's name.
    Name,
    /// A team's drivers, joined by " · "; empty for a driver alone.
    Drivers,
    Car,
    /// What the run was (a race, a qualifying, a series, an evening).
    Run,
    Event,
    Location,
    Date,
    /// A line at the top of the field, the signature's caption under it.
    Signature {
        line_color: String,
    },
    /// The values of the run the built-in designs show, each with its
    /// label.
    Values {
        layout: ValuesLayout,
        label_size: Tenths,
        label_color: String,
    },
}

/// Where an image field's image comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSource {
    /// The design's logo, else the logo for printouts, else the track's.
    Logo,
    DriverPhoto,
    CarImage,
    /// An image of the package, by its path.
    Image(String),
}

/// How a text field's text looks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextStyle {
    pub font: FieldFont,
    /// In pt.
    pub size: Tenths,
    /// In pt: how small the text may get before it is wrapped.
    pub min_size: Tenths,
    /// In hex.
    pub color: String,
    pub align: Align,
}

/// A text field's font: a bundled or generic family or one of the
/// design's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldFont {
    pub family: String,
    pub weight: u16,
    pub style: FontStyle,
}

impl Default for FieldFont {
    fn default() -> Self {
        FieldFont {
            family: DEFAULT_FAMILY.to_owned(),
            weight: DEFAULT_WEIGHT,
            style: FontStyle::Normal,
        }
    }
}

/// How a text sits in its field across; down, it is always in the middle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// How an image fills its field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFit {
    /// All of it, as large as fits.
    #[default]
    Contain,
    /// The whole field, cut where it sticks out.
    Cover,
}

/// How the values block lays out its values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValuesLayout {
    /// Side by side, each value over its label, as the built-in designs.
    #[default]
    Row,
    /// One line each: "label: value".
    Column,
}

/// The kinds of fields, as `kind` names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldKind {
    Text,
    Place,
    Name,
    Drivers,
    Car,
    Run,
    Event,
    Location,
    Date,
    Signature,
    Values,
    Logo,
    DriverPhoto,
    CarImage,
    Image,
}

/// The keys every field has.
const FRAME_KEYS: [&str; 5] = ["kind", "x", "y", "width", "height"];

/// The keys of how a text looks.
const STYLE_KEYS: [&str; 5] = ["font", "size", "min_size", "color", "align"];

impl FieldKind {
    pub const ALL: [FieldKind; 15] = [
        FieldKind::Text,
        FieldKind::Place,
        FieldKind::Name,
        FieldKind::Drivers,
        FieldKind::Car,
        FieldKind::Run,
        FieldKind::Event,
        FieldKind::Location,
        FieldKind::Date,
        FieldKind::Signature,
        FieldKind::Values,
        FieldKind::Logo,
        FieldKind::DriverPhoto,
        FieldKind::CarImage,
        FieldKind::Image,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FieldKind::Text => "text",
            FieldKind::Place => "place",
            FieldKind::Name => "name",
            FieldKind::Drivers => "drivers",
            FieldKind::Car => "car",
            FieldKind::Run => "run",
            FieldKind::Event => "event",
            FieldKind::Location => "location",
            FieldKind::Date => "date",
            FieldKind::Signature => "signature",
            FieldKind::Values => "values",
            FieldKind::Logo => "logo",
            FieldKind::DriverPhoto => "driver_photo",
            FieldKind::CarImage => "car_image",
            FieldKind::Image => "image",
        }
    }

    pub fn parse(text: &str) -> Option<FieldKind> {
        FieldKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }

    /// Whether a field of the kind shows a text (else an image).
    pub fn is_text(self) -> bool {
        !matches!(
            self,
            FieldKind::Logo | FieldKind::DriverPhoto | FieldKind::CarImage | FieldKind::Image
        )
    }

    /// The keys a field of the kind may have, `kind` and its place first.
    pub fn keys(self) -> Vec<&'static str> {
        let mut keys = FRAME_KEYS.to_vec();
        match self {
            FieldKind::Text => keys.push("text"),
            FieldKind::Image => keys.push("file"),
            _ => {}
        }
        if self.is_text() {
            keys.extend(STYLE_KEYS);
        } else {
            keys.push("fit");
        }
        match self {
            FieldKind::Signature => keys.push("line_color"),
            FieldKind::Values => keys.extend(["layout", "label_size", "label_color"]),
            _ => {}
        }
        keys
    }
}

impl Field {
    pub fn kind(&self) -> FieldKind {
        match &self.content {
            FieldContent::Text { source, .. } => match source {
                TextSource::Text(_) => FieldKind::Text,
                TextSource::Place => FieldKind::Place,
                TextSource::Name => FieldKind::Name,
                TextSource::Drivers => FieldKind::Drivers,
                TextSource::Car => FieldKind::Car,
                TextSource::Run => FieldKind::Run,
                TextSource::Event => FieldKind::Event,
                TextSource::Location => FieldKind::Location,
                TextSource::Date => FieldKind::Date,
                TextSource::Signature { .. } => FieldKind::Signature,
                TextSource::Values { .. } => FieldKind::Values,
            },
            FieldContent::Image { source, .. } => match source {
                ImageSource::Logo => FieldKind::Logo,
                ImageSource::DriverPhoto => FieldKind::DriverPhoto,
                ImageSource::CarImage => FieldKind::CarImage,
                ImageSource::Image(_) => FieldKind::Image,
            },
        }
    }
}

/// Written as the manifest holds it: `kind`, the free text or file, the
/// place, then the rest, every default written out.
impl Serialize for Field {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("kind", self.kind().as_str())?;
        match &self.content {
            FieldContent::Text {
                source: TextSource::Text(text),
                ..
            } => map.serialize_entry("text", text)?,
            FieldContent::Image {
                source: ImageSource::Image(file),
                ..
            } => map.serialize_entry("file", file)?,
            _ => {}
        }
        map.serialize_entry("x", &self.x)?;
        map.serialize_entry("y", &self.y)?;
        map.serialize_entry("width", &self.width)?;
        map.serialize_entry("height", &self.height)?;
        match &self.content {
            FieldContent::Text { source, style } => {
                map.serialize_entry("font", &style.font)?;
                map.serialize_entry("size", &style.size)?;
                map.serialize_entry("min_size", &style.min_size)?;
                map.serialize_entry("color", &style.color)?;
                map.serialize_entry("align", &style.align)?;
                match source {
                    TextSource::Signature { line_color } => {
                        map.serialize_entry("line_color", line_color)?;
                    }
                    TextSource::Values {
                        layout,
                        label_size,
                        label_color,
                    } => {
                        map.serialize_entry("layout", layout)?;
                        map.serialize_entry("label_size", label_size)?;
                        map.serialize_entry("label_color", label_color)?;
                    }
                    _ => {}
                }
            }
            FieldContent::Image { fit, .. } => map.serialize_entry("fit", fit)?,
        }
        map.end()
    }
}

/// Brings the `certificate` of a manifest written for an older `api` up to
/// the current one. Nothing has changed yet: version 1 is the first.
pub fn migrate(_api: u32, certificate: Value) -> Value {
    certificate
}

fn bad_value(field: &str, detail: impl Into<String>) -> Invalid {
    invalid(Reason::BadValue, field, detail)
}

/// A number at `field` from `min` to `max` with at most one decimal.
fn tenths(value: Option<&Value>, field: &str, min: Tenths, max: Tenths) -> Result<Tenths, Invalid> {
    let bad = || {
        bad_value(
            field,
            format!("{field} is no number from {min} to {max} with at most one decimal"),
        )
    };
    let number = value.and_then(Value::as_f64).ok_or_else(bad)?;
    let scaled = number * 10.0;
    let rounded = scaled.round();
    if !scaled.is_finite() || (scaled - rounded).abs() > 1e-6 {
        return Err(bad());
    }
    if rounded < f64::from(min.0) || rounded > f64::from(max.0) {
        return Err(bad());
    }
    // Within `min` and `max`, so a whole number that fits.
    Ok(Tenths(rounded as u32))
}

/// A colour at `field`, `default` if it is not given.
fn color(map: &Map<String, Value>, at: &str, key: &str, default: &str) -> Result<String, Invalid> {
    match map.get(key) {
        None => Ok(default.to_owned()),
        Some(value) => match value.as_str() {
            Some(color) if is_color(color) => Ok(color.to_owned()),
            _ => {
                let field = join(at, key);
                Err(invalid(
                    Reason::BadColor,
                    &field,
                    format!("{field} is no colour as #rgb, #rrggbb or #rrggbbaa"),
                ))
            }
        },
    }
}

/// One of `choices` at `key`, `T::default()` if it is not given.
fn choice<T: Copy + Default>(
    map: &Map<String, Value>,
    at: &str,
    key: &str,
    choices: &[(&str, T)],
) -> Result<T, Invalid> {
    let Some(value) = map.get(key) else {
        return Ok(T::default());
    };
    let text = value.as_str().unwrap_or_default();
    choices
        .iter()
        .find(|(name, _)| *name == text)
        .map(|(_, choice)| *choice)
        .ok_or_else(|| {
            let field = join(at, key);
            let names: Vec<&str> = choices.iter().map(|(name, _)| *name).collect();
            bad_value(&field, format!("{field} is none of {}", names.join(", ")))
        })
}

/// The design's own font families, each with files.
fn own_fonts(value: &Value) -> Result<Vec<FontChoice>, Invalid> {
    let at = join(AT, "fonts");
    let list = value
        .as_array()
        .filter(|list| list.len() <= MAX_FONTS)
        .ok_or_else(|| bad_value(&at, format!("{at} must list at most {MAX_FONTS} fonts")))?;
    let mut fonts: Vec<FontChoice> = Vec::new();
    for (index, entry) in list.iter().enumerate() {
        let field = format!("{at}[{index}]");
        let map = object(entry, &field)?;
        only_keys(map, &field, &["family", "files"])?;
        if !map.contains_key("files") {
            let files = join(&field, "files");
            return Err(bad_value(
                &files,
                format!("{files} must list 1 to {MAX_FONT_FILES} files"),
            ));
        }
        let choice = font(entry, &field)?;
        if fonts.iter().any(|other| other.family == choice.family) {
            let family = join(&field, "family");
            return Err(bad_value(
                &family,
                format!("{:?} is in {at} twice", choice.family),
            ));
        }
        fonts.push(choice);
    }
    Ok(fonts)
}

/// A text field's font: a family bundled, generic or of the design's own.
fn field_font(value: &Value, at: &str, own: &[FontChoice]) -> Result<FieldFont, Invalid> {
    let map = object(value, at)?;
    only_keys(map, at, &["family", "weight", "style"])?;
    let family_field = join(at, "family");
    let family = map
        .get("family")
        .and_then(Value::as_str)
        .filter(|family| is_family(family))
        .ok_or_else(|| {
            invalid(
                Reason::BadFamily,
                &family_field,
                format!(
                    "{family_field} must be 1 to {} letters, digits, spaces, _ and -",
                    crate::theme::MAX_FAMILY_CHARS
                ),
            )
        })?;
    if !is_known_family(family) && !own.iter().any(|choice| choice.family == family) {
        return Err(invalid(
            Reason::UnknownFamily,
            &family_field,
            format!(
                "{family:?} is neither a bundled nor a generic font family nor one of {AT}.fonts"
            ),
        ));
    }
    let weight = match map.get("weight") {
        None => DEFAULT_WEIGHT,
        Some(weight) => weight
            .as_u64()
            .and_then(|weight| u16::try_from(weight).ok())
            .filter(|weight| (1..=1000).contains(weight))
            .ok_or_else(|| {
                let field = join(at, "weight");
                bad_value(&field, format!("{field} is no whole number from 1 to 1000"))
            })?,
    };
    let style = map
        .get("style")
        .map(|style| font_style(style, &join(at, "style")))
        .transpose()?
        .unwrap_or(FontStyle::Normal);
    Ok(FieldFont {
        family: family.to_owned(),
        weight,
        style,
    })
}

fn text_style(
    map: &Map<String, Value>,
    at: &str,
    own: &[FontChoice],
) -> Result<TextStyle, Invalid> {
    let font = map
        .get("font")
        .map(|font| field_font(font, &join(at, "font"), own))
        .transpose()?
        .unwrap_or_default();
    let size = tenths(
        map.get("size"),
        &join(at, "size"),
        MIN_TEXT_SIZE,
        MAX_TEXT_SIZE,
    )?;
    let min_size = match map.get("min_size") {
        None => size.half(MIN_TEXT_SIZE),
        Some(value) => {
            let field = join(at, "min_size");
            let min_size = tenths(Some(value), &field, MIN_TEXT_SIZE, MAX_TEXT_SIZE)?;
            if min_size > size {
                return Err(bad_value(
                    &field,
                    format!("{field} ({min_size}) is more than the size ({size})"),
                ));
            }
            min_size
        }
    };
    Ok(TextStyle {
        font,
        size,
        min_size,
        color: color(map, at, "color", DEFAULT_COLOR)?,
        align: choice(
            map,
            at,
            "align",
            &[
                ("left", Align::Left),
                ("center", Align::Center),
                ("right", Align::Right),
            ],
        )?,
    })
}

/// The field at `at` on `page`.
fn field(value: &Value, at: &str, page: Page, own: &[FontChoice]) -> Result<Field, Invalid> {
    let map = object(value, at)?;
    let kind_field = join(at, "kind");
    let kind = map
        .get("kind")
        .and_then(Value::as_str)
        .and_then(FieldKind::parse)
        .ok_or_else(|| {
            let kinds: Vec<&str> = FieldKind::ALL.iter().map(|kind| kind.as_str()).collect();
            bad_value(
                &kind_field,
                format!("{kind_field} is none of {}", kinds.join(", ")),
            )
        })?;
    only_keys(map, at, &kind.keys())?;
    let (page_width, page_height) = (page.width(), page.height());
    let x = tenths(
        map.get("x"),
        &join(at, "x"),
        Tenths(0),
        Tenths(page_width.0 - MIN_FIELD_EDGE.0),
    )?;
    let y = tenths(
        map.get("y"),
        &join(at, "y"),
        Tenths(0),
        Tenths(page_height.0 - MIN_FIELD_EDGE.0),
    )?;
    let width = tenths(
        map.get("width"),
        &join(at, "width"),
        MIN_FIELD_EDGE,
        page_width,
    )?;
    let height = tenths(
        map.get("height"),
        &join(at, "height"),
        MIN_FIELD_EDGE,
        page_height,
    )?;
    let page_name = page.as_str();
    if x.0 + width.0 > page_width.0 {
        let field = join(at, "x");
        return Err(bad_value(
            &field,
            format!(
                "{field} {x} and the width {width} reach past the {page_name} page's {page_width} mm"
            ),
        ));
    }
    if y.0 + height.0 > page_height.0 {
        let field = join(at, "y");
        return Err(bad_value(
            &field,
            format!(
                "{field} {y} and the height {height} reach past the {page_name} page's {page_height} mm"
            ),
        ));
    }
    let content = if kind.is_text() {
        let free_text = if kind == FieldKind::Text {
            let field = join(at, "text");
            let text = map
                .get("text")
                .and_then(Value::as_str)
                .filter(|text| (1..=MAX_TEXT_CHARS).contains(&text.chars().count()))
                .ok_or_else(|| {
                    bad_value(
                        &field,
                        format!("{field} is no text of 1 to {MAX_TEXT_CHARS} characters"),
                    )
                })?;
            Some(text.to_owned())
        } else {
            None
        };
        let style = text_style(map, at, own)?;
        let source = match kind {
            FieldKind::Text => TextSource::Text(free_text.unwrap_or_default()),
            FieldKind::Place => TextSource::Place,
            FieldKind::Name => TextSource::Name,
            FieldKind::Drivers => TextSource::Drivers,
            FieldKind::Car => TextSource::Car,
            FieldKind::Run => TextSource::Run,
            FieldKind::Event => TextSource::Event,
            FieldKind::Location => TextSource::Location,
            FieldKind::Date => TextSource::Date,
            FieldKind::Signature => TextSource::Signature {
                line_color: color(map, at, "line_color", &style.color)?,
            },
            FieldKind::Values => TextSource::Values {
                layout: choice(
                    map,
                    at,
                    "layout",
                    &[("row", ValuesLayout::Row), ("column", ValuesLayout::Column)],
                )?,
                label_size: match map.get("label_size") {
                    None => style.size.half(MIN_TEXT_SIZE),
                    Some(value) => tenths(
                        Some(value),
                        &join(at, "label_size"),
                        MIN_TEXT_SIZE,
                        MAX_TEXT_SIZE,
                    )?,
                },
                label_color: color(map, at, "label_color", &style.color)?,
            },
            FieldKind::Logo | FieldKind::DriverPhoto | FieldKind::CarImage | FieldKind::Image => {
                unreachable!("an image's kind")
            }
        };
        FieldContent::Text { source, style }
    } else {
        let source = match kind {
            FieldKind::Logo => ImageSource::Logo,
            FieldKind::DriverPhoto => ImageSource::DriverPhoto,
            FieldKind::CarImage => ImageSource::CarImage,
            FieldKind::Image => ImageSource::Image(file_path(
                map.get("file").unwrap_or(&Value::Null),
                &join(at, "file"),
                false,
            )?),
            FieldKind::Text
            | FieldKind::Place
            | FieldKind::Name
            | FieldKind::Drivers
            | FieldKind::Car
            | FieldKind::Run
            | FieldKind::Event
            | FieldKind::Location
            | FieldKind::Date
            | FieldKind::Signature
            | FieldKind::Values => unreachable!("a text's kind"),
        };
        let fit = choice(
            map,
            at,
            "fit",
            &[("contain", ImageFit::Contain), ("cover", ImageFit::Cover)],
        )?;
        FieldContent::Image { source, fit }
    };
    Ok(Field {
        x,
        y,
        width,
        height,
        content,
    })
}

impl CertificateFile {
    /// Reads and checks a manifest's `certificate`. What needs the
    /// package's files (whether those it names are there, and of their
    /// type) is checked with them. The first rule broken is told, with its
    /// field (`certificate.fields[3].x`).
    pub fn from_value(value: &Value) -> Result<CertificateFile, Invalid> {
        let map = object(value, AT).map_err(|error| Invalid {
            reason: Reason::BadManifest,
            ..error
        })?;
        only_keys(
            map,
            AT,
            &["page", "paper", "background", "logo", "fonts", "fields"],
        )?;
        let page_field = join(AT, "page");
        let page = map
            .get("page")
            .and_then(Value::as_str)
            .and_then(Page::parse)
            .ok_or_else(|| {
                bad_value(
                    &page_field,
                    format!("{page_field} is neither portrait nor landscape"),
                )
            })?;
        let paper = color(map, AT, "paper", DEFAULT_PAPER)?;
        let background = match map.get("background") {
            None => None,
            Some(background) => {
                let at = join(AT, "background");
                let background = object(background, &at)?;
                only_keys(background, &at, &["file"])?;
                Some(Background {
                    file: file_path(
                        background.get("file").unwrap_or(&Value::Null),
                        &join(&at, "file"),
                        false,
                    )?,
                })
            }
        };
        let logo = map
            .get("logo")
            .map(|logo| file_path(logo, &join(AT, "logo"), false))
            .transpose()?;
        let fonts = map
            .get("fonts")
            .map(own_fonts)
            .transpose()?
            .unwrap_or_default();
        let fields_field = join(AT, "fields");
        let list = map
            .get("fields")
            .and_then(Value::as_array)
            .filter(|list| list.len() <= MAX_FIELDS)
            .ok_or_else(|| {
                bad_value(
                    &fields_field,
                    format!("{fields_field} must list at most {MAX_FIELDS} fields"),
                )
            })?;
        let fields = list
            .iter()
            .enumerate()
            .map(|(index, entry)| field(entry, &format!("{fields_field}[{index}]"), page, &fonts))
            .collect::<Result<_, _>>()?;
        Ok(CertificateFile {
            page,
            paper,
            background,
            logo,
            fonts,
            fields,
        })
    }

    /// The files the design names, in the order of the manifest: the
    /// background, the logo, the fonts' files and the fields' images, each
    /// with its field and whether it must be a font (else an image).
    pub fn files(&self) -> Vec<FileUse> {
        let mut uses = Vec::new();
        let image = |field: String, path: &str| FileUse {
            field,
            path: path.to_owned(),
            font: false,
        };
        if let Some(background) = &self.background {
            uses.push(image(format!("{AT}.background.file"), &background.file));
        }
        if let Some(logo) = &self.logo {
            uses.push(image(format!("{AT}.logo"), logo));
        }
        for (index, choice) in self.fonts.iter().enumerate() {
            for (number, file) in choice.files.iter().enumerate() {
                uses.push(FileUse {
                    field: format!("{AT}.fonts[{index}].files[{number}].file"),
                    path: file.file.clone(),
                    font: true,
                });
            }
        }
        for (index, field) in self.fields.iter().enumerate() {
            if let FieldContent::Image {
                source: ImageSource::Image(file),
                ..
            } = &field.content
            {
                uses.push(image(format!("{AT}.fields[{index}].file"), file));
            }
        }
        uses
    }
}

/// The layout a new design starts with: portrait, bundled fonts only, no
/// files, with the title, the logo, the event, the place, the name, the
/// drivers, the car, the values, the location, the date and the
/// signature where a certificate usually has them. The title is a free
/// text in English, for the club to change.
pub fn starter_design() -> CertificateFile {
    let dark = "#1f2937";
    let grey = "#4b5563";
    let text = |source: TextSource,
                frame: [u32; 4],
                font: (&str, u16),
                sizes: [u32; 2],
                color: &str,
                align: Align| {
        Field {
            x: Tenths::whole(frame[0]),
            y: Tenths::whole(frame[1]),
            width: Tenths::whole(frame[2]),
            height: Tenths::whole(frame[3]),
            content: FieldContent::Text {
                source,
                style: TextStyle {
                    font: FieldFont {
                        family: font.0.to_owned(),
                        weight: font.1,
                        style: FontStyle::Normal,
                    },
                    size: Tenths::whole(sizes[0]),
                    min_size: Tenths::whole(sizes[1]),
                    color: color.to_owned(),
                    align,
                },
            },
        }
    };
    let serif = "Noto Serif Display";
    let center = Align::Center;
    CertificateFile {
        page: Page::Portrait,
        paper: DEFAULT_PAPER.to_owned(),
        background: None,
        logo: None,
        fonts: Vec::new(),
        fields: vec![
            Field {
                x: Tenths::whole(80),
                y: Tenths::whole(15),
                width: Tenths::whole(50),
                height: Tenths::whole(25),
                content: FieldContent::Image {
                    source: ImageSource::Logo,
                    fit: ImageFit::Contain,
                },
            },
            text(
                TextSource::Text("Certificate".to_owned()),
                [15, 45, 180, 22],
                (serif, 600),
                [44, 24],
                dark,
                center,
            ),
            text(
                TextSource::Event,
                [15, 70, 180, 10],
                (DEFAULT_FAMILY, 400),
                [16, 9],
                grey,
                center,
            ),
            text(
                TextSource::Place,
                [55, 90, 100, 35],
                (serif, 700),
                [64, 32],
                dark,
                center,
            ),
            text(
                TextSource::Name,
                [15, 135, 180, 20],
                (serif, 600),
                [32, 16],
                dark,
                center,
            ),
            text(
                TextSource::Drivers,
                [15, 157, 180, 9],
                (DEFAULT_FAMILY, 400),
                [13, 8],
                grey,
                center,
            ),
            text(
                TextSource::Car,
                [15, 168, 180, 9],
                (DEFAULT_FAMILY, 400),
                [13, 8],
                grey,
                center,
            ),
            text(
                TextSource::Values {
                    layout: ValuesLayout::Row,
                    label_size: Tenths::whole(9),
                    label_color: grey.to_owned(),
                },
                [20, 190, 170, 25],
                (DEFAULT_FAMILY, 600),
                [16, 10],
                dark,
                center,
            ),
            text(
                TextSource::Location,
                [20, 240, 85, 8],
                (DEFAULT_FAMILY, 400),
                [11, 7],
                grey,
                Align::Left,
            ),
            text(
                TextSource::Date,
                [20, 249, 85, 8],
                (DEFAULT_FAMILY, 400),
                [11, 7],
                grey,
                Align::Left,
            ),
            text(
                TextSource::Signature {
                    line_color: dark.to_owned(),
                },
                [120, 243, 70, 14],
                (DEFAULT_FAMILY, 400),
                [10, 7],
                grey,
                center,
            ),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{FontFile, Weight};
    use serde_json::json;

    const EXAMPLE: &str = include_str!("../../../schemas/examples/extension.v1.certificate.json");
    const MINIMAL: &str =
        include_str!("../../../schemas/examples/extension.v1.certificate-minimal.json");

    fn certificate_of(manifest: &str) -> Value {
        let manifest: Value = serde_json::from_str(manifest).unwrap();
        crate::extensions::first_part(&manifest, crate::extensions::Kind::Certificate).unwrap()
    }

    /// `base` with the value at the JSON pointer `path` set, or removed
    /// for `None`.
    fn with(base: &Value, path: &str, value: Option<Value>) -> Value {
        let mut result = base.clone();
        let (parent, key) = path.rsplit_once('/').unwrap();
        let parent = result.pointer_mut(parent).unwrap();
        match (parent, value) {
            (Value::Object(map), Some(value)) => {
                map.insert(key.to_owned(), value);
            }
            (Value::Object(map), None) => {
                map.remove(key);
            }
            (Value::Array(list), Some(value)) => list[key.parse::<usize>().unwrap()] = value,
            (Value::Array(list), None) => {
                list.remove(key.parse::<usize>().unwrap());
            }
            _ => panic!("{path} is in no object or array"),
        }
        result
    }

    fn refusal(certificate: &Value) -> (Reason, Option<String>) {
        let error = CertificateFile::from_value(certificate).unwrap_err();
        (error.reason, error.field)
    }

    #[test]
    fn the_example_is_read_with_every_kind_of_field() {
        let design = CertificateFile::from_value(&certificate_of(EXAMPLE)).unwrap();
        assert_eq!(design.page, Page::Landscape);
        assert_eq!(design.paper, "#fffdf5");
        assert_eq!(design.background.as_ref().unwrap().file, "images/frame.svg");
        assert_eq!(design.logo.as_deref(), Some("images/club.svg"));
        assert_eq!(
            design.fonts,
            vec![FontChoice {
                family: "Club Serif".into(),
                files: vec![FontFile {
                    file: "fonts/club-serif.woff2".into(),
                    weight: Some(Weight::Range(400, 700)),
                    style: Some(FontStyle::Normal),
                }],
            }]
        );
        let mut kinds: Vec<&str> = design.fields.iter().map(|f| f.kind().as_str()).collect();
        kinds.sort_unstable();
        let mut all: Vec<&str> = FieldKind::ALL.iter().map(|k| k.as_str()).collect();
        all.sort_unstable();
        assert_eq!(kinds, all);

        let title = &design.fields[0];
        assert_eq!(
            (title.x, title.y, title.width, title.height),
            (Tenths(200), Tenths(180), Tenths(2570), Tenths(240))
        );
        assert_eq!(
            title.content,
            FieldContent::Text {
                source: TextSource::Text("Certificate".into()),
                style: TextStyle {
                    font: FieldFont {
                        family: "Club Serif".into(),
                        weight: 700,
                        style: FontStyle::Normal,
                    },
                    size: Tenths(440),
                    min_size: Tenths(280),
                    color: "#1f2937".into(),
                    align: Align::Center,
                },
            }
        );
        let place = &design.fields[3];
        assert_eq!(place.x, Tenths(1185));
        let values = design
            .fields
            .iter()
            .find(|f| f.kind() == FieldKind::Values)
            .unwrap();
        let FieldContent::Text {
            source:
                TextSource::Values {
                    layout,
                    label_size,
                    label_color,
                },
            ..
        } = &values.content
        else {
            panic!("values")
        };
        assert_eq!(
            (*layout, *label_size, label_color.as_str()),
            (ValuesLayout::Row, Tenths(90), "#6b7280")
        );
        let sponsor = design
            .fields
            .iter()
            .find(|f| f.kind() == FieldKind::Image)
            .unwrap();
        assert_eq!(
            sponsor.content,
            FieldContent::Image {
                source: ImageSource::Image("images/sponsor.png".into()),
                fit: ImageFit::Contain,
            }
        );
    }

    #[test]
    fn what_a_design_leaves_out_has_a_default() {
        let design = CertificateFile::from_value(&certificate_of(MINIMAL)).unwrap();
        assert_eq!(design.page, Page::Portrait);
        assert_eq!(design.paper, "#ffffff");
        assert_eq!((design.background, design.logo), (None, None));
        assert!(design.fonts.is_empty());
        let FieldContent::Text { source, style } = &design.fields[0].content else {
            panic!("a text")
        };
        assert_eq!(*source, TextSource::Name);
        assert_eq!(
            *style,
            TextStyle {
                font: FieldFont {
                    family: "Inter".into(),
                    weight: 400,
                    style: FontStyle::Normal,
                },
                size: Tenths(320),
                min_size: Tenths(160),
                color: "#000000".into(),
                align: Align::Center,
            }
        );

        let field = |extra: Value| {
            let mut field = json!({"x": 10, "y": 10, "width": 50, "height": 20});
            field
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let design =
                CertificateFile::from_value(&json!({"page": "portrait", "fields": [field]}))
                    .unwrap();
            design.fields[0].content.clone()
        };
        // Half the size, to a tenth below, never under 4 pt.
        let min_size = |size: Value| match field(json!({"kind": "name", "size": size})) {
            FieldContent::Text { style, .. } => style.min_size,
            FieldContent::Image { .. } => panic!("a text"),
        };
        assert_eq!(min_size(json!(12.3)), Tenths(61));
        assert_eq!(min_size(json!(6)), Tenths(40));
        assert_eq!(
            field(json!({"kind": "signature", "size": 10, "color": "#123456"})),
            FieldContent::Text {
                source: TextSource::Signature {
                    line_color: "#123456".into()
                },
                style: TextStyle {
                    font: FieldFont::default(),
                    size: Tenths(100),
                    min_size: Tenths(50),
                    color: "#123456".into(),
                    align: Align::Center,
                },
            }
        );
        let FieldContent::Text { source, .. } =
            field(json!({"kind": "values", "size": 16, "color": "#abcdef"}))
        else {
            panic!("a text")
        };
        assert_eq!(
            source,
            TextSource::Values {
                layout: ValuesLayout::Row,
                label_size: Tenths(80),
                label_color: "#abcdef".into(),
            }
        );
        assert_eq!(
            field(json!({"kind": "driver_photo"})),
            FieldContent::Image {
                source: ImageSource::DriverPhoto,
                fit: ImageFit::Contain,
            }
        );
        let FieldContent::Text { style, .. } =
            field(json!({"kind": "car", "size": 10, "font": {"family": "Tangerine"}}))
        else {
            panic!("a text")
        };
        assert_eq!(
            (style.font.weight, style.font.style),
            (400, FontStyle::Normal)
        );
    }

    #[test]
    fn each_rule_is_told_with_its_reason_and_field() {
        let full = certificate_of(EXAMPLE);
        let set = |path: &str, value: Value| with(&full, path, Some(value));
        let without = |path: &str| with(&full, path, None);
        let too_many: Vec<Value> = (0..=MAX_FIELDS)
            .map(|_| json!({"kind": "logo", "x": 0, "y": 0, "width": 10, "height": 10}))
            .collect();
        let font = json!({"family": "F", "files": [{"file": "f.woff2"}]});
        let field = "certificate.fields";
        for (sample, reason, at) in [
            (json!([]), Reason::BadManifest, "certificate".to_owned()),
            (
                set("/rotate", json!(90)),
                Reason::UnknownValue,
                "certificate.rotate".into(),
            ),
            (
                without("/page"),
                Reason::BadValue,
                "certificate.page".into(),
            ),
            (
                set("/page", json!("a5")),
                Reason::BadValue,
                "certificate.page".into(),
            ),
            (
                set("/paper", json!("white")),
                Reason::BadColor,
                "certificate.paper".into(),
            ),
            (
                set("/background/fit", json!("cover")),
                Reason::UnknownValue,
                "certificate.background.fit".into(),
            ),
            (
                without("/background/file"),
                Reason::BadPath,
                "certificate.background.file".into(),
            ),
            (
                set("/background/file", json!("../frame.svg")),
                Reason::UnsafePath,
                "certificate.background.file".into(),
            ),
            (
                set("/logo", json!("fonts/club.woff2")),
                Reason::WrongFileKind,
                "certificate.logo".into(),
            ),
            (
                set("/fonts", json!(vec![font.clone(); MAX_FONTS + 1])),
                Reason::BadValue,
                "certificate.fonts".into(),
            ),
            (
                set("/fonts/0/files", json!([])),
                Reason::BadValue,
                "certificate.fonts[0].files".into(),
            ),
            (
                without("/fonts/0/files"),
                Reason::BadValue,
                "certificate.fonts[0].files".into(),
            ),
            (
                set("/fonts/0/family", json!("Club; serif")),
                Reason::BadFamily,
                "certificate.fonts[0].family".into(),
            ),
            (
                set("/fonts/0/files/0/file", json!("images/frame.svg")),
                Reason::WrongFileKind,
                "certificate.fonts[0].files[0].file".into(),
            ),
            (
                set("/fonts/0/files/0/weight", json!(0)),
                Reason::BadValue,
                "certificate.fonts[0].files[0].weight".into(),
            ),
            (
                set("/fonts", json!([font.clone(), font])),
                Reason::BadValue,
                "certificate.fonts[1].family".into(),
            ),
            (without("/fields"), Reason::BadValue, field.into()),
            (
                set("/fields", json!(too_many)),
                Reason::BadValue,
                field.into(),
            ),
            (
                set("/fields/1", json!("run")),
                Reason::BadValue,
                format!("{field}[1]"),
            ),
            (
                set("/fields/1/kind", json!("ribbon")),
                Reason::BadValue,
                format!("{field}[1].kind"),
            ),
            (
                without("/fields/1/kind"),
                Reason::BadValue,
                format!("{field}[1].kind"),
            ),
            (
                set("/fields/1/rotate", json!(90)),
                Reason::UnknownValue,
                format!("{field}[1].rotate"),
            ),
            (
                set("/fields/1/fit", json!("cover")),
                Reason::UnknownValue,
                format!("{field}[1].fit"),
            ),
            (
                set("/fields/1/text", json!("Hi")),
                Reason::UnknownValue,
                format!("{field}[1].text"),
            ),
            (
                set("/fields/2/size", json!(10)),
                Reason::UnknownValue,
                format!("{field}[2].size"),
            ),
            (
                set("/fields/5/layout", json!("row")),
                Reason::UnknownValue,
                format!("{field}[5].layout"),
            ),
            (
                set("/fields/5/line_color", json!("#000")),
                Reason::UnknownValue,
                format!("{field}[5].line_color"),
            ),
            (
                without("/fields/1/x"),
                Reason::BadValue,
                format!("{field}[1].x"),
            ),
            (
                set("/fields/1/x", json!(-1)),
                Reason::BadValue,
                format!("{field}[1].x"),
            ),
            (
                set("/fields/1/x", json!("20")),
                Reason::BadValue,
                format!("{field}[1].x"),
            ),
            (
                set("/fields/1/x", json!(20.25)),
                Reason::BadValue,
                format!("{field}[1].x"),
            ),
            (
                set("/fields/1/x", json!(296.1)),
                Reason::BadValue,
                format!("{field}[1].x"),
            ),
            (
                set("/fields/1/x", json!(41)),
                Reason::BadValue,
                format!("{field}[1].x"),
            ),
            (
                set("/fields/1/y", json!(203)),
                Reason::BadValue,
                format!("{field}[1].y"),
            ),
            (
                set("/fields/1/width", json!(0.9)),
                Reason::BadValue,
                format!("{field}[1].width"),
            ),
            (
                set("/fields/1/width", json!(298)),
                Reason::BadValue,
                format!("{field}[1].width"),
            ),
            (
                set("/fields/1/height", json!(211)),
                Reason::BadValue,
                format!("{field}[1].height"),
            ),
            (
                set("/page", json!("portrait")),
                Reason::BadValue,
                format!("{field}[0].width"),
            ),
            (
                without("/fields/1/size"),
                Reason::BadValue,
                format!("{field}[1].size"),
            ),
            (
                set("/fields/1/size", json!(3.9)),
                Reason::BadValue,
                format!("{field}[1].size"),
            ),
            (
                set("/fields/1/size", json!(200.1)),
                Reason::BadValue,
                format!("{field}[1].size"),
            ),
            (
                set("/fields/1/min_size", json!(12.1)),
                Reason::BadValue,
                format!("{field}[1].min_size"),
            ),
            (
                set("/fields/1/min_size", json!(3)),
                Reason::BadValue,
                format!("{field}[1].min_size"),
            ),
            (
                set("/fields/1/color", json!("#12345")),
                Reason::BadColor,
                format!("{field}[1].color"),
            ),
            (
                set("/fields/1/align", json!("justify")),
                Reason::BadValue,
                format!("{field}[1].align"),
            ),
            (
                set("/fields/1/font", json!("Inter")),
                Reason::BadValue,
                format!("{field}[1].font"),
            ),
            (
                set("/fields/1/font", json!({})),
                Reason::BadFamily,
                format!("{field}[1].font.family"),
            ),
            (
                set("/fields/1/font", json!({"family": "Club, serif"})),
                Reason::BadFamily,
                format!("{field}[1].font.family"),
            ),
            (
                set("/fields/1/font", json!({"family": "Arial"})),
                Reason::UnknownFamily,
                format!("{field}[1].font.family"),
            ),
            (
                set("/fields/1/font", json!({"family": "Inter", "weight": 1001})),
                Reason::BadValue,
                format!("{field}[1].font.weight"),
            ),
            (
                set(
                    "/fields/1/font",
                    json!({"family": "Inter", "weight": "700"}),
                ),
                Reason::BadValue,
                format!("{field}[1].font.weight"),
            ),
            (
                set(
                    "/fields/1/font",
                    json!({"family": "Inter", "style": "oblique"}),
                ),
                Reason::BadValue,
                format!("{field}[1].font.style"),
            ),
            (
                set("/fields/1/font", json!({"family": "Inter", "size": 3})),
                Reason::UnknownValue,
                format!("{field}[1].font.size"),
            ),
            (
                without("/fields/0/text"),
                Reason::BadValue,
                format!("{field}[0].text"),
            ),
            (
                set("/fields/0/text", json!("")),
                Reason::BadValue,
                format!("{field}[0].text"),
            ),
            (
                set("/fields/0/text", json!("x".repeat(MAX_TEXT_CHARS + 1))),
                Reason::BadValue,
                format!("{field}[0].text"),
            ),
            (
                set("/fields/2/fit", json!("tile")),
                Reason::BadValue,
                format!("{field}[2].fit"),
            ),
            (
                without("/fields/13/file"),
                Reason::BadPath,
                format!("{field}[13].file"),
            ),
            (
                set("/fields/13/file", json!("fonts/club-serif.woff2")),
                Reason::WrongFileKind,
                format!("{field}[13].file"),
            ),
            (
                set("/fields/8/layout", json!("grid")),
                Reason::BadValue,
                format!("{field}[8].layout"),
            ),
            (
                set("/fields/8/label_size", json!(2)),
                Reason::BadValue,
                format!("{field}[8].label_size"),
            ),
            (
                set("/fields/8/label_color", json!("grey")),
                Reason::BadColor,
                format!("{field}[8].label_color"),
            ),
            (
                set("/fields/14/line_color", json!("black")),
                Reason::BadColor,
                format!("{field}[14].line_color"),
            ),
        ] {
            assert_eq!(refusal(&sample), (reason, Some(at.clone())), "{at}");
        }
    }

    #[test]
    fn what_is_allowed_up_to_the_limits_is_read() {
        let full = certificate_of(EXAMPLE);
        let set = |path: &str, value: Value| with(&full, path, Some(value));
        let max_fields: Vec<Value> = (0..MAX_FIELDS)
            .map(|_| json!({"kind": "logo", "x": 0, "y": 0, "width": 297, "height": 210}))
            .collect();
        let club = full["fonts"][0].clone();
        let fonts: Vec<Value> = std::iter::once(club.clone())
            .chain(
                (1..MAX_FONTS)
                    .map(|n| json!({"family": format!("F{n}"), "files": [{"file": "f.woff2"}]})),
            )
            .collect();
        for sample in [
            set("/fields", json!(max_fields)),
            set("/fields", json!([])),
            set("/fonts", json!(fonts)),
            set("/fields/1/x", json!(40)),
            set("/fields/1/x", json!(0)),
            set("/fields/1/y", json!(202)),
            set("/fields/1/size", json!(4)),
            set("/fields/1/size", json!(200)),
            set("/fields/1/size", json!(12.5)),
            set("/fields/1/min_size", json!(12)),
            set("/fields/1/x", json!(20.1)),
            set(
                "/fields/0/text",
                json!(format!("{}\nä", "x".repeat(MAX_TEXT_CHARS - 2))),
            ),
            set(
                "/fields/1/font",
                json!({"family": "monospace", "weight": 1000, "style": "italic"}),
            ),
            set("/fields/1/font", json!({"family": "Inter", "weight": 1})),
            set(
                "/fonts",
                json!([club, {"family": "Inter", "files": [{"file": "inter.woff2"}]}]),
            ),
            set("/paper", json!("#00000080")),
        ] {
            if let Err(error) = CertificateFile::from_value(&sample) {
                panic!("{error}: {sample:#}");
            }
        }
    }

    #[test]
    fn the_files_are_named_with_their_field_and_kind() {
        let design = CertificateFile::from_value(&certificate_of(EXAMPLE)).unwrap();
        let files: Vec<(String, String, bool)> = design
            .files()
            .into_iter()
            .map(|used| (used.field, used.path, used.font))
            .collect();
        assert_eq!(
            files,
            vec![
                (
                    "certificate.background.file".into(),
                    "images/frame.svg".into(),
                    false
                ),
                ("certificate.logo".into(), "images/club.svg".into(), false),
                (
                    "certificate.fonts[0].files[0].file".into(),
                    "fonts/club-serif.woff2".into(),
                    true
                ),
                (
                    "certificate.fields[13].file".into(),
                    "images/sponsor.png".into(),
                    false
                ),
            ]
        );
        let minimal = CertificateFile::from_value(&certificate_of(MINIMAL)).unwrap();
        assert!(minimal.files().is_empty());
    }

    #[test]
    fn a_written_design_reads_back_the_same() {
        for manifest in [EXAMPLE, MINIMAL] {
            let design = CertificateFile::from_value(&certificate_of(manifest)).unwrap();
            let written = serde_json::to_value(&design).unwrap();
            assert_eq!(CertificateFile::from_value(&written).unwrap(), design);
        }
        let design = CertificateFile::from_value(&certificate_of(EXAMPLE)).unwrap();
        let written = serde_json::to_value(&design).unwrap();
        assert_eq!(written["fields"][3]["x"], json!(118.5));
        assert_eq!(written["fields"][3]["y"], json!(52));
        assert_eq!(written["fields"][9]["size"], json!(14.5));
        assert_eq!(
            written["fields"][0],
            json!({
                "kind": "text", "text": "Certificate",
                "x": 20, "y": 18, "width": 257, "height": 24,
                "font": {"family": "Club Serif", "weight": 700, "style": "normal"},
                "size": 44, "min_size": 28, "color": "#1f2937", "align": "center"
            })
        );
        assert_eq!(written["fields"][13]["file"], json!("images/sponsor.png"));
        assert_eq!(written["fields"][13]["fit"], json!("contain"));
        assert_eq!(written["fields"][14]["line_color"], json!("#1f2937"));
    }

    #[test]
    fn the_starter_layout_is_a_valid_portrait_design_without_files() {
        let starter = starter_design();
        assert_eq!(starter.page, Page::Portrait);
        assert!(starter.files().is_empty());
        let written = serde_json::to_value(&starter).unwrap();
        assert_eq!(CertificateFile::from_value(&written).unwrap(), starter);
        let kinds: Vec<FieldKind> = starter.fields.iter().map(Field::kind).collect();
        for kind in [
            FieldKind::Text,
            FieldKind::Place,
            FieldKind::Name,
            FieldKind::Drivers,
            FieldKind::Car,
            FieldKind::Values,
            FieldKind::Event,
            FieldKind::Location,
            FieldKind::Date,
            FieldKind::Signature,
            FieldKind::Logo,
        ] {
            assert!(kinds.contains(&kind), "{kind:?}");
        }
    }

    #[test]
    fn the_kinds_and_pages_read_back_by_their_names() {
        for kind in FieldKind::ALL {
            assert_eq!(FieldKind::parse(kind.as_str()), Some(kind));
            assert!(kind.keys().starts_with(&FRAME_KEYS));
        }
        for page in Page::ALL {
            assert_eq!(Page::parse(page.as_str()), Some(page));
        }
        assert_eq!(FieldKind::parse("ribbon"), None);
    }

    #[test]
    fn version_1_needs_no_migration() {
        let certificate = certificate_of(EXAMPLE);
        assert_eq!(migrate(1, certificate.clone()), certificate);
    }
}
