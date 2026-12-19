//! A theme, a part of an extension package (an entry of the manifest's
//! `themes`, [`ThemeFile`]), and the rules its values follow.
//!
//! A theme sets public design values, each per colour scheme: colours in
//! `light` and `dark`, the fonts, the logo and the background image. What
//! it leaves out comes from the base (`ui/src/app.css`). Which values are
//! public, and which fonts are bundled, the service reads from the same
//! lists as the UI: `schemas/slotpilot.design-values.json` and
//! `schemas/slotpilot.bundled-fonts.json`.
//!
//! Every value is checked so that it can go into CSS as it is: colours
//! only in hex, font families only of letters, digits, spaces, `_` and
//! `-`, files only as paths inside the package that follow its path rules
//! ([`crate::extensions`]).

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::extensions::{FileKind, Invalid, Reason, check_path, kind_of};

const DESIGN_VALUES: &str = include_str!("../../../schemas/slotpilot.design-values.json");
const BUNDLED_FONTS: &str = include_str!("../../../schemas/slotpilot.bundled-fonts.json");

/// The families a theme may name without files of its own besides the
/// bundled ones: those every browser has.
pub const GENERIC_FAMILIES: [&str; 4] = ["system-ui", "sans-serif", "serif", "monospace"];

/// The most characters of a font family's name.
pub const MAX_FAMILY_CHARS: usize = 60;

/// The most files of one font.
pub const MAX_FONT_FILES: usize = 16;

/// A value's two forms, one per colour scheme.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PerScheme {
    pub light: String,
    pub dark: String,
}

/// One entry of `slotpilot.design-values.json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DesignValue {
    /// The CSS custom property without the leading `--`.
    pub name: String,
    /// `color`, `font`, `image` or `size`.
    pub kind: String,
    pub group: String,
    /// Whether a theme may set it.
    pub public: bool,
    /// `display`, `interface` or both.
    pub areas: Vec<String>,
    /// What `app.css` defines; `None`: the view decides.
    pub base: Option<PerScheme>,
    /// Where the display's base differs.
    #[serde(default)]
    pub base_display: Option<PerScheme>,
}

#[derive(Deserialize)]
struct DesignValues {
    api: u32,
    values: Vec<DesignValue>,
}

static VALUES: LazyLock<DesignValues> = LazyLock::new(|| {
    serde_json::from_str(DESIGN_VALUES).expect("slotpilot.design-values.json is valid")
});

#[derive(Deserialize)]
struct BundledFonts {
    families: Vec<BundledFamily>,
}

#[derive(Deserialize)]
struct BundledFamily {
    family: String,
}

static BUNDLED: LazyLock<Vec<String>> = LazyLock::new(|| {
    let fonts: BundledFonts =
        serde_json::from_str(BUNDLED_FONTS).expect("slotpilot.bundled-fonts.json is valid");
    fonts.families.into_iter().map(|f| f.family).collect()
});

/// Every design value, in the order of the list.
pub fn design_values() -> &'static [DesignValue] {
    &VALUES.values
}

/// The version of the extension interface the list of design values
/// belongs to.
pub fn design_values_api() -> u32 {
    VALUES.api
}

/// The colours a theme may set in `light` and `dark`: the public design
/// values of the kind `color`.
pub fn public_colors() -> impl Iterator<Item = &'static str> {
    design_values()
        .iter()
        .filter(|value| value.public && value.kind == "color")
        .map(|value| value.name.as_str())
}

/// The fonts a theme may set in `fonts`: the public design values of the
/// kind `font`, without their `font-` (`text` for `font-text`).
pub fn font_slots() -> impl Iterator<Item = &'static str> {
    design_values()
        .iter()
        .filter(|value| value.public && value.kind == "font")
        .filter_map(|value| value.name.strip_prefix("font-"))
}

/// The families of the bundled fonts.
pub fn bundled_families() -> &'static [String] {
    &BUNDLED
}

/// Whether `value` is a colour a theme may give: `#rgb`, `#rrggbb` or
/// `#rrggbbaa`.
pub fn is_color(value: &str) -> bool {
    value.strip_prefix('#').is_some_and(|hex| {
        matches!(hex.len(), 3 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// Whether `family` is a font family's name a theme may give: 1 to
/// [`MAX_FAMILY_CHARS`] letters, digits, spaces, `_` and `-`.
pub fn is_family(family: &str) -> bool {
    let chars = family.chars().count();
    (1..=MAX_FAMILY_CHARS).contains(&chars)
        && family
            .chars()
            .all(|c| c.is_alphabetic() || c.is_numeric() || matches!(c, ' ' | '_' | '-'))
}

/// A CSS colour as a theme may give it: hex as it is, `rgb(r g b)` and
/// `rgb(r g b / alpha)` (channels 0 to 255, alpha a fraction or a
/// percentage; commas taken too) as `#rrggbb` or `#rrggbbaa`. `None` for
/// anything else.
pub fn hex_color(value: &str) -> Option<String> {
    let value = value.trim();
    if is_color(value) {
        return Some(value.to_owned());
    }
    let inner = value.strip_prefix("rgb(")?.strip_suffix(')')?;
    let (channels, alpha) = match inner.split_once('/') {
        Some((channels, alpha)) => (channels, Some(alpha.trim())),
        None => (inner, None),
    };
    let channels: Vec<u8> = channels
        .split([' ', ','])
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let [red, green, blue] = channels[..] else {
        return None;
    };
    let mut hex = format!("#{red:02x}{green:02x}{blue:02x}");
    if let Some(alpha) = alpha {
        let fraction = match alpha.strip_suffix('%') {
            Some(percent) => percent.parse::<f64>().ok()? / 100.0,
            None => alpha.parse::<f64>().ok()?,
        };
        if !(0.0..=1.0).contains(&fraction) {
            return None;
        }
        hex.push_str(&format!("{:02x}", (fraction * 255.0).round() as u8));
    }
    Some(hex)
}

/// The base value of the design value `name` in the colour scheme, as a
/// colour in hex: `var(--other)` followed (a few steps at most), `None`
/// for a value without a base or one that is no colour.
fn base_color(name: &str, dark: bool, steps: u8) -> Option<String> {
    let base = design_values()
        .iter()
        .find(|value| value.name == name)?
        .base
        .as_ref()?;
    let value = if dark { &base.dark } else { &base.light };
    match value
        .trim()
        .strip_prefix("var(--")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        Some(other) if steps > 0 => base_color(other, dark, steps - 1),
        Some(_) => None,
        None => hex_color(value),
    }
}

/// The first family of a CSS font list (`'Inter', system-ui` gives
/// `Inter`), if a theme may name it without files: bundled or generic.
fn first_family(list: &str) -> Option<String> {
    let first = list.split(',').next()?.trim().trim_matches(['\'', '"']);
    let known = GENERIC_FAMILIES.contains(&first) || bundled_families().iter().any(|f| f == first);
    (known && is_family(first)).then(|| first.to_owned())
}

/// The standard theme, the base itself, as a theme that sets everything
/// it can: every public colour with a base, in both colour schemes and in
/// hex (`rgb()` written as hex, `var()` followed); every font whose base
/// names the same bundled or generic family first in both areas and both
/// colour schemes. What a theme cannot say as the base does is left out:
/// a colour without a base (the views decide), a font that differs per
/// area or follows another, the images (none).
pub fn standard_theme() -> ThemeFile {
    let mut theme = ThemeFile::default();
    for name in public_colors() {
        for (dark, set) in [(false, &mut theme.light), (true, &mut theme.dark)] {
            if let Some(color) = base_color(name, dark, 4) {
                set.insert(name.to_owned(), color);
            }
        }
    }
    for value in design_values()
        .iter()
        .filter(|value| value.public && value.kind == "font")
    {
        let Some(slot) = value.name.strip_prefix("font-") else {
            continue;
        };
        let bases = [value.base.as_ref(), value.base_display.as_ref()];
        let families: Vec<Option<String>> = bases
            .into_iter()
            .flatten()
            .flat_map(|base| [&base.light, &base.dark])
            .map(|list| first_family(list))
            .collect();
        if let Some(Some(family)) = families.first()
            && families.iter().all(|other| other.as_ref() == Some(family))
        {
            theme.fonts.insert(
                slot.to_owned(),
                FontChoice {
                    family: family.clone(),
                    files: Vec::new(),
                },
            );
        }
    }
    theme
}

/// A theme, as the manifest's `theme` holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ThemeFile {
    /// Colours in the light colour scheme, by design value.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub light: BTreeMap<String, String>,
    /// Colours in the dark colour scheme, by design value.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub dark: BTreeMap<String, String>,
    /// Fonts by slot ([`font_slots`]).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fonts: BTreeMap<String, FontChoice>,
    /// The logo, a file in the package per colour scheme. If only one is
    /// given, it is shown in both.
    #[serde(skip_serializing_if = "Images::is_empty")]
    pub logo: Images,
    /// The background image of the display area.
    #[serde(skip_serializing_if = "Background::is_empty")]
    pub background: Background,
}

/// A font: a family with files of its own in the package, or without
/// files a bundled or generic family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FontChoice {
    pub family: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FontFile>,
}

/// One file of a font of the theme's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FontFile {
    /// The path in the package.
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<Weight>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<FontStyle>,
}

/// The weights a font file covers, 1 to 1000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    One(u16),
    /// From the first to the second (CSS swaps them if needed).
    Range(u16, u16),
}

impl Serialize for Weight {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Weight::One(weight) => serializer.serialize_u16(*weight),
            Weight::Range(from, to) => serializer.serialize_str(&format!("{from} {to}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FontStyle {
    Normal,
    Italic,
}

/// An image per colour scheme, as paths in the package.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Images {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark: Option<String>,
}

impl Images {
    pub fn is_empty(&self) -> bool {
        self.light.is_none() && self.dark.is_none()
    }

    /// The image for `dark` or light: its own, else the other one.
    pub fn for_scheme(&self, dark: bool) -> Option<&str> {
        let (own, other) = if dark {
            (&self.dark, &self.light)
        } else {
            (&self.light, &self.dark)
        };
        own.as_deref().or(other.as_deref())
    }
}

/// The background image of the display area, with how it fills the page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Background {
    #[serde(flatten)]
    pub images: Images,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
}

impl Background {
    pub fn is_empty(&self) -> bool {
        self.images.is_empty() && self.fit.is_none()
    }
}

/// How the background image fills the page; `cover` if not given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Tile,
}

/// A file the theme refers to, for checking it is in the package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileUse {
    /// Where in the theme, e.g. `logo.dark`.
    pub field: String,
    /// The path in the package.
    pub path: String,
    /// Whether it must be a font (else an image).
    pub font: bool,
}

/// Brings the `theme` of a manifest written for an older `api` up to the
/// current one. Nothing has changed yet: version 1 is the first.
pub fn migrate(_api: u32, theme: Value) -> Value {
    theme
}

pub(crate) fn invalid(reason: Reason, field: &str, detail: impl Into<String>) -> Invalid {
    Invalid::new(reason, detail).with_field(field)
}

pub(crate) fn object<'a>(value: &'a Value, field: &str) -> Result<&'a Map<String, Value>, Invalid> {
    value
        .as_object()
        .ok_or_else(|| invalid(Reason::BadValue, field, format!("{field} is not an object")))
}

pub(crate) fn only_keys(
    map: &Map<String, Value>,
    field: &str,
    keys: &[&str],
) -> Result<(), Invalid> {
    match map.keys().find(|key| !keys.contains(&key.as_str())) {
        Some(key) => {
            let at = join(field, key);
            Err(invalid(
                Reason::UnknownValue,
                &at,
                format!("{at} is no value it may set"),
            ))
        }
        None => Ok(()),
    }
}

pub(crate) fn join(field: &str, key: &str) -> String {
    if field.is_empty() {
        key.to_owned()
    } else {
        format!("{field}.{key}")
    }
}

/// A path in the package for a font or an image at `field`.
pub(crate) fn file_path(value: &Value, field: &str, font: bool) -> Result<String, Invalid> {
    let path = value
        .as_str()
        .ok_or_else(|| invalid(Reason::BadPath, field, format!("{field} is not a path")))?;
    check_path(path).map_err(|error| error.with_field(field))?;
    let fits = match kind_of(path) {
        Some(FileKind::Font(_)) => font,
        Some(FileKind::Image(_)) => !font,
        _ => false,
    };
    if !fits {
        let wanted = if font {
            "a font (.woff2, .woff, .ttf, .otf)"
        } else {
            "an image (.png, .jpg, .jpeg, .webp, .svg)"
        };
        return Err(Invalid::new(
            Reason::WrongFileKind,
            format!("{field}: {path} is not {wanted}"),
        )
        .with_file(path)
        .with_field(field));
    }
    Ok(path.to_owned())
}

fn images(value: &Value, field: &str, extra: &[&str]) -> Result<Images, Invalid> {
    let map = object(value, field)?;
    let mut keys = vec!["light", "dark"];
    keys.extend_from_slice(extra);
    only_keys(map, field, &keys)?;
    let one = |scheme: &str| {
        map.get(scheme)
            .map(|path| file_path(path, &join(field, scheme), false))
            .transpose()
    };
    Ok(Images {
        light: one("light")?,
        dark: one("dark")?,
    })
}

fn weight(value: &Value, field: &str) -> Result<Weight, Invalid> {
    let bad = || {
        invalid(
            Reason::BadValue,
            field,
            format!("{field} is no weight from 1 to 1000, nor two of them"),
        )
    };
    let one = |text: &str| {
        let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        text.parse::<u16>()
            .ok()
            .filter(|w| digits && (1..=1000).contains(w) && !text.starts_with('0'))
    };
    match value {
        Value::Number(number) => number
            .as_u64()
            .and_then(|w| u16::try_from(w).ok())
            .filter(|w| (1..=1000).contains(w))
            .map(Weight::One)
            .ok_or_else(bad),
        Value::String(text) => match text.split_once(' ') {
            None => one(text).map(Weight::One).ok_or_else(bad),
            Some((from, to)) => match (one(from), one(to)) {
                (Some(from), Some(to)) => Ok(Weight::Range(from, to)),
                _ => Err(bad()),
            },
        },
        _ => Err(bad()),
    }
}

/// A font's style at `field`: `normal` or `italic`.
pub(crate) fn font_style(value: &Value, field: &str) -> Result<FontStyle, Invalid> {
    match value.as_str() {
        Some("normal") => Ok(FontStyle::Normal),
        Some("italic") => Ok(FontStyle::Italic),
        _ => Err(invalid(
            Reason::BadValue,
            field,
            format!("{field} is neither normal nor italic"),
        )),
    }
}

/// Whether a family may be named without files of its own: a bundled or
/// a generic one.
pub fn is_known_family(family: &str) -> bool {
    bundled_families().iter().any(|known| known == family) || GENERIC_FAMILIES.contains(&family)
}

pub(crate) fn font(value: &Value, field: &str) -> Result<FontChoice, Invalid> {
    let map = object(value, field)?;
    only_keys(map, field, &["family", "files"])?;
    let family_field = join(field, "family");
    let family = map
        .get("family")
        .and_then(Value::as_str)
        .filter(|family| is_family(family))
        .ok_or_else(|| {
            invalid(
                Reason::BadFamily,
                &family_field,
                format!(
                    "{family_field} must be 1 to {MAX_FAMILY_CHARS} letters, digits, spaces, _ and -"
                ),
            )
        })?;
    let mut files = Vec::new();
    if let Some(list) = map.get("files") {
        let files_field = join(field, "files");
        let list = list
            .as_array()
            .filter(|list| (1..=MAX_FONT_FILES).contains(&list.len()))
            .ok_or_else(|| {
                invalid(
                    Reason::BadValue,
                    &files_field,
                    format!("{files_field} must list 1 to {MAX_FONT_FILES} files"),
                )
            })?;
        for (index, entry) in list.iter().enumerate() {
            let at = format!("{files_field}[{index}]");
            let entry = object(entry, &at)?;
            only_keys(entry, &at, &["file", "weight", "style"])?;
            let file_field = join(&at, "file");
            let file = file_path(entry.get("file").unwrap_or(&Value::Null), &file_field, true)?;
            let weight = entry
                .get("weight")
                .map(|w| weight(w, &join(&at, "weight")))
                .transpose()?;
            let style = entry
                .get("style")
                .map(|style| font_style(style, &join(&at, "style")))
                .transpose()?;
            files.push(FontFile {
                file,
                weight,
                style,
            });
        }
    } else if !is_known_family(family) {
        return Err(invalid(
            Reason::UnknownFamily,
            &family_field,
            format!("{family:?} is neither a bundled nor a generic font family and has no files"),
        ));
    }
    Ok(FontChoice {
        family: family.to_owned(),
        files,
    })
}

fn colors(value: &Value, field: &str) -> Result<BTreeMap<String, String>, Invalid> {
    let map = object(value, field)?;
    let allowed: Vec<&str> = public_colors().collect();
    only_keys(map, field, &allowed)?;
    map.iter()
        .map(|(name, color)| {
            let at = join(field, name);
            match color.as_str() {
                Some(color) if is_color(color) => Ok((name.clone(), color.to_owned())),
                _ => Err(invalid(
                    Reason::BadColor,
                    &at,
                    format!("{at} is no colour as #rgb, #rrggbb or #rrggbbaa"),
                )),
            }
        })
        .collect()
}

impl ThemeFile {
    /// Reads and checks a manifest's `theme`. What needs the package's
    /// files (whether those it names are there, and of their type) is
    /// checked with them.
    pub fn from_value(value: &Value) -> Result<ThemeFile, Invalid> {
        let map = object(value, "theme").map_err(|error| Invalid {
            reason: Reason::BadManifest,
            ..error
        })?;
        only_keys(map, "", &["light", "dark", "fonts", "logo", "background"])?;
        let mut theme = ThemeFile::default();
        if let Some(light) = map.get("light") {
            theme.light = colors(light, "light")?;
        }
        if let Some(dark) = map.get("dark") {
            theme.dark = colors(dark, "dark")?;
        }
        if let Some(fonts) = map.get("fonts") {
            let fonts = object(fonts, "fonts")?;
            let slots: Vec<&str> = font_slots().collect();
            only_keys(fonts, "fonts", &slots)?;
            for (slot, choice) in fonts {
                theme
                    .fonts
                    .insert(slot.clone(), font(choice, &join("fonts", slot))?);
            }
        }
        if let Some(logo) = map.get("logo") {
            theme.logo = images(logo, "logo", &[])?;
        }
        if let Some(background) = map.get("background") {
            theme.background.images = images(background, "background", &["fit"])?;
            if let Some(fit) = background.get("fit") {
                theme.background.fit = Some(match fit.as_str() {
                    Some("cover") => Fit::Cover,
                    Some("contain") => Fit::Contain,
                    Some("tile") => Fit::Tile,
                    _ => {
                        return Err(invalid(
                            Reason::BadValue,
                            "background.fit",
                            "background.fit is none of cover, contain and tile",
                        ));
                    }
                });
            }
        }
        Ok(theme)
    }

    /// The files the theme names, in the order of the manifest.
    pub fn files(&self) -> Vec<FileUse> {
        let mut uses = Vec::new();
        for (slot, choice) in &self.fonts {
            for (index, file) in choice.files.iter().enumerate() {
                uses.push(FileUse {
                    field: format!("fonts.{slot}.files[{index}].file"),
                    path: file.file.clone(),
                    font: true,
                });
            }
        }
        for (name, images) in [
            ("logo", &self.logo),
            ("background", &self.background.images),
        ] {
            for (scheme, path) in [("light", &images.light), ("dark", &images.dark)] {
                if let Some(path) = path {
                    uses.push(FileUse {
                        field: format!("{name}.{scheme}"),
                        path: path.clone(),
                        font: false,
                    });
                }
            }
        }
        uses
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reason_and_field(theme: Value) -> (Reason, Option<String>) {
        let error = ThemeFile::from_value(&theme).unwrap_err();
        (error.reason, error.field)
    }

    #[test]
    fn css_colours_are_written_in_hex() {
        assert_eq!(hex_color("#0ea5e9").as_deref(), Some("#0ea5e9"));
        assert_eq!(hex_color("#FFF").as_deref(), Some("#FFF"));
        assert_eq!(
            hex_color("rgb(15 23 42 / 45%)").as_deref(),
            Some("#0f172a73")
        );
        assert_eq!(hex_color("rgb(0 0 0 / 0.3)").as_deref(), Some("#0000004d"));
        assert_eq!(hex_color("rgb(0 0 0 / 8%)").as_deref(), Some("#00000014"));
        assert_eq!(hex_color("rgb(226 236 255)").as_deref(), Some("#e2ecff"));
        assert_eq!(hex_color("rgb(255, 0, 16)").as_deref(), Some("#ff0010"));
        assert_eq!(hex_color("rgb(0 0 0 / 100%)").as_deref(), Some("#000000ff"));
        for other in [
            "none",
            "var(--bg)",
            "rgb(256 0 0)",
            "rgb(1 2)",
            "rgb(1 2 3 4)",
            "rgb(1 2 3 / 2)",
            "rgb(1 2 3 / 120%)",
            "rgb(10% 0 0)",
            "hsl(0 0% 0%)",
            "#12",
        ] {
            assert_eq!(hex_color(other), None, "{other}");
        }
    }

    #[test]
    fn the_standard_as_a_theme_sets_every_public_colour_with_a_base() {
        let theme = standard_theme();
        let mut colors = 0;
        for value in design_values()
            .iter()
            .filter(|value| value.public && value.kind == "color")
        {
            for (scheme, set) in [("light", &theme.light), ("dark", &theme.dark)] {
                match &value.base {
                    Some(_) => {
                        let color = set.get(&value.name);
                        assert!(
                            color.is_some_and(|color| is_color(color)),
                            "{scheme}.{}: {color:?}",
                            value.name
                        );
                        colors += 1;
                    }
                    None => assert!(!set.contains_key(&value.name), "{}", value.name),
                }
            }
        }
        assert!(colors > 60, "{colors}");
        // Values that are no hex in the base, worked out.
        assert_eq!(theme.light["backdrop"], "#0f172a73");
        assert_eq!(theme.dark["backdrop"], "#00000099");
        assert_eq!(theme.light["flip-shade"], "#00000014");
        assert_eq!(theme.dark["false-start"], theme.dark["button-danger"]);
        assert_eq!(theme.light["accent"], "#2563eb");
        assert!(!theme.light.contains_key("leader"));
        // Only fonts the same in both areas: the text font differs, the
        // headings follow it.
        assert_eq!(theme.fonts.keys().collect::<Vec<_>>(), ["numbers"]);
        assert_eq!(theme.fonts["numbers"].family, "JetBrains Mono");
        assert!(theme.logo.is_empty() && theme.background.is_empty());
        // It reads back as a theme.
        let json = serde_json::to_value(&theme).unwrap();
        assert_eq!(ThemeFile::from_value(&json).unwrap(), theme);
    }

    #[test]
    fn the_public_colours_and_fonts_come_from_the_list_of_design_values() {
        let colors: Vec<&str> = public_colors().collect();
        assert!(colors.contains(&"accent"));
        assert!(colors.contains(&"leader"));
        assert!(colors.contains(&"background-veil"));
        assert!(!colors.contains(&"lamp-red"));
        assert!(!colors.contains(&"font-text"));
        assert_eq!(
            font_slots().collect::<Vec<_>>(),
            ["text", "numbers", "headings"]
        );
        for image in ["logo-image", "background-image"] {
            assert!(
                design_values()
                    .iter()
                    .any(|v| v.name == image && v.public && v.kind == "image"),
                "{image}"
            );
        }
        assert_eq!(design_values_api(), crate::EXTENSION_API);
    }

    #[test]
    fn a_full_theme_is_read() {
        let theme = ThemeFile::from_value(&json!({
            "light": {"accent": "#0ea5e9"},
            "dark": {"bg": "#05070a", "accent": "#38BDF8", "leader": "#facc15cc"},
            "fonts": {
                "text": {"family": "Club Sans", "files": [
                    {"file": "fonts/club-sans.woff2", "weight": "100 900", "style": "normal"},
                    {"file": "fonts/club-sans-italic.woff2", "weight": 400, "style": "italic"}
                ]},
                "numbers": {"family": "JetBrains Mono"},
                "headings": {"family": "sans-serif"}
            },
            "logo": {"light": "images/logo.svg"},
            "background": {"dark": "images/track.jpg", "fit": "tile"}
        }))
        .unwrap();
        assert_eq!(theme.dark["accent"], "#38BDF8");
        assert_eq!(
            theme.fonts["text"].files[0].weight,
            Some(Weight::Range(100, 900))
        );
        assert_eq!(theme.fonts["text"].files[1].weight, Some(Weight::One(400)));
        assert_eq!(theme.logo.for_scheme(true), Some("images/logo.svg"));
        assert_eq!(theme.background.fit, Some(Fit::Tile));
        assert_eq!(
            theme
                .files()
                .iter()
                .map(|f| f.field.as_str())
                .collect::<Vec<_>>(),
            [
                "fonts.text.files[0].file",
                "fonts.text.files[1].file",
                "logo.light",
                "background.dark"
            ]
        );
        // Written back, it reads the same.
        let again = ThemeFile::from_value(&serde_json::to_value(&theme).unwrap()).unwrap();
        assert_eq!(again, theme);
    }

    #[test]
    fn an_empty_theme_takes_everything_from_the_base() {
        assert_eq!(
            ThemeFile::from_value(&json!({})).unwrap(),
            ThemeFile::default()
        );
    }

    #[test]
    fn colours_are_hex_only() {
        for good in ["#abc", "#AABBCC", "#aabbcc80"] {
            assert!(is_color(good), "{good}");
        }
        for bad in ["red", "red;}", "#abcd", "#ggg", "rgb(0 0 0)", "#", "abc"] {
            assert!(!is_color(bad), "{bad}");
        }
        assert_eq!(
            reason_and_field(json!({"dark": {"accent": "red;}"}})),
            (Reason::BadColor, Some("dark.accent".into()))
        );
        assert_eq!(
            reason_and_field(json!({"dark": {"accent": 3}})),
            (Reason::BadColor, Some("dark.accent".into()))
        );
    }

    #[test]
    fn values_that_are_not_public_colours_are_refused() {
        for (theme, field) in [
            (json!({"light": {"lamp-red": "#ff0000"}}), "light.lamp-red"),
            (json!({"light": {"nope": "#ff0000"}}), "light.nope"),
            (
                json!({"light": {"font-text": "#ff0000"}}),
                "light.font-text",
            ),
            (json!({"colors": {}}), "colors"),
            (
                json!({"fonts": {"mono": {"family": "serif"}}}),
                "fonts.mono",
            ),
            (
                json!({"fonts": {"text": {"family": "serif", "size": 3}}}),
                "fonts.text.size",
            ),
            (json!({"logo": {"print": "a.png"}}), "logo.print"),
        ] {
            assert_eq!(
                reason_and_field(theme),
                (Reason::UnknownValue, Some(field.into())),
                "{field}"
            );
        }
    }

    #[test]
    fn families_are_names_and_without_files_bundled_or_generic() {
        assert!(is_family("Noto Serif Display"));
        assert!(is_family("Überschrift_2-b"));
        for bad in [
            "",
            "Club\"Sans",
            "a;b",
            "x}",
            "Club, serif",
            &"x".repeat(61),
        ] {
            assert!(!is_family(bad), "{bad}");
        }
        assert_eq!(
            reason_and_field(json!({"fonts": {"text": {"family": "Club\"Sans"}}})),
            (Reason::BadFamily, Some("fonts.text.family".into()))
        );
        assert_eq!(
            reason_and_field(json!({"fonts": {"text": {"family": "Comic Club"}}})),
            (Reason::UnknownFamily, Some("fonts.text.family".into()))
        );
        for known in ["Inter", "Jost", "Tangerine", "system-ui", "monospace"] {
            ThemeFile::from_value(&json!({"fonts": {"headings": {"family": known}}})).unwrap();
        }
    }

    #[test]
    fn font_files_need_a_path_to_a_font_a_weight_and_a_style() {
        let with = |file: Value| json!({"fonts": {"text": {"family": "Club", "files": [file]}}});
        for (file, reason, field) in [
            (
                json!({"file": "logo.png"}),
                Reason::WrongFileKind,
                "fonts.text.files[0].file",
            ),
            (
                json!({"file": "../a.woff2"}),
                Reason::UnsafePath,
                "fonts.text.files[0].file",
            ),
            (
                json!({"file": "a.woff2", "weight": 0}),
                Reason::BadValue,
                "fonts.text.files[0].weight",
            ),
            (
                json!({"file": "a.woff2", "weight": "100 1001"}),
                Reason::BadValue,
                "fonts.text.files[0].weight",
            ),
            (
                json!({"file": "a.woff2", "weight": "bold"}),
                Reason::BadValue,
                "fonts.text.files[0].weight",
            ),
            (
                json!({"file": "a.woff2", "style": "oblique"}),
                Reason::BadValue,
                "fonts.text.files[0].style",
            ),
        ] {
            assert_eq!(
                reason_and_field(with(file.clone())),
                (reason, Some(field.into())),
                "{file}"
            );
        }
        assert_eq!(
            reason_and_field(json!({"fonts": {"text": {"family": "Club", "files": []}}})),
            (Reason::BadValue, Some("fonts.text.files".into()))
        );
    }

    #[test]
    fn images_are_paths_to_images_and_fit_is_one_of_three() {
        assert_eq!(
            reason_and_field(json!({"logo": {"dark": "fonts/a.woff2"}})),
            (Reason::WrongFileKind, Some("logo.dark".into()))
        );
        assert_eq!(
            reason_and_field(json!({"background": {"light": "/etc/a.png"}})),
            (Reason::UnsafePath, Some("background.light".into()))
        );
        assert_eq!(
            reason_and_field(json!({"background": {"fit": "stretch"}})),
            (Reason::BadValue, Some("background.fit".into()))
        );
    }

    #[test]
    fn a_missing_image_takes_the_other_schemes() {
        let images = Images {
            light: None,
            dark: Some("d.png".into()),
        };
        assert_eq!(images.for_scheme(false), Some("d.png"));
        assert_eq!(Images::default().for_scheme(true), None);
    }

    #[test]
    fn nothing_to_migrate_at_the_first_api() {
        let theme = json!({"dark": {"accent": "#fff"}});
        assert_eq!(migrate(1, theme.clone()), theme);
    }
}
