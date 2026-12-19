//! A certificate design, a part of an extension package (an entry of the
//! manifest's `certificates`) ([`CertificateFile`]), and the rules it
//! follows.
//!
//! A design is one A4 page, portrait or landscape ([`Page`]): a paper
//! colour, a background image that covers the page, a logo of its own,
//! fonts of its own, and fields placed on the page in millimetres
//! ([`Field`]). A field shows a text ([`TextSource`]: a free text with
//! placeholders, or something of the certificate such as the place, the
//! name or the values of the run), an image ([`ImageSource`]), a line or a
//! filled box; the fields are drawn in their order. A field sits at its
//! `y`, or follows an earlier field ([`Placement::Follows`]): it starts
//! below it, and moves up when that one shows nothing. A text is made
//! smaller down to its minimum size when it does not fit its field, then
//! wrapped; nothing is cut off.
//!
//! The values follow the rules of themes ([`crate::theme`]): colours only
//! in hex, font families only of letters, digits, spaces, `_` and `-`,
//! fonts bundled, generic or of the package's own, files only as paths
//! inside the package. Lengths in mm have at most one decimal
//! ([`Tenths`]), sizes in pt and line widths two, spacing in em three
//! ([`Fixed`]). Every value has its field in an [`Invalid`], named as in
//! the manifest (`certificate.fields[3].x`).

use std::collections::BTreeMap;

use serde::{Serialize, Serializer, ser::SerializeMap};
use serde_json::{Map, Value};

use crate::extensions::{Invalid, Reason, is_valid_id};
use crate::placeholders::{self, Vocabulary};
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
pub const MIN_TEXT_SIZE: Size = Fixed::whole(4);

/// The largest size of a text, in pt.
pub const MAX_TEXT_SIZE: Size = Fixed::whole(400);

/// The shortest edge of a field, in mm.
pub const MIN_FIELD_EDGE: Tenths = Tenths::whole(1);

/// The paper's colour if a design gives none.
pub const DEFAULT_PAPER: &str = "#ffffff";

/// A text's colour if its field gives none.
pub const DEFAULT_COLOR: &str = "#000000";

/// A text's font family if its field gives none.
pub const DEFAULT_FAMILY: &str = "Inter";

/// A text's font weight if its field gives none.
pub const DEFAULT_WEIGHT: u16 = 400;

/// A text's line height, as a share of its size, if its field gives none.
pub const DEFAULT_LINE_HEIGHT: Fixed<2> = Fixed(115);

/// The line of a signature and of a line field if they give none, in mm.
pub const DEFAULT_LINE_WIDTH: Fixed<2> = Fixed(30);

/// The room between a value and its label in the values block, in mm.
pub const DEFAULT_LABEL_GAP: Tenths = Tenths(5);

/// The values a certificate's text may name, each with the formats it
/// may be given in: `{name}`, `{drivers|comma}`.
pub const PLACEHOLDERS: [(&str, &[&str]); 11] = [
    ("place", &["number"]),
    ("name", &[]),
    ("drivers", &["comma"]),
    ("car", &[]),
    ("run", &[]),
    ("event", &[]),
    ("location", &[]),
    ("date", &[]),
    ("signature", &[]),
    ("location_date", &["dot"]),
    ("event_run", &["slash", "dash"]),
];

/// The words of the page's language a text may name as `{t:word}`.
pub const WORDS: [&str; 17] = [
    "title",
    "place",
    "placing",
    "date",
    "awarded_to",
    "driven_by",
    "cheer",
    "result",
    "slot_car_race",
    "where_when",
    "where_when_short",
    "document",
    "race",
    "driver",
    "team",
    "entrant",
    "confirmed",
];

/// The values of the values block, by the names `per_value` gives them.
pub const VALUE_IDS: [&str; 10] = [
    "laps", "time", "best", "lane", "heats", "points", "wins", "rounds", "pole", "fastest",
];

/// The size of a value's icon in the values block if it gives none, in
/// mm.
pub const DEFAULT_ICON_SIZE: Tenths = Tenths(80);

/// Where in the manifest the design is.
const AT: &str = "certificate";

/// A length in mm to a tenth, as a count of tenths: `Tenths(125)` is
/// 12.5. Written as a number, whole where it is.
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

/// A number to `P` decimals, maybe below zero, as a count of its smallest
/// steps: `Fixed::<2>(125)` is 1.25. Written as a number, whole where it
/// is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Fixed<const P: u32>(pub i32);

/// A size in pt, to a hundredth.
pub type Size = Fixed<2>;

impl<const P: u32> Fixed<P> {
    /// Steps in one whole.
    const STEPS: i32 = 10_i32.pow(P);

    /// `n` whole units.
    pub const fn whole(n: i32) -> Fixed<P> {
        Fixed(n * 10_i32.pow(P))
    }

    /// The value as a number (`1.25`).
    pub fn get(self) -> f64 {
        f64::from(self.0) / f64::from(Self::STEPS)
    }

    /// Half of it, to a tenth below, but not less than `floor`.
    fn half(self, floor: Fixed<P>) -> Fixed<P> {
        let tenth = (Self::STEPS / 10).max(1);
        Fixed(self.0 / 2 / tenth * tenth).max(floor)
    }
}

impl<const P: u32> std::fmt::Display for Fixed<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0 % Self::STEPS == 0 {
            write!(f, "{}", self.0 / Self::STEPS)
        } else {
            write!(f, "{}", self.get())
        }
    }
}

impl<const P: u32> Serialize for Fixed<P> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 % Self::STEPS == 0 {
            serializer.serialize_i32(self.0 / Self::STEPS)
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
    /// A name other fields can follow it by.
    pub id: Option<String>,
    pub x: Tenths,
    /// Its top: a `y`, or below an earlier field.
    pub y: Placement,
    pub width: Tenths,
    pub height: Tenths,
    /// Turned about its middle, in degrees clockwise.
    pub rotate: Fixed<1>,
    pub content: FieldContent,
}

/// Where a field's top is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    /// At `y` mm from the top of the page.
    At(Tenths),
    /// Below an earlier field.
    Follows(Follows),
}

/// A field following another: its top is the bottom of `field` (by its
/// id; the field before it if `None`) and `gap` mm. A field that shows
/// nothing takes no room: what follows it moves up to where it would
/// have started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Follows {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// In mm, to a tenth; below zero overlaps the field followed.
    pub gap: Fixed<1>,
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
        /// Where the image sits in its field across and down when it does
        /// not fill it.
        align: Align,
        valign: VAlign,
        /// A frame as large as the field: the image inside its padding,
        /// cut to its shape, the border over it.
        frame: Option<BoxStyle>,
    },
    /// A line along the top of the field, as wide as the field.
    Line {
        color: String,
        /// In mm.
        thickness: Fixed<2>,
    },
    /// The field filled with a colour (`fill`), maybe with a border,
    /// round corners or slanted; never with padding.
    Box(BoxStyle),
}

/// A box: behind a text, as large as the text and its padding; around an
/// image or a value, or a field of its own, as large as that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BoxStyle {
    /// In hex; `None` for none (only the border, if any, is drawn).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    pub border_color: String,
    /// In mm; 0 for no border.
    pub border_width: Fixed<2>,
    pub border_style: BorderStyle,
    /// Of its corners, in mm; more than half its height rounds its ends.
    pub radius: Tenths,
    /// In degrees: its top moved right and its bottom left (below zero
    /// the other way), about its middle, as italic letters lean.
    pub skew: Fixed<1>,
    /// The room between it and its content across and down, in mm.
    pub padding_x: Tenths,
    pub padding_y: Tenths,
}

/// How a border is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderStyle {
    #[default]
    Solid,
    Dashed,
}

/// A text's shadow: a sharp copy behind it, moved by `x` and `y`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shadow {
    /// In mm, below zero to the left.
    pub x: Fixed<1>,
    /// In mm, below zero upwards.
    pub y: Fixed<1>,
    pub color: String,
}

/// How one value of the values block differs from the others; each
/// `None` takes the block's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PerValue {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_color: Option<String>,
    /// Of its cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// Of its cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
    /// Its share of the row's width against the others' (1 each if not
    /// given).
    pub weight: Fixed<2>,
    /// An image of the package above the value in a row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// Where a text field's text comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSource {
    /// A text of the design's own, as the club wrote it (line breaks
    /// kept), with placeholders in braces: `{name}`, `{t:title}`. A line
    /// whose placeholders all are empty is left out.
    Text(String),
    /// The place as an ordinal ("1st").
    Place(PlaceStyle),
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
    /// A line at the top of the field, the caption under it: `text`, the
    /// signature's caption if left out.
    Signature {
        text: String,
        line_color: String,
        line_width: Fixed<2>,
    },
    /// The values of the run the built-in designs show, each with its
    /// label.
    Values(Box<ValuesStyle>),
}

/// How the place is shown: its number and its suffix ("1" and "st").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlaceStyle {
    /// Two digits at 70 % of the size, three or more at 50 %.
    pub scale_by_digits: bool,
    pub suffix: PlaceSuffix,
    /// The word "Place" after the number, on its line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word: Option<PlaceWord>,
}

/// How the suffix of the place looks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlaceSuffix {
    /// Its size as a share of the number's.
    pub scale: Fixed<2>,
    pub color: String,
    /// The room before it, in em of the suffix.
    pub gap: Fixed<3>,
}

/// The word "Place" after the place's number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlaceWord {
    /// In pt.
    pub size: Size,
    pub color: String,
    /// The room before it, in mm.
    pub gap: Tenths,
    /// In em.
    pub letter_spacing: Fixed<3>,
}

/// How the values block looks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValuesStyle {
    pub layout: ValuesLayout,
    /// In pt.
    pub label_size: Size,
    pub label_color: String,
    pub label_font: FieldFont,
    /// In em.
    pub label_letter_spacing: Fixed<3>,
    pub label_uppercase: bool,
    /// The room between a value and its label in a row, in mm.
    pub label_gap: Tenths,
    /// The lines above and below the block and between its values.
    pub rule_color: String,
    /// In mm; 0 for none.
    pub rule_width: Fixed<2>,
    /// In mm; 0 for none.
    pub divider_width: Fixed<2>,
    /// The room inside the lines (`row`) or above and below each value
    /// (`table`), in mm.
    pub padding: Tenths,
    /// In a row, each label above its value instead of below.
    pub label_above: bool,
    /// A box round each value and its label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<BoxStyle>,
    /// The room between the values of a row, in mm.
    pub cell_gap: Tenths,
    /// The size of the values' icons, in mm.
    pub icon_size: Tenths,
    /// How single values differ, by their names ([`VALUE_IDS`]).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub per_value: BTreeMap<String, PerValue>,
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
    pub size: Size,
    /// In pt: how small the text may get when it does not fit.
    pub min_size: Size,
    /// In pt: the size it is wrapped at when even `min_size` does not fit
    /// on one line.
    pub wrap_size: Size,
    /// In hex.
    pub color: String,
    pub align: Align,
    pub valign: VAlign,
    /// As a share of the size.
    pub line_height: Fixed<2>,
    /// In em, added after each letter.
    pub letter_spacing: Fixed<3>,
    /// A centred text's letter spacing balanced: as much room before its
    /// first letter as after its last, so it stands in the middle.
    pub balance_spacing: bool,
    pub uppercase: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    /// A box behind the text, as large as the text and its padding.
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    pub box_style: Option<BoxStyle>,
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

/// How a text or an image sits in its field across.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// How a text or an image sits in its field down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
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
    /// One line each, the label on the left, the value on the right.
    Table,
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
    Line,
    Box,
}

/// The keys every field has.
const FRAME_KEYS: [&str; 8] = [
    "kind", "id", "x", "y", "follows", "width", "height", "rotate",
];

/// The keys of how a text looks.
const STYLE_KEYS: [&str; 13] = [
    "font",
    "size",
    "min_size",
    "wrap_size",
    "color",
    "align",
    "valign",
    "line_height",
    "letter_spacing",
    "balance_spacing",
    "uppercase",
    "shadow",
    "box",
];

/// The keys of a box besides its fill.
const BOX_KEYS: [&str; 7] = [
    "border_color",
    "border_width",
    "border_style",
    "radius",
    "skew",
    "padding_x",
    "padding_y",
];

impl FieldKind {
    pub const ALL: [FieldKind; 17] = [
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
        FieldKind::Line,
        FieldKind::Box,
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
            FieldKind::Line => "line",
            FieldKind::Box => "box",
        }
    }

    pub fn parse(text: &str) -> Option<FieldKind> {
        FieldKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }

    /// Whether a field of the kind shows a text.
    pub fn is_text(self) -> bool {
        !self.is_image() && !matches!(self, FieldKind::Line | FieldKind::Box)
    }

    /// Whether a field of the kind shows an image.
    pub fn is_image(self) -> bool {
        matches!(
            self,
            FieldKind::Logo | FieldKind::DriverPhoto | FieldKind::CarImage | FieldKind::Image
        )
    }

    /// The keys a field of the kind may have, `kind` and its place first.
    pub fn keys(self) -> Vec<&'static str> {
        let mut keys = FRAME_KEYS.to_vec();
        match self {
            FieldKind::Text | FieldKind::Signature => keys.push("text"),
            FieldKind::Image => keys.push("file"),
            _ => {}
        }
        if self.is_text() {
            keys.extend(STYLE_KEYS);
        } else if self.is_image() {
            keys.extend(["fit", "align", "valign", "box"]);
        } else {
            keys.push("color");
        }
        match self {
            FieldKind::Place => keys.extend(["scale_by_digits", "suffix", "word"]),
            FieldKind::Signature => keys.extend(["line_color", "line_width"]),
            FieldKind::Values => keys.extend([
                "layout",
                "label_size",
                "label_color",
                "label_font",
                "label_letter_spacing",
                "label_uppercase",
                "label_gap",
                "rule_color",
                "rule_width",
                "divider_width",
                "padding",
                "label_above",
                "cell",
                "cell_gap",
                "icon_size",
                "per_value",
            ]),
            FieldKind::Line => keys.push("thickness"),
            // A box's own padding would pad nothing.
            FieldKind::Box => keys.extend(&BOX_KEYS[..5]),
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
                TextSource::Place(_) => FieldKind::Place,
                TextSource::Name => FieldKind::Name,
                TextSource::Drivers => FieldKind::Drivers,
                TextSource::Car => FieldKind::Car,
                TextSource::Run => FieldKind::Run,
                TextSource::Event => FieldKind::Event,
                TextSource::Location => FieldKind::Location,
                TextSource::Date => FieldKind::Date,
                TextSource::Signature { .. } => FieldKind::Signature,
                TextSource::Values(_) => FieldKind::Values,
            },
            FieldContent::Image { source, .. } => match source {
                ImageSource::Logo => FieldKind::Logo,
                ImageSource::DriverPhoto => FieldKind::DriverPhoto,
                ImageSource::CarImage => FieldKind::CarImage,
                ImageSource::Image(_) => FieldKind::Image,
            },
            FieldContent::Line { .. } => FieldKind::Line,
            FieldContent::Box(_) => FieldKind::Box,
        }
    }
}

/// Written as the manifest holds it: `kind`, the free text or file, the
/// place, then the rest, every default written out.
impl Serialize for Field {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("kind", self.kind().as_str())?;
        if let Some(id) = &self.id {
            map.serialize_entry("id", id)?;
        }
        match &self.content {
            FieldContent::Text {
                source: TextSource::Text(text) | TextSource::Signature { text, .. },
                ..
            } => map.serialize_entry("text", text)?,
            FieldContent::Image {
                source: ImageSource::Image(file),
                ..
            } => map.serialize_entry("file", file)?,
            _ => {}
        }
        map.serialize_entry("x", &self.x)?;
        match &self.y {
            Placement::At(y) => map.serialize_entry("y", y)?,
            Placement::Follows(follows) => map.serialize_entry("follows", follows)?,
        }
        map.serialize_entry("width", &self.width)?;
        map.serialize_entry("height", &self.height)?;
        map.serialize_entry("rotate", &self.rotate)?;
        match &self.content {
            FieldContent::Text { source, style } => {
                map.serialize_entry("font", &style.font)?;
                map.serialize_entry("size", &style.size)?;
                map.serialize_entry("min_size", &style.min_size)?;
                map.serialize_entry("wrap_size", &style.wrap_size)?;
                map.serialize_entry("color", &style.color)?;
                map.serialize_entry("align", &style.align)?;
                map.serialize_entry("valign", &style.valign)?;
                map.serialize_entry("line_height", &style.line_height)?;
                map.serialize_entry("letter_spacing", &style.letter_spacing)?;
                map.serialize_entry("balance_spacing", &style.balance_spacing)?;
                map.serialize_entry("uppercase", &style.uppercase)?;
                if let Some(shadow) = &style.shadow {
                    map.serialize_entry("shadow", shadow)?;
                }
                if let Some(box_style) = &style.box_style {
                    map.serialize_entry("box", box_style)?;
                }
                match source {
                    TextSource::Place(place) => {
                        map.serialize_entry("scale_by_digits", &place.scale_by_digits)?;
                        map.serialize_entry("suffix", &place.suffix)?;
                        if let Some(word) = &place.word {
                            map.serialize_entry("word", word)?;
                        }
                    }
                    TextSource::Signature {
                        line_color,
                        line_width,
                        ..
                    } => {
                        map.serialize_entry("line_color", line_color)?;
                        map.serialize_entry("line_width", line_width)?;
                    }
                    TextSource::Values(values) => {
                        map.serialize_entry("layout", &values.layout)?;
                        map.serialize_entry("label_size", &values.label_size)?;
                        map.serialize_entry("label_color", &values.label_color)?;
                        map.serialize_entry("label_font", &values.label_font)?;
                        map.serialize_entry("label_letter_spacing", &values.label_letter_spacing)?;
                        map.serialize_entry("label_uppercase", &values.label_uppercase)?;
                        map.serialize_entry("label_gap", &values.label_gap)?;
                        map.serialize_entry("rule_color", &values.rule_color)?;
                        map.serialize_entry("rule_width", &values.rule_width)?;
                        map.serialize_entry("divider_width", &values.divider_width)?;
                        map.serialize_entry("padding", &values.padding)?;
                        map.serialize_entry("label_above", &values.label_above)?;
                        if let Some(cell) = &values.cell {
                            map.serialize_entry("cell", cell)?;
                        }
                        map.serialize_entry("cell_gap", &values.cell_gap)?;
                        map.serialize_entry("icon_size", &values.icon_size)?;
                        if !values.per_value.is_empty() {
                            map.serialize_entry("per_value", &values.per_value)?;
                        }
                    }
                    _ => {}
                }
            }
            FieldContent::Image {
                fit,
                align,
                valign,
                frame,
                ..
            } => {
                map.serialize_entry("fit", fit)?;
                map.serialize_entry("align", align)?;
                map.serialize_entry("valign", valign)?;
                if let Some(frame) = frame {
                    map.serialize_entry("box", frame)?;
                }
            }
            FieldContent::Line { color, thickness } => {
                map.serialize_entry("color", color)?;
                map.serialize_entry("thickness", thickness)?;
            }
            FieldContent::Box(style) => {
                map.serialize_entry("color", style.fill.as_deref().unwrap_or(DEFAULT_COLOR))?;
                map.serialize_entry("border_color", &style.border_color)?;
                map.serialize_entry("border_width", &style.border_width)?;
                map.serialize_entry("border_style", &style.border_style)?;
                map.serialize_entry("radius", &style.radius)?;
                map.serialize_entry("skew", &style.skew)?;
            }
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

/// A number at `field` from `min` to `max` with at most `P` decimals.
fn fixed<const P: u32>(
    value: Option<&Value>,
    field: &str,
    min: Fixed<P>,
    max: Fixed<P>,
) -> Result<Fixed<P>, Invalid> {
    let decimals = match P {
        1 => "one decimal".to_owned(),
        n => format!("{n} decimals"),
    };
    let bad = || {
        bad_value(
            field,
            format!("{field} is no number from {min} to {max} with at most {decimals}"),
        )
    };
    let number = value.and_then(Value::as_f64).ok_or_else(bad)?;
    let scaled = number * f64::from(Fixed::<P>::STEPS);
    let rounded = scaled.round();
    if !scaled.is_finite() || (scaled - rounded).abs() > 1e-6 {
        return Err(bad());
    }
    if rounded < f64::from(min.0) || rounded > f64::from(max.0) {
        return Err(bad());
    }
    // Within `min` and `max`, so a whole number that fits.
    Ok(Fixed(rounded as i32))
}

/// `fixed` at `key` of `map`, `default` if it is not given.
fn fixed_or<const P: u32>(
    map: &Map<String, Value>,
    at: &str,
    key: &str,
    range: (Fixed<P>, Fixed<P>),
    default: Fixed<P>,
) -> Result<Fixed<P>, Invalid> {
    match map.get(key) {
        None => Ok(default),
        Some(value) => fixed(Some(value), &join(at, key), range.0, range.1),
    }
}

/// `tenths` at `key` of `map`, `default` if it is not given.
fn tenths_or(
    map: &Map<String, Value>,
    at: &str,
    key: &str,
    max: Tenths,
    default: Tenths,
) -> Result<Tenths, Invalid> {
    match map.get(key) {
        None => Ok(default),
        Some(value) => tenths(Some(value), &join(at, key), Tenths(0), max),
    }
}

/// `true` or `false` at `key`, `false` if it is not given.
fn flag(map: &Map<String, Value>, at: &str, key: &str) -> Result<bool, Invalid> {
    flag_or(map, at, key, false)
}

/// `true` or `false` at `key`, `default` if it is not given.
fn flag_or(map: &Map<String, Value>, at: &str, key: &str, default: bool) -> Result<bool, Invalid> {
    match map.get(key) {
        None => Ok(default),
        Some(value) => value.as_bool().ok_or_else(|| {
            let field = join(at, key);
            bad_value(&field, format!("{field} is neither true nor false"))
        }),
    }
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

/// A colour at `key`, `None` if it is not given.
fn optional_color(
    map: &Map<String, Value>,
    at: &str,
    key: &str,
) -> Result<Option<String>, Invalid> {
    match map.get(key) {
        None => Ok(None),
        Some(_) => color(map, at, key, DEFAULT_COLOR).map(Some),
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

const ALIGNS: [(&str, Align); 3] = [
    ("left", Align::Left),
    ("center", Align::Center),
    ("right", Align::Right),
];

const VALIGNS: [(&str, VAlign); 3] = [
    ("top", VAlign::Top),
    ("middle", VAlign::Middle),
    ("bottom", VAlign::Bottom),
];

/// What a certificate's text may name: [`PLACEHOLDERS`] and [`WORDS`].
pub const VOCABULARY: Vocabulary<'static> = Vocabulary {
    names: &PLACEHOLDERS,
    words: &WORDS,
};

/// What is wrong with the placeholders of a certificate's `text`, as a
/// sentence about `field`; `None` if nothing (see [`crate::placeholders`]).
pub fn placeholder_problem(text: &str, field: &str) -> Option<String> {
    placeholders::problem(text, field, &VOCABULARY)
}

/// A text with placeholders at `key` (1 to [`MAX_TEXT_CHARS`]
/// characters), `default` if it is not given.
fn placeholder_text(
    map: &Map<String, Value>,
    at: &str,
    key: &str,
    default: Option<&str>,
) -> Result<String, Invalid> {
    let field = join(at, key);
    let text = match (map.get(key), default) {
        (None, Some(default)) => return Ok(default.to_owned()),
        (value, _) => value
            .and_then(Value::as_str)
            .filter(|text| (1..=MAX_TEXT_CHARS).contains(&text.chars().count()))
            .ok_or_else(|| {
                bad_value(
                    &field,
                    format!("{field} is no text of 1 to {MAX_TEXT_CHARS} characters"),
                )
            })?,
    };
    match placeholder_problem(text, &field) {
        Some(detail) => Err(invalid(Reason::UnknownPlaceholder, &field, detail)),
        None => Ok(text.to_owned()),
    }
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

/// Letter spacing in em: from -0.5 to 2 em, to a thousandth.
const LETTER_SPACING: (Fixed<3>, Fixed<3>) = (Fixed(-500), Fixed(2000));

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
    let size = fixed(
        map.get("size"),
        &join(at, "size"),
        MIN_TEXT_SIZE,
        MAX_TEXT_SIZE,
    )?;
    let at_most_size = |key: &str, smallest: Size, default: Size| match map.get(key) {
        None => Ok(default),
        Some(value) => {
            let field = join(at, key);
            let value = fixed(Some(value), &field, MIN_TEXT_SIZE, MAX_TEXT_SIZE)?;
            if value > size {
                return Err(bad_value(
                    &field,
                    format!("{field} ({value}) is more than the size ({size})"),
                ));
            }
            if value < smallest {
                return Err(bad_value(
                    &field,
                    format!("{field} ({value}) is less than the smallest size ({smallest})"),
                ));
            }
            Ok(value)
        }
    };
    let min_size = at_most_size("min_size", MIN_TEXT_SIZE, size.half(MIN_TEXT_SIZE))?;
    let wrap_size = at_most_size("wrap_size", min_size, min_size)?;
    let text_color = color(map, at, "color", DEFAULT_COLOR)?;
    Ok(TextStyle {
        font,
        size,
        min_size,
        wrap_size,
        color: text_color.clone(),
        align: choice(map, at, "align", &ALIGNS)?,
        valign: choice(map, at, "valign", &VALIGNS)?,
        line_height: fixed_or(
            map,
            at,
            "line_height",
            (Fixed(50), Fixed(300)),
            DEFAULT_LINE_HEIGHT,
        )?,
        letter_spacing: fixed_or(map, at, "letter_spacing", LETTER_SPACING, Fixed(0))?,
        balance_spacing: flag_or(map, at, "balance_spacing", true)?,
        uppercase: flag(map, at, "uppercase")?,
        shadow: shadow(map, at)?,
        box_style: nested_box(map, at, "box", &text_color)?,
    })
}

/// A box's corners, in mm: from 0 to 150, to a tenth.
const RADIUS_MAX: Tenths = Tenths::whole(150);

/// A slant in degrees: from -45 to 45, to a tenth.
const SKEW: (Fixed<1>, Fixed<1>) = (Fixed(-450), Fixed(450));

/// A box's padding, in mm: from 0 to 20, to a tenth.
const PADDING_MAX: Tenths = Tenths::whole(20);

/// How a box at `at` in `map` looks: its fill at `fill_key` (`fill` if not
/// given), its border (`border` the colour if not given, none but for its
/// width), its corners, slant and padding. The keys are checked by the
/// caller.
fn box_style(
    map: &Map<String, Value>,
    at: &str,
    fill_key: &str,
    fill: Option<&str>,
    border: &str,
) -> Result<BoxStyle, Invalid> {
    Ok(BoxStyle {
        fill: match optional_color(map, at, fill_key)? {
            Some(color) => Some(color),
            None => fill.map(str::to_owned),
        },
        border_color: color(map, at, "border_color", border)?,
        border_width: fixed_or(map, at, "border_width", LINE_WIDTH, Fixed(0))?,
        border_style: choice(
            map,
            at,
            "border_style",
            &[
                ("solid", BorderStyle::Solid),
                ("dashed", BorderStyle::Dashed),
            ],
        )?,
        radius: tenths_or(map, at, "radius", RADIUS_MAX, Tenths(0))?,
        skew: fixed_or(map, at, "skew", SKEW, Fixed(0))?,
        padding_x: tenths_or(map, at, "padding_x", PADDING_MAX, Tenths(0))?,
        padding_y: tenths_or(map, at, "padding_y", PADDING_MAX, Tenths(0))?,
    })
}

/// The box at `key` of `map` (an object of `fill` and [`BOX_KEYS`]), its
/// border `border` if not given; `None` if there is none.
fn nested_box(
    map: &Map<String, Value>,
    at: &str,
    key: &str,
    border: &str,
) -> Result<Option<BoxStyle>, Invalid> {
    let Some(value) = map.get(key) else {
        return Ok(None);
    };
    let at = join(at, key);
    let inner = object(value, &at)?;
    let mut keys = vec!["fill"];
    keys.extend(BOX_KEYS);
    only_keys(inner, &at, &keys)?;
    box_style(inner, &at, "fill", None, border).map(Some)
}

/// A shadow of a text: in mm from -10 to 10 across and down.
const SHADOW_OFFSET: (Fixed<1>, Fixed<1>) = (Fixed(-100), Fixed(100));

/// The text's shadow at `shadow` of `map`, `None` if there is none.
fn shadow(map: &Map<String, Value>, at: &str) -> Result<Option<Shadow>, Invalid> {
    let Some(value) = map.get("shadow") else {
        return Ok(None);
    };
    let at = join(at, "shadow");
    let shadow = object(value, &at)?;
    only_keys(shadow, &at, &["x", "y", "color"])?;
    Ok(Some(Shadow {
        x: fixed_or(shadow, &at, "x", SHADOW_OFFSET, Fixed(0))?,
        y: fixed_or(shadow, &at, "y", SHADOW_OFFSET, Fixed(0))?,
        color: color(shadow, &at, "color", DEFAULT_COLOR)?,
    }))
}

/// How a place field shows its suffix and the word "Place".
fn place_style(
    map: &Map<String, Value>,
    at: &str,
    style: &TextStyle,
) -> Result<PlaceStyle, Invalid> {
    let suffix = match map.get("suffix") {
        None => PlaceSuffix {
            scale: Fixed::whole(1),
            color: style.color.clone(),
            gap: Fixed(0),
        },
        Some(value) => {
            let at = join(at, "suffix");
            let suffix = object(value, &at)?;
            only_keys(suffix, &at, &["scale", "color", "gap"])?;
            PlaceSuffix {
                scale: fixed_or(
                    suffix,
                    &at,
                    "scale",
                    (Fixed(10), Fixed::whole(1)),
                    Fixed::whole(1),
                )?,
                color: color(suffix, &at, "color", &style.color)?,
                gap: fixed_or(suffix, &at, "gap", (Fixed(0), Fixed::whole(2)), Fixed(0))?,
            }
        }
    };
    let word = match map.get("word") {
        None => None,
        Some(value) => {
            let at = join(at, "word");
            let word = object(value, &at)?;
            only_keys(word, &at, &["size", "color", "gap", "letter_spacing"])?;
            Some(PlaceWord {
                size: fixed_or(
                    word,
                    &at,
                    "size",
                    (MIN_TEXT_SIZE, MAX_TEXT_SIZE),
                    style.size,
                )?,
                color: color(word, &at, "color", &style.color)?,
                gap: tenths_or(word, &at, "gap", Tenths::whole(100), Tenths(0))?,
                letter_spacing: fixed_or(word, &at, "letter_spacing", LETTER_SPACING, Fixed(0))?,
            })
        }
    };
    Ok(PlaceStyle {
        scale_by_digits: flag(map, at, "scale_by_digits")?,
        suffix,
        word,
    })
}

/// A line's width in mm: from 0 (none) to 5, to a hundredth.
const LINE_WIDTH: (Fixed<2>, Fixed<2>) = (Fixed(0), Fixed::whole(5));

/// How a values block looks.
fn values_style(
    map: &Map<String, Value>,
    at: &str,
    style: &TextStyle,
    own: &[FontChoice],
) -> Result<ValuesStyle, Invalid> {
    let label_color = color(map, at, "label_color", &style.color)?;
    Ok(ValuesStyle {
        layout: choice(
            map,
            at,
            "layout",
            &[
                ("row", ValuesLayout::Row),
                ("column", ValuesLayout::Column),
                ("table", ValuesLayout::Table),
            ],
        )?,
        label_size: fixed_or(
            map,
            at,
            "label_size",
            (MIN_TEXT_SIZE, MAX_TEXT_SIZE),
            style.size.half(MIN_TEXT_SIZE),
        )?,
        rule_color: color(map, at, "rule_color", &label_color)?,
        label_color,
        label_font: map
            .get("label_font")
            .map(|font| field_font(font, &join(at, "label_font"), own))
            .transpose()?
            .unwrap_or_else(|| style.font.clone()),
        label_letter_spacing: fixed_or(map, at, "label_letter_spacing", LETTER_SPACING, Fixed(0))?,
        label_uppercase: flag(map, at, "label_uppercase")?,
        label_gap: tenths_or(map, at, "label_gap", Tenths::whole(20), DEFAULT_LABEL_GAP)?,
        rule_width: fixed_or(map, at, "rule_width", LINE_WIDTH, Fixed(0))?,
        divider_width: fixed_or(map, at, "divider_width", LINE_WIDTH, Fixed(0))?,
        padding: tenths_or(map, at, "padding", Tenths::whole(20), Tenths(0))?,
        label_above: flag(map, at, "label_above")?,
        cell: nested_box(map, at, "cell", &style.color)?,
        cell_gap: tenths_or(map, at, "cell_gap", PADDING_MAX, Tenths(0))?,
        icon_size: match map.get("icon_size") {
            None => DEFAULT_ICON_SIZE,
            Some(value) => tenths(
                Some(value),
                &join(at, "icon_size"),
                Tenths::whole(1),
                Tenths::whole(50),
            )?,
        },
        per_value: per_value(map, at)?,
    })
}

/// A value's share of the row: from 0.1 to 10, to a hundredth.
const WEIGHT: (Fixed<2>, Fixed<2>) = (Fixed(10), Fixed(1000));

/// How single values differ, at `per_value` of `map`: by the names of
/// [`VALUE_IDS`].
fn per_value(map: &Map<String, Value>, at: &str) -> Result<BTreeMap<String, PerValue>, Invalid> {
    let Some(value) = map.get("per_value") else {
        return Ok(BTreeMap::new());
    };
    let at = join(at, "per_value");
    let values = object(value, &at)?;
    only_keys(values, &at, &VALUE_IDS)?;
    let mut read = BTreeMap::new();
    for (id, entry) in values {
        let at = join(&at, id);
        let entry = object(entry, &at)?;
        only_keys(
            entry,
            &at,
            &[
                "color",
                "label_color",
                "fill",
                "border_color",
                "weight",
                "icon",
            ],
        )?;
        read.insert(
            id.clone(),
            PerValue {
                color: optional_color(entry, &at, "color")?,
                label_color: optional_color(entry, &at, "label_color")?,
                fill: optional_color(entry, &at, "fill")?,
                border_color: optional_color(entry, &at, "border_color")?,
                weight: fixed_or(entry, &at, "weight", WEIGHT, Fixed::whole(1))?,
                icon: entry
                    .get("icon")
                    .map(|icon| file_path(icon, &join(&at, "icon"), false))
                    .transpose()?,
            },
        );
    }
    Ok(read)
}

/// Where a field's top is: its `y`, or below the field it follows (an id
/// checked against the earlier fields later).
fn placement(map: &Map<String, Value>, at: &str, page: Page) -> Result<Placement, Invalid> {
    let y_field = join(at, "y");
    let Some(follows) = map.get("follows") else {
        return Ok(Placement::At(tenths(
            map.get("y"),
            &y_field,
            Tenths(0),
            Tenths(page.height().0 - MIN_FIELD_EDGE.0),
        )?));
    };
    if map.contains_key("y") {
        return Err(bad_value(
            &y_field,
            format!("{y_field} is not for a field that follows another: it has its follows"),
        ));
    }
    let at = join(at, "follows");
    let follows = object(follows, &at)?;
    only_keys(follows, &at, &["field", "gap"])?;
    let field = match follows.get("field") {
        None => None,
        Some(value) => Some(
            value
                .as_str()
                .filter(|id| is_valid_id(id))
                .ok_or_else(|| {
                    let field = join(&at, "field");
                    invalid(
                        Reason::BadId,
                        &field,
                        format!("{field} is no id: 1 to 40 of a-z, 0-9 and -, not first"),
                    )
                })?
                .to_owned(),
        ),
    };
    let height = i32::try_from(page.height().0).unwrap_or(i32::MAX);
    Ok(Placement::Follows(Follows {
        field,
        gap: fixed_or(
            follows,
            &at,
            "gap",
            (Fixed(-height), Fixed(height)),
            Fixed(0),
        )?,
    }))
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
    let id = match map.get("id") {
        None => None,
        Some(value) => Some(
            value
                .as_str()
                .filter(|id| is_valid_id(id))
                .ok_or_else(|| {
                    let field = join(at, "id");
                    invalid(
                        Reason::BadId,
                        &field,
                        format!("{field} is no id: 1 to 40 of a-z, 0-9 and -, not first"),
                    )
                })?
                .to_owned(),
        ),
    };
    let (page_width, page_height) = (page.width(), page.height());
    let x = tenths(
        map.get("x"),
        &join(at, "x"),
        Tenths(0),
        Tenths(page_width.0 - MIN_FIELD_EDGE.0),
    )?;
    let y = placement(map, at, page)?;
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
    let rotate = fixed_or(map, at, "rotate", (Fixed(-1800), Fixed(1800)), Fixed(0))?;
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
    if let Placement::At(y) = y
        && y.0 + height.0 > page_height.0
    {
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
            Some(placeholder_text(map, at, "text", None)?)
        } else {
            None
        };
        let style = text_style(map, at, own)?;
        let source = match kind {
            FieldKind::Text => TextSource::Text(free_text.unwrap_or_default()),
            FieldKind::Place => TextSource::Place(place_style(map, at, &style)?),
            FieldKind::Name => TextSource::Name,
            FieldKind::Drivers => TextSource::Drivers,
            FieldKind::Car => TextSource::Car,
            FieldKind::Run => TextSource::Run,
            FieldKind::Event => TextSource::Event,
            FieldKind::Location => TextSource::Location,
            FieldKind::Date => TextSource::Date,
            FieldKind::Signature => TextSource::Signature {
                text: placeholder_text(map, at, "text", Some("{signature}"))?,
                line_color: color(map, at, "line_color", &style.color)?,
                line_width: fixed_or(map, at, "line_width", LINE_WIDTH, DEFAULT_LINE_WIDTH)?,
            },
            FieldKind::Values => TextSource::Values(Box::new(values_style(map, at, &style, own)?)),
            FieldKind::Logo
            | FieldKind::DriverPhoto
            | FieldKind::CarImage
            | FieldKind::Image
            | FieldKind::Line
            | FieldKind::Box => unreachable!("no text's kind"),
        };
        FieldContent::Text { source, style }
    } else if kind.is_image() {
        let source = match kind {
            FieldKind::Logo => ImageSource::Logo,
            FieldKind::DriverPhoto => ImageSource::DriverPhoto,
            FieldKind::CarImage => ImageSource::CarImage,
            _ => ImageSource::Image(file_path(
                map.get("file").unwrap_or(&Value::Null),
                &join(at, "file"),
                false,
            )?),
        };
        let fit = choice(
            map,
            at,
            "fit",
            &[("contain", ImageFit::Contain), ("cover", ImageFit::Cover)],
        )?;
        FieldContent::Image {
            source,
            fit,
            align: choice(map, at, "align", &ALIGNS)?,
            valign: choice(map, at, "valign", &VALIGNS)?,
            frame: nested_box(map, at, "box", DEFAULT_COLOR)?,
        }
    } else if kind == FieldKind::Line {
        FieldContent::Line {
            color: color(map, at, "color", DEFAULT_COLOR)?,
            thickness: fixed_or(
                map,
                at,
                "thickness",
                (Fixed(5), Fixed::whole(10)),
                DEFAULT_LINE_WIDTH,
            )?,
        }
    } else {
        FieldContent::Box(box_style(
            map,
            at,
            "color",
            Some(DEFAULT_COLOR),
            DEFAULT_COLOR,
        )?)
    };
    Ok(Field {
        id,
        x,
        y,
        width,
        height,
        rotate,
        content,
    })
}

/// Checks the ids of `fields` and whom they follow, and that a following
/// field stays on the page while every field shows something.
fn check_order(fields: &[Field], at: &str, page: Page) -> Result<(), Invalid> {
    // The top and bottom of each field in tenths, every field showing.
    let mut spans: Vec<(i64, i64)> = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        let here = format!("{at}[{index}]");
        if let Some(id) = &field.id
            && fields[..index]
                .iter()
                .any(|other| other.id.as_ref() == Some(id))
        {
            let field = join(&here, "id");
            return Err(bad_value(
                &field,
                format!("{field} {id:?} is the id of an earlier field too"),
            ));
        }
        let top = match &field.y {
            Placement::At(y) => i64::from(y.0),
            Placement::Follows(follows) => {
                let followed = match &follows.field {
                    None => index.checked_sub(1).ok_or_else(|| {
                        let field = join(&here, "follows");
                        bad_value(
                            &field,
                            format!("{field}: the first field has none before it to follow"),
                        )
                    })?,
                    Some(id) => fields[..index]
                        .iter()
                        .position(|other| other.id.as_ref() == Some(id))
                        .ok_or_else(|| {
                            let field = format!("{here}.follows.field");
                            bad_value(
                                &field,
                                format!("{field} {id:?} is the id of no field before this one"),
                            )
                        })?,
                };
                spans[followed].1 + i64::from(follows.gap.0)
            }
        };
        let bottom = top + i64::from(field.height.0);
        if matches!(field.y, Placement::Follows(_))
            && (top < 0 || bottom > i64::from(page.height().0))
        {
            let field = format!("{here}.follows.gap");
            return Err(bad_value(
                &field,
                format!(
                    "{field} puts the field at {} mm, so it reaches past the {} page",
                    Fixed::<1>(i32::try_from(top).unwrap_or(i32::MAX)),
                    page.as_str()
                ),
            ));
        }
        spans.push((top, bottom));
    }
    Ok(())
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
        let fields: Vec<Field> = list
            .iter()
            .enumerate()
            .map(|(index, entry)| field(entry, &format!("{fields_field}[{index}]"), page, &fonts))
            .collect::<Result<_, _>>()?;
        check_order(&fields, &fields_field, page)?;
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
            match &field.content {
                FieldContent::Image {
                    source: ImageSource::Image(file),
                    ..
                } => uses.push(image(format!("{AT}.fields[{index}].file"), file)),
                FieldContent::Text {
                    source: TextSource::Values(values),
                    ..
                } => {
                    for (id, look) in &values.per_value {
                        if let Some(icon) = &look.icon {
                            uses.push(image(
                                format!("{AT}.fields[{index}].per_value.{id}.icon"),
                                icon,
                            ));
                        }
                    }
                }
                _ => {}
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
                sizes: [i32; 2],
                color: &str,
                align: Align| {
        Field {
            id: None,
            x: Tenths::whole(frame[0]),
            y: Placement::At(Tenths::whole(frame[1])),
            width: Tenths::whole(frame[2]),
            height: Tenths::whole(frame[3]),
            rotate: Fixed(0),
            content: FieldContent::Text {
                source,
                style: TextStyle {
                    font: FieldFont {
                        family: font.0.to_owned(),
                        weight: font.1,
                        style: FontStyle::Normal,
                    },
                    size: Fixed::whole(sizes[0]),
                    min_size: Fixed::whole(sizes[1]),
                    wrap_size: Fixed::whole(sizes[1]),
                    color: color.to_owned(),
                    align,
                    valign: VAlign::Middle,
                    line_height: DEFAULT_LINE_HEIGHT,
                    letter_spacing: Fixed(0),
                    balance_spacing: true,
                    uppercase: false,
                    shadow: None,
                    box_style: None,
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
                id: None,
                x: Tenths::whole(80),
                y: Placement::At(Tenths::whole(15)),
                width: Tenths::whole(50),
                height: Tenths::whole(25),
                rotate: Fixed(0),
                content: FieldContent::Image {
                    source: ImageSource::Logo,
                    fit: ImageFit::Contain,
                    align: Align::Center,
                    valign: VAlign::Middle,
                    frame: None,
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
                TextSource::Place(PlaceStyle {
                    scale_by_digits: false,
                    suffix: PlaceSuffix {
                        scale: Fixed::whole(1),
                        color: dark.to_owned(),
                        gap: Fixed(0),
                    },
                    word: None,
                }),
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
                TextSource::Values(Box::new(ValuesStyle {
                    layout: ValuesLayout::Row,
                    label_size: Fixed::whole(9),
                    label_color: grey.to_owned(),
                    label_font: FieldFont {
                        family: DEFAULT_FAMILY.to_owned(),
                        weight: 600,
                        style: FontStyle::Normal,
                    },
                    label_letter_spacing: Fixed(0),
                    label_uppercase: false,
                    label_gap: DEFAULT_LABEL_GAP,
                    rule_color: grey.to_owned(),
                    rule_width: Fixed(0),
                    divider_width: Fixed(0),
                    padding: Tenths(0),
                    label_above: false,
                    cell: None,
                    cell_gap: Tenths(0),
                    icon_size: DEFAULT_ICON_SIZE,
                    per_value: BTreeMap::new(),
                })),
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
                    text: "{signature}".to_owned(),
                    line_color: dark.to_owned(),
                    line_width: DEFAULT_LINE_WIDTH,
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
        kinds.dedup();
        let mut all: Vec<&str> = FieldKind::ALL.iter().map(|k| k.as_str()).collect();
        all.sort_unstable();
        assert_eq!(kinds, all);

        let title = &design.fields[0];
        assert_eq!(
            (title.x, &title.y, title.width, title.height),
            (
                Tenths(200),
                &Placement::At(Tenths(180)),
                Tenths(2570),
                Tenths(240)
            )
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
                    size: Fixed(4400),
                    min_size: Fixed(2800),
                    wrap_size: Fixed(2800),
                    color: "#1f2937".into(),
                    align: Align::Center,
                    valign: VAlign::Middle,
                    line_height: DEFAULT_LINE_HEIGHT,
                    letter_spacing: Fixed(0),
                    balance_spacing: true,
                    uppercase: false,
                    shadow: Some(Shadow {
                        x: Fixed(6),
                        y: Fixed(6),
                        color: "#e3d3a5".into(),
                    }),
                    box_style: None,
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
            source: TextSource::Values(style),
            ..
        } = &values.content
        else {
            panic!("values")
        };
        assert_eq!(
            (style.layout, style.label_size, style.label_color.as_str()),
            (ValuesLayout::Row, Fixed(900), "#6b7280")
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
                align: Align::Center,
                valign: VAlign::Middle,
                frame: None,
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
                size: Fixed(3200),
                min_size: Fixed(1600),
                wrap_size: Fixed(1600),
                color: "#000000".into(),
                align: Align::Center,
                valign: VAlign::Middle,
                line_height: Fixed(115),
                letter_spacing: Fixed(0),
                balance_spacing: true,
                uppercase: false,
                shadow: None,
                box_style: None,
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
            _ => panic!("a text"),
        };
        assert_eq!(min_size(json!(12.3)), Fixed(610));
        assert_eq!(min_size(json!(6)), Fixed(400));
        assert_eq!(
            field(json!({"kind": "signature", "size": 10, "color": "#123456"})),
            FieldContent::Text {
                source: TextSource::Signature {
                    text: "{signature}".into(),
                    line_color: "#123456".into(),
                    line_width: Fixed(30),
                },
                style: TextStyle {
                    font: FieldFont::default(),
                    size: Fixed(1000),
                    min_size: Fixed(500),
                    wrap_size: Fixed(500),
                    color: "#123456".into(),
                    align: Align::Center,
                    valign: VAlign::Middle,
                    line_height: Fixed(115),
                    letter_spacing: Fixed(0),
                    balance_spacing: true,
                    uppercase: false,
                    shadow: None,
                    box_style: None,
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
            TextSource::Values(Box::new(ValuesStyle {
                layout: ValuesLayout::Row,
                label_size: Fixed(800),
                label_color: "#abcdef".into(),
                label_font: FieldFont::default(),
                label_letter_spacing: Fixed(0),
                label_uppercase: false,
                label_gap: Tenths(5),
                rule_color: "#abcdef".into(),
                rule_width: Fixed(0),
                divider_width: Fixed(0),
                padding: Tenths(0),
                label_above: false,
                cell: None,
                cell_gap: Tenths(0),
                icon_size: DEFAULT_ICON_SIZE,
                per_value: BTreeMap::new(),
            }))
        );
        assert_eq!(
            field(json!({"kind": "driver_photo"})),
            FieldContent::Image {
                source: ImageSource::DriverPhoto,
                fit: ImageFit::Contain,
                align: Align::Center,
                valign: VAlign::Middle,
                frame: None,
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
                set("/fields/1/rotate", json!(190)),
                Reason::BadValue,
                format!("{field}[1].rotate"),
            ),
            (
                set("/fields/1/rotate", json!(0.25)),
                Reason::BadValue,
                format!("{field}[1].rotate"),
            ),
            (
                set("/fields/1/shadow", json!({"x": 11})),
                Reason::BadValue,
                format!("{field}[1].shadow.x"),
            ),
            (
                set("/fields/1/shadow", json!({"color": "brown"})),
                Reason::BadColor,
                format!("{field}[1].shadow.color"),
            ),
            (
                set("/fields/1/shadow", json!({"blur": 1})),
                Reason::UnknownValue,
                format!("{field}[1].shadow.blur"),
            ),
            (
                set("/fields/1/box", json!({"border_style": "dotted"})),
                Reason::BadValue,
                format!("{field}[1].box.border_style"),
            ),
            (
                set("/fields/1/box", json!({"skew": 46})),
                Reason::BadValue,
                format!("{field}[1].box.skew"),
            ),
            (
                set("/fields/1/box", json!({"padding_x": 21})),
                Reason::BadValue,
                format!("{field}[1].box.padding_x"),
            ),
            (
                set("/fields/1/box", json!({"radius": -1})),
                Reason::BadValue,
                format!("{field}[1].box.radius"),
            ),
            (
                set("/fields/1/box", json!({"fill": "blue"})),
                Reason::BadColor,
                format!("{field}[1].box.fill"),
            ),
            (
                set("/fields/1/box", json!({"color": "#ffffff"})),
                Reason::UnknownValue,
                format!("{field}[1].box.color"),
            ),
            (
                set("/fields/2/box", json!({"border_width": 6})),
                Reason::BadValue,
                format!("{field}[2].box.border_width"),
            ),
            (
                set("/fields/15/box", json!({})),
                Reason::UnknownValue,
                format!("{field}[15].box"),
            ),
            (
                set("/fields/16/padding_x", json!(2)),
                Reason::UnknownValue,
                format!("{field}[16].padding_x"),
            ),
            (
                set("/fields/16/border_style", json!("wavy")),
                Reason::BadValue,
                format!("{field}[16].border_style"),
            ),
            (
                set("/fields/8/cell", json!({"radius": 151})),
                Reason::BadValue,
                format!("{field}[8].cell.radius"),
            ),
            (
                set("/fields/8/cell_gap", json!(25)),
                Reason::BadValue,
                format!("{field}[8].cell_gap"),
            ),
            (
                set("/fields/8/icon_size", json!(0.5)),
                Reason::BadValue,
                format!("{field}[8].icon_size"),
            ),
            (
                set("/fields/8/label_above", json!("yes")),
                Reason::BadValue,
                format!("{field}[8].label_above"),
            ),
            (
                set("/fields/8/per_value", json!({"speed": {}})),
                Reason::UnknownValue,
                format!("{field}[8].per_value.speed"),
            ),
            (
                set("/fields/8/per_value", json!({"best": {"weight": 0}})),
                Reason::BadValue,
                format!("{field}[8].per_value.best.weight"),
            ),
            (
                set("/fields/8/per_value", json!({"best": {"fill": "gold"}})),
                Reason::BadColor,
                format!("{field}[8].per_value.best.fill"),
            ),
            (
                set("/fields/8/per_value", json!({"best": {"size": 3}})),
                Reason::UnknownValue,
                format!("{field}[8].per_value.best.size"),
            ),
            (
                set(
                    "/fields/8/per_value",
                    json!({"best": {"icon": "fonts/bolt.woff2"}}),
                ),
                Reason::WrongFileKind,
                format!("{field}[8].per_value.best.icon"),
            ),
            (
                set("/fields/8/per_value", json!([])),
                Reason::BadValue,
                format!("{field}[8].per_value"),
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
                set("/fields/1/size", json!(400.1)),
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
            (
                set("/fields/14/line_width", json!(5.01)),
                Reason::BadValue,
                format!("{field}[14].line_width"),
            ),
            (
                set("/fields/14/text", json!("{sig}")),
                Reason::UnknownPlaceholder,
                format!("{field}[14].text"),
            ),
            (
                set("/fields/0/text", json!("{t:titel}")),
                Reason::UnknownPlaceholder,
                format!("{field}[0].text"),
            ),
            (
                set("/fields/1/size", json!(12.345)),
                Reason::BadValue,
                format!("{field}[1].size"),
            ),
            (
                set("/fields/1/wrap_size", json!(12.1)),
                Reason::BadValue,
                format!("{field}[1].wrap_size"),
            ),
            (
                set("/fields/1/wrap_size", json!(5)),
                Reason::BadValue,
                format!("{field}[1].wrap_size"),
            ),
            (
                set("/fields/1/valign", json!("baseline")),
                Reason::BadValue,
                format!("{field}[1].valign"),
            ),
            (
                set("/fields/1/line_height", json!(3.01)),
                Reason::BadValue,
                format!("{field}[1].line_height"),
            ),
            (
                set("/fields/1/letter_spacing", json!(0.0005)),
                Reason::BadValue,
                format!("{field}[1].letter_spacing"),
            ),
            (
                set("/fields/1/balance_spacing", json!(1)),
                Reason::BadValue,
                format!("{field}[1].balance_spacing"),
            ),
            (
                set("/fields/1/uppercase", json!("yes")),
                Reason::BadValue,
                format!("{field}[1].uppercase"),
            ),
            (
                set("/fields/1/scale_by_digits", json!(true)),
                Reason::UnknownValue,
                format!("{field}[1].scale_by_digits"),
            ),
            (
                set("/fields/3/suffix", json!({"scale": 0.05})),
                Reason::BadValue,
                format!("{field}[3].suffix.scale"),
            ),
            (
                set("/fields/3/word", json!({"size": 10, "bold": true})),
                Reason::UnknownValue,
                format!("{field}[3].word.bold"),
            ),
            (
                set("/fields/8/rule_width", json!(-1)),
                Reason::BadValue,
                format!("{field}[8].rule_width"),
            ),
            (
                set("/fields/8/label_font", json!({"family": "Arial"})),
                Reason::UnknownFamily,
                format!("{field}[8].label_font.family"),
            ),
            (
                set("/fields/2/valign", json!("center")),
                Reason::BadValue,
                format!("{field}[2].valign"),
            ),
            (
                set("/fields/15/thickness", json!(0)),
                Reason::BadValue,
                format!("{field}[15].thickness"),
            ),
            (
                set("/fields/16/size", json!(10)),
                Reason::UnknownValue,
                format!("{field}[16].size"),
            ),
            (
                set("/fields/16/color", json!("gold")),
                Reason::BadColor,
                format!("{field}[16].color"),
            ),
            (
                set("/fields/18/follows", json!({"field": "nobody"})),
                Reason::BadValue,
                format!("{field}[18].follows.field"),
            ),
            (
                set("/fields/18/follows/gap", json!(0.25)),
                Reason::BadValue,
                format!("{field}[18].follows.gap"),
            ),
            (
                set("/fields/18/follows/gap", json!(200)),
                Reason::BadValue,
                format!("{field}[18].follows.gap"),
            ),
            (
                set("/fields/17/follows", json!({"gap": 2})),
                Reason::BadValue,
                format!("{field}[17].y"),
            ),
            (
                set("/fields/18/y", json!(190)),
                Reason::BadValue,
                format!("{field}[18].y"),
            ),
            (
                set("/fields/17/id", json!("Crew")),
                Reason::BadId,
                format!("{field}[17].id"),
            ),
            (
                set("/fields/18/follows/after", json!(1)),
                Reason::UnknownValue,
                format!("{field}[18].follows.after"),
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
                    "certificate.fields[8].per_value.best.icon".into(),
                    "images/bolt.svg".into(),
                    false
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
                "size": 44, "min_size": 28, "wrap_size": 28, "color": "#1f2937",
                "align": "center", "valign": "middle", "line_height": 1.15,
                "letter_spacing": 0, "balance_spacing": true, "uppercase": false,
                "rotate": 0, "shadow": {"x": 0.6, "y": 0.6, "color": "#e3d3a5"}
            })
        );
        assert_eq!(written["fields"][13]["file"], json!("images/sponsor.png"));
        assert_eq!(written["fields"][13]["fit"], json!("contain"));
        assert_eq!(written["fields"][14]["line_color"], json!("#1f2937"));
        assert_eq!(written["fields"][14]["text"], json!("{signature}"));
        assert_eq!(written["fields"][15]["thickness"], json!(0.35));
        assert_eq!(written["fields"][17]["id"], json!("crew"));
        assert_eq!(written["fields"][17]["letter_spacing"], json!(0.05));
        assert_eq!(
            written["fields"][18]["follows"],
            json!({"field": "crew", "gap": 0.5})
        );
        assert_eq!(written["fields"][18].get("y"), None);
    }

    #[test]
    fn a_field_follows_an_earlier_one() {
        let design = CertificateFile::from_value(&certificate_of(EXAMPLE)).unwrap();
        assert_eq!(design.fields[17].id.as_deref(), Some("crew"));
        assert_eq!(
            design.fields[18].y,
            Placement::Follows(Follows {
                field: Some("crew".into()),
                gap: Fixed(5),
            })
        );
        let read = |fields: Value| {
            CertificateFile::from_value(&json!({"page": "portrait", "fields": fields}))
        };
        let at = |y: Value| json!({"kind": "box", "x": 0, "y": y, "width": 10, "height": 10});
        let after = |follows: Value| json!({"kind": "box", "x": 0, "follows": follows, "width": 10, "height": 10});
        // Without a field named, the one before; a gap below zero overlaps.
        let design = read(json!([at(json!(5)), after(json!({"gap": -3}))])).unwrap();
        assert_eq!(
            design.fields[1].y,
            Placement::Follows(Follows {
                field: None,
                gap: Fixed(-30),
            })
        );
        assert_eq!(
            read(json!([after(json!({}))]))
                .unwrap_err()
                .field
                .as_deref(),
            Some("certificate.fields[0].follows")
        );
        // Only an earlier field, by an id it has.
        let named = |id: &str| {
            let mut field = at(json!(5));
            field["id"] = json!(id);
            field
        };
        let refused = |fields: Value| {
            let error = read(fields).unwrap_err();
            (error.reason, error.field.unwrap_or_default())
        };
        assert_eq!(
            refused(json!([after(json!({"field": "top"})), named("top")])),
            (
                Reason::BadValue,
                "certificate.fields[0].follows.field".into()
            )
        );
        assert_eq!(
            refused(json!([named("top"), named("top")])),
            (Reason::BadValue, "certificate.fields[1].id".into())
        );
        assert_eq!(
            refused(json!([named("Top")])),
            (Reason::BadId, "certificate.fields[0].id".into())
        );
        // Every field showing, it must stay on the page.
        let mut chain = vec![at(json!(250))];
        chain.extend((0..3).map(|_| after(json!({"gap": 5}))));
        assert_eq!(
            refused(json!(chain)),
            (Reason::BadValue, "certificate.fields[3].follows.gap".into())
        );
        let mut both = after(json!({}));
        both["y"] = json!(3);
        assert_eq!(
            refused(json!([at(json!(5)), both])),
            (Reason::BadValue, "certificate.fields[1].y".into())
        );
    }

    /// The field `{"x": 10, "y": 10, "width": 50, "height": 20}` with
    /// `extra`, read alone on a portrait page.
    fn one_field(extra: Value) -> Result<Field, Invalid> {
        let mut field = json!({"x": 10, "y": 10, "width": 50, "height": 20});
        field
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        CertificateFile::from_value(&json!({"page": "portrait", "fields": [field]}))
            .map(|design| design.fields[0].clone())
    }

    #[test]
    fn a_field_turns_and_a_text_has_a_shadow_and_a_box() {
        assert_eq!(
            one_field(json!({"kind": "box", "rotate": -12.5}))
                .unwrap()
                .rotate,
            Fixed(-125)
        );
        assert_eq!(one_field(json!({"kind": "logo"})).unwrap().rotate, Fixed(0));
        let style = |extra: Value| match one_field(extra).unwrap().content {
            FieldContent::Text { style, .. } => style,
            other => panic!("no text: {other:?}"),
        };
        let name = style(json!({
            "kind": "name", "size": 20, "color": "#112233",
            "shadow": {"x": 0.7, "y": -1.2},
            "box": {"fill": "#eef5ff", "border_width": 0.5, "radius": 10, "padding_x": 6, "padding_y": 1.6}
        }));
        assert_eq!(
            name.shadow,
            Some(Shadow {
                x: Fixed(7),
                y: Fixed(-12),
                color: "#000000".into(),
            })
        );
        // The border in the text's colour if not given.
        assert_eq!(
            name.box_style,
            Some(BoxStyle {
                fill: Some("#eef5ff".into()),
                border_color: "#112233".into(),
                border_width: Fixed(50),
                border_style: BorderStyle::Solid,
                radius: Tenths(100),
                skew: Fixed(0),
                padding_x: Tenths(60),
                padding_y: Tenths(16),
            })
        );
        let plain = style(json!({"kind": "values", "size": 10}));
        assert_eq!((plain.shadow, plain.box_style), (None, None));
        // Without a fill, only the border; an image's border black.
        let FieldContent::Image { frame, .. } = one_field(json!({
            "kind": "driver_photo",
            "box": {"border_width": 0.6, "border_style": "dashed", "skew": 5.5}
        }))
        .unwrap()
        .content
        else {
            panic!("an image")
        };
        assert_eq!(
            frame,
            Some(BoxStyle {
                fill: None,
                border_color: "#000000".into(),
                border_width: Fixed(60),
                border_style: BorderStyle::Dashed,
                radius: Tenths(0),
                skew: Fixed(55),
                padding_x: Tenths(0),
                padding_y: Tenths(0),
            })
        );
        // A box field fills with `color`, black if not given.
        assert_eq!(
            one_field(json!({
                "kind": "box", "color": "#fff8ec", "border_color": "#f7931e",
                "border_width": 0.8, "border_style": "dashed", "radius": 7, "skew": -12
            }))
            .unwrap()
            .content,
            FieldContent::Box(BoxStyle {
                fill: Some("#fff8ec".into()),
                border_color: "#f7931e".into(),
                border_width: Fixed(80),
                border_style: BorderStyle::Dashed,
                radius: Tenths(70),
                skew: Fixed(-120),
                padding_x: Tenths(0),
                padding_y: Tenths(0),
            })
        );
        let FieldContent::Box(black) = one_field(json!({"kind": "box"})).unwrap().content else {
            panic!("a box")
        };
        assert_eq!(
            (black.fill.as_deref(), black.border_width),
            (Some("#000000"), Fixed(0))
        );
        // Written out and read back the same.
        for extra in [
            json!({"kind": "box", "rotate": 5, "border_width": 0.8, "radius": 7}),
            json!({"kind": "event", "size": 12, "box": {"skew": -14}, "shadow": {"x": 1}}),
            json!({"kind": "logo", "box": {"fill": "#ffffff", "padding_x": 2.5}}),
        ] {
            let field = one_field(extra).unwrap();
            let design = CertificateFile {
                page: Page::Portrait,
                paper: DEFAULT_PAPER.into(),
                background: None,
                logo: None,
                fonts: Vec::new(),
                fields: vec![field],
            };
            let written = serde_json::to_value(&design).unwrap();
            assert_eq!(CertificateFile::from_value(&written).unwrap(), design);
        }
    }

    #[test]
    fn the_values_have_cells_and_a_look_per_value() {
        let values = |extra: Value| match one_field(extra).unwrap().content {
            FieldContent::Text {
                source: TextSource::Values(values),
                ..
            } => *values,
            other => panic!("no values: {other:?}"),
        };
        let plain = values(json!({"kind": "values", "size": 16}));
        assert_eq!(
            (
                plain.label_above,
                &plain.cell,
                plain.cell_gap,
                plain.icon_size,
                plain.per_value.len()
            ),
            (false, &None, Tenths(0), Tenths(80), 0)
        );
        let look = values(json!({
            "kind": "values", "size": 16, "color": "#22305a",
            "label_above": true,
            "cell": {"fill": "#ffffff", "border_width": 0.6, "radius": 6, "padding_x": 1, "padding_y": 2.5},
            "cell_gap": 4, "icon_size": 8.5,
            "per_value": {
                "best": {"fill": "#fff4e0", "border_color": "#f39c12", "label_color": "#6a3fb0", "weight": 1.2, "icon": "images/bolt.svg"},
                "laps": {"color": "#000000"}
            }
        }));
        assert!(look.label_above);
        assert_eq!(
            look.cell,
            Some(BoxStyle {
                fill: Some("#ffffff".into()),
                border_color: "#22305a".into(),
                border_width: Fixed(60),
                border_style: BorderStyle::Solid,
                radius: Tenths(60),
                skew: Fixed(0),
                padding_x: Tenths(10),
                padding_y: Tenths(25),
            })
        );
        assert_eq!((look.cell_gap, look.icon_size), (Tenths(40), Tenths(85)));
        assert_eq!(
            look.per_value["best"],
            PerValue {
                color: None,
                label_color: Some("#6a3fb0".into()),
                fill: Some("#fff4e0".into()),
                border_color: Some("#f39c12".into()),
                weight: Fixed(120),
                icon: Some("images/bolt.svg".into()),
            }
        );
        assert_eq!(
            look.per_value["laps"],
            PerValue {
                color: Some("#000000".into()),
                label_color: None,
                fill: None,
                border_color: None,
                weight: Fixed(100),
                icon: None,
            }
        );
        // The icons are files of the package.
        let mut field = json!({
            "kind": "values", "x": 10, "y": 10, "width": 50, "height": 20, "size": 16,
            "per_value": {"time": {"icon": "images/watch.svg"}, "best": {"icon": "images/bolt.svg"}}
        });
        let design =
            CertificateFile::from_value(&json!({"page": "portrait", "fields": [field.clone()]}))
                .unwrap();
        let files: Vec<(String, String)> = design
            .files()
            .into_iter()
            .map(|used| (used.field, used.path))
            .collect();
        assert_eq!(
            files,
            vec![
                (
                    "certificate.fields[0].per_value.best.icon".into(),
                    "images/bolt.svg".into()
                ),
                (
                    "certificate.fields[0].per_value.time.icon".into(),
                    "images/watch.svg".into()
                ),
            ]
        );
        let written = serde_json::to_value(&design).unwrap();
        assert_eq!(CertificateFile::from_value(&written).unwrap(), design);
        field["per_value"] = json!({"best": {"icon": "../bolt.svg"}});
        assert_eq!(
            CertificateFile::from_value(&json!({"page": "portrait", "fields": [field]}))
                .unwrap_err()
                .field
                .as_deref(),
            Some("certificate.fields[0].per_value.best.icon")
        );
    }

    /// The UI fills in and checks the same placeholders
    /// (`ui/src/lib/certificateDesign/vocabulary.ts`).
    #[test]
    fn the_ui_knows_the_same_placeholders_and_words() {
        let source = include_str!("../../../ui/src/lib/certificateDesign/vocabulary.ts");
        let block = |start: &str| -> Vec<(String, String)> {
            let (_, rest) = source.split_once(start).unwrap();
            let (block, _) = rest.split_once("} as const").unwrap();
            block
                .lines()
                .map(str::trim)
                .filter(|line| !line.starts_with("/") && !line.starts_with('*'))
                .filter_map(|line| line.split_once(": "))
                .map(|(key, value)| (key.to_owned(), value.trim_end_matches(',').to_owned()))
                .collect()
        };
        let names: Vec<(String, Vec<String>)> = block("CERTIFICATE_PLACEHOLDERS = {")
            .into_iter()
            .map(|(name, formats)| {
                let formats = formats
                    .trim_matches(['[', ']'])
                    .split(',')
                    .map(|format| format.trim().trim_matches('\'').to_owned())
                    .filter(|format| !format.is_empty())
                    .collect();
                (name, formats)
            })
            .collect();
        let ours: Vec<(String, Vec<String>)> = PLACEHOLDERS
            .iter()
            .map(|(name, formats)| {
                (
                    (*name).to_owned(),
                    formats.iter().map(|format| (*format).to_owned()).collect(),
                )
            })
            .collect();
        assert_eq!(names, ours);
        let words: Vec<String> = block("CERTIFICATE_WORDS = {")
            .into_iter()
            .map(|(word, _)| word)
            .collect();
        assert_eq!(words, WORDS.map(str::to_owned));
        let (_, values) = source.split_once("CERTIFICATE_VALUES = [").unwrap();
        let (values, _) = values.split_once("] as const").unwrap();
        let values: Vec<&str> = values
            .split(',')
            .map(|id| id.trim().trim_matches('\''))
            .filter(|id| !id.is_empty())
            .collect();
        assert_eq!(values, VALUE_IDS);
    }

    #[test]
    fn placeholders_are_known_names_and_words() {
        for text in [
            "Hello",
            "{name}",
            "{t:awarded_to}\n{drivers}\n{drivers|comma}",
            "{{braces}} and {location_date}",
            "{place|number} {location_date|dot}",
            "{event_run}\n{event_run|slash}\n{event_run|dash}",
        ] {
            assert_eq!(placeholder_problem(text, "f"), None, "{text}");
        }
        for text in [
            "{nam}",
            "{t:hello}",
            "{t}",
            "{name|comma}",
            "{drivers|}",
            "{drivers|semicolon}",
            "{event_run|comma}",
            "{place|ordinal}",
            "{name",
            "name}",
            "{}",
        ] {
            assert!(placeholder_problem(text, "f").is_some(), "{text}");
        }
        let problem = placeholder_problem("Hi {nmae}", "certificate.fields[0].text").unwrap();
        assert!(problem.contains("{nmae}"), "{problem}");
        assert!(problem.contains("{name}"), "{problem}");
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
