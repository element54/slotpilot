//! A race view of one's own, a part of an extension package (an entry of
//! the manifest's `layouts`, [`LayoutFile`]), and the rules it follows.
//!
//! A layout places blocks (small views such as the clock or the lane
//! cards, built into the UI or brought by a plugin) on a grid of cells, in
//! up to three variants by the shape of the screen ([`VariantName`]):
//! `wide`, which every layout has, and `tall` and `phone`. A variant
//! ([`Variant`]) has its grid (columns and rows, those whose size is their
//! content's, the room around it and between its cells) and its blocks
//! ([`PlacedBlock`]), each with the cells it covers, an image of the
//! package for the blocks `image` and `logo`, and settings of its own. The
//! blocks are drawn in their order, so a later one lies over an earlier
//! one.
//!
//! The service checks the form, the limits, the files and the pattern of a
//! block's type ([`is_block_type`]); what a block understands is the UI's
//! affair. A setting a block does not know is passed over, one of the
//! wrong form gets its default, and a block the UI does not know (one of a
//! plugin that is not there) leaves its cells empty: none of that is an
//! error here. Every value has its field in an [`Invalid`], named as in the
//! manifest (`layout.variants.wide.blocks[3].x`).

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Number, Value};

use crate::extensions::{Invalid, Kind, Reason, first_part, is_part_id, is_valid_id};
use crate::theme::{FileUse, file_path, invalid, join, object, only_keys};

/// The most columns or rows of a grid.
pub const MAX_GRID: u8 = 24;

/// The most blocks of a variant.
pub const MAX_BLOCKS: usize = 40;

/// The most padding and gap, in design pixels.
pub const MAX_SPACING: u16 = 200;

/// The most settings of a block.
pub const MAX_SETTINGS: usize = 32;

/// The most characters of a setting's key.
pub const MAX_SETTING_KEY_CHARS: usize = 32;

/// The most characters of a setting's text.
pub const MAX_SETTING_TEXT_CHARS: usize = 500;

/// The most characters of a block type built in, and of each part of a
/// plugin's (`<package>/<part>.<name>`).
pub const MAX_BLOCK_TYPE_CHARS: usize = 40;

/// The blocks that may name an image of the package.
pub const IMAGE_BLOCKS: [&str; 2] = ["image", "logo"];

/// Where in the manifest the layout is.
const AT: &str = "layout";

/// The keys of a placed block.
const BLOCK_KEYS: [&str; 7] = ["block", "x", "y", "w", "h", "image", "settings"];

/// The keys of a variant.
const VARIANT_KEYS: [&str; 7] = [
    "columns",
    "rows",
    "fit_rows",
    "fit_columns",
    "padding",
    "gap",
    "blocks",
];

/// A variant of a layout, by the shape of the screen it is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = LayoutVariantName))]
#[serde(rename_all = "snake_case")]
pub enum VariantName {
    /// Screens at least as wide as high; every layout has it.
    Wide,
    /// Screens higher than wide.
    Tall,
    /// Screens higher than wide and narrower than 600 pixels.
    Phone,
}

impl VariantName {
    pub const ALL: [VariantName; 3] = [VariantName::Wide, VariantName::Tall, VariantName::Phone];

    pub fn as_str(self) -> &'static str {
        match self {
            VariantName::Wide => "wide",
            VariantName::Tall => "tall",
            VariantName::Phone => "phone",
        }
    }

    pub fn parse(text: &str) -> Option<VariantName> {
        VariantName::ALL
            .into_iter()
            .find(|name| name.as_str() == text)
    }

    /// The size, width and height in design pixels, the variant is made
    /// for: a design pixel is drawn as large as fits the screen.
    pub fn reference_size(self) -> (u32, u32) {
        match self {
            VariantName::Wide => (1600, 900),
            VariantName::Tall => (900, 1600),
            VariantName::Phone => (390, 844),
        }
    }
}

/// A layout as a package carries it, an entry of its `layouts` without
/// its id and name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = Layout))]
pub struct LayoutFile {
    pub variants: Variants,
}

/// The variants of a layout: `wide` always, `tall` and `phone` if given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = LayoutVariants))]
pub struct Variants {
    /// Screens at least as wide as high.
    pub wide: Variant,
    /// Screens higher than wide; left out: such a screen shows `wide`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false))]
    pub tall: Option<Variant>,
    /// Screens higher than wide and narrower than 600 pixels; left out:
    /// such a screen shows `tall`, else `wide`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false))]
    pub phone: Option<Variant>,
}

impl Variants {
    /// The variant `name`, if the layout has it.
    pub fn get(&self, name: VariantName) -> Option<&Variant> {
        match name {
            VariantName::Wide => Some(&self.wide),
            VariantName::Tall => self.tall.as_ref(),
            VariantName::Phone => self.phone.as_ref(),
        }
    }

    /// The variants the layout has, in the order of [`VariantName::ALL`].
    pub fn present(&self) -> impl Iterator<Item = (VariantName, &Variant)> {
        VariantName::ALL
            .into_iter()
            .filter_map(|name| Some((name, self.get(name)?)))
    }
}

/// A grid with its blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = LayoutVariant))]
pub struct Variant {
    /// 1 to 24 (`MAX_GRID`).
    pub columns: u8,
    /// 1 to 24 (`MAX_GRID`).
    pub rows: u8,
    /// Rows, from 0, that take the height of their content, each once;
    /// the others share the room left equally.
    pub fit_rows: Vec<u8>,
    /// Columns, from 0, that take the width of their content, each once.
    pub fit_columns: Vec<u8>,
    /// The room around the grid in design pixels: top and bottom, then left
    /// and right, as CSS writes two values.
    #[cfg_attr(feature = "openapi", schema(schema_with = openapi::pair))]
    pub padding: [u16; 2],
    /// The room between two cells in design pixels.
    pub gap: u16,
    /// Drawn in their order.
    pub blocks: Vec<PlacedBlock>,
}

/// A block and the cells it covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = LayoutBlock))]
pub struct PlacedBlock {
    /// Its type: one built in (`clock`) or a plugin's
    /// (`<package>/<plugin>.<name>`), of the forms `is_block_type` tells.
    pub block: String,
    /// Its first column, from 0.
    pub x: u8,
    /// Its first row, from 0.
    pub y: u8,
    /// How many columns it spans, at least 1.
    pub w: u8,
    /// How many rows it spans, at least 1.
    pub h: u8,
    /// An image of the package, only for the blocks `image` and `logo`
    /// (`IMAGE_BLOCKS`): its path in the package.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false))]
    pub image: Option<String>,
    /// Its settings, by key; left out when there are none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "openapi", schema(required = false))]
    pub settings: BTreeMap<String, SettingValue>,
}

/// The value of a block's setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum SettingValue {
    /// Up to [`MAX_SETTING_TEXT_CHARS`] characters.
    Text(String),
    Number(Number),
    Switch(bool),
}

/// Whether `block` has the form of a block's type: one built in, a
/// lowercase letter and up to 39 of `a-z 0-9 -`, or a plugin's,
/// `<plugin id>.<name>`, the plugin's id `<package>/<part>` as any part's
/// ([`is_part_id`], so each may start with a digit) and the name 1 to 40
/// of `a-z 0-9 -` starting with a letter or digit. A type built in has no
/// dot and a plugin's always one, so they never meet.
pub fn is_block_type(block: &str) -> bool {
    match block.split_once('.') {
        None => block.starts_with(|c: char| c.is_ascii_lowercase()) && is_valid_id(block),
        Some((plugin, name)) => is_part_id(plugin) && is_valid_id(name),
    }
}

/// Brings the `layout` of a manifest written for an older `api` up to the
/// current one. Nothing has changed yet: version 1 is the first.
pub fn migrate(_api: u32, layout: Value) -> Value {
    layout
}

fn bad_value(field: &str, detail: impl Into<String>) -> Invalid {
    invalid(Reason::BadValue, field, detail)
}

/// A whole number at `field` from `min` to `max`.
fn whole(value: Option<&Value>, field: &str, min: u64, max: u64) -> Result<u64, Invalid> {
    value
        .and_then(Value::as_u64)
        .filter(|number| (min..=max).contains(number))
        .ok_or_else(|| {
            bad_value(
                field,
                format!("{field} is no whole number from {min} to {max}"),
            )
        })
}

/// A whole number at `key` of `map` from `min` to `max`, `default` if it
/// is not given (none: it must be).
fn whole_at(
    map: &Map<String, Value>,
    at: &str,
    key: &str,
    (min, max): (u64, u64),
    default: Option<u64>,
) -> Result<u64, Invalid> {
    match (map.get(key), default) {
        (None, Some(default)) => Ok(default),
        (value, _) => whole(value, &join(at, key), min, max),
    }
}

/// The rows or columns at `key`, each one of `count`, each once.
fn fitted(map: &Map<String, Value>, at: &str, key: &str, count: u8) -> Result<Vec<u8>, Invalid> {
    let field = join(at, key);
    let Some(value) = map.get(key) else {
        return Ok(Vec::new());
    };
    let list = value
        .as_array()
        .ok_or_else(|| bad_value(&field, format!("{field} is no list")))?;
    let mut fitted = Vec::with_capacity(list.len());
    for (index, entry) in list.iter().enumerate() {
        let entry_field = format!("{field}[{index}]");
        let number = whole(Some(entry), &entry_field, 0, u64::from(count) - 1)?;
        let number = u8::try_from(number).expect("below the grid's size");
        if fitted.contains(&number) {
            return Err(bad_value(
                &entry_field,
                format!("{entry_field} names {number} a second time"),
            ));
        }
        fitted.push(number);
    }
    Ok(fitted)
}

/// A spacing in design pixels, from 0 to [`MAX_SPACING`].
fn spacing(value: &Value, field: &str) -> Result<u16, Invalid> {
    let number = whole(Some(value), field, 0, u64::from(MAX_SPACING))?;
    Ok(u16::try_from(number).expect("at most MAX_SPACING"))
}

fn padding(map: &Map<String, Value>, at: &str) -> Result<[u16; 2], Invalid> {
    let field = join(at, "padding");
    let Some(value) = map.get("padding") else {
        return Ok([0, 0]);
    };
    match value.as_array().map(Vec::as_slice) {
        Some([vertical, horizontal]) => Ok([
            spacing(vertical, &format!("{field}[0]"))?,
            spacing(horizontal, &format!("{field}[1]"))?,
        ]),
        _ => Err(bad_value(
            &field,
            format!("{field} is no list of two spacings, top and bottom, then left and right"),
        )),
    }
}

fn settings(value: &Value, at: &str) -> Result<BTreeMap<String, SettingValue>, Invalid> {
    let map = value
        .as_object()
        .ok_or_else(|| bad_value(at, format!("{at} is not an object")))?;
    if map.len() > MAX_SETTINGS {
        return Err(bad_value(
            at,
            format!("{at} has more than {MAX_SETTINGS} settings"),
        ));
    }
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    let mut settings = BTreeMap::new();
    for key in keys {
        let field = join(at, key);
        if !is_setting_key(key) {
            return Err(bad_value(
                &field,
                format!(
                    "{field}: a setting's key is a lowercase letter and up to {} of a-z, 0-9 and _",
                    MAX_SETTING_KEY_CHARS - 1
                ),
            ));
        }
        let setting = match &map[key] {
            Value::String(text) if text.chars().count() <= MAX_SETTING_TEXT_CHARS => {
                SettingValue::Text(text.clone())
            }
            Value::Number(number) => SettingValue::Number(number.clone()),
            Value::Bool(switch) => SettingValue::Switch(*switch),
            _ => {
                return Err(bad_value(
                    &field,
                    format!(
                        "{field} is neither a text of at most {MAX_SETTING_TEXT_CHARS} characters, a number, nor true or false"
                    ),
                ));
            }
        };
        settings.insert(key.clone(), setting);
    }
    Ok(settings)
}

/// Whether `key` has the form of a setting's key.
fn is_setting_key(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_lowercase())
        && key.len() <= MAX_SETTING_KEY_CHARS
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn placed_block(value: &Value, at: &str, columns: u8, rows: u8) -> Result<PlacedBlock, Invalid> {
    let map = object(value, at)?;
    let block_field = join(at, "block");
    let block = map
        .get("block")
        .and_then(Value::as_str)
        .filter(|block| is_block_type(block))
        .ok_or_else(|| {
            bad_value(
                &block_field,
                format!(
                    "{block_field} is no block's type: one built in, such as clock, or a plugin's, <package>/<plugin>.<name>"
                ),
            )
        })?;
    let takes_image = IMAGE_BLOCKS.contains(&block);
    let keys: Vec<&str> = BLOCK_KEYS
        .into_iter()
        .filter(|key| takes_image || *key != "image")
        .collect();
    only_keys(map, at, &keys)?;
    let (columns_max, rows_max) = (u64::from(columns), u64::from(rows));
    let x = whole_at(map, at, "x", (0, columns_max - 1), None)?;
    let y = whole_at(map, at, "y", (0, rows_max - 1), None)?;
    let w = whole_at(map, at, "w", (1, columns_max), None)?;
    let h = whole_at(map, at, "h", (1, rows_max), None)?;
    if x + w > columns_max {
        let field = join(at, "x");
        return Err(bad_value(
            &field,
            format!("{field} {x} and the width {w} reach past the grid's {columns} columns"),
        ));
    }
    if y + h > rows_max {
        let field = join(at, "y");
        return Err(bad_value(
            &field,
            format!("{field} {y} and the height {h} reach past the grid's {rows} rows"),
        ));
    }
    let image = map
        .get("image")
        .map(|image| file_path(image, &join(at, "image"), false))
        .transpose()?;
    let settings = map
        .get("settings")
        .map(|value| settings(value, &join(at, "settings")))
        .transpose()?
        .unwrap_or_default();
    let cell = |number: u64| u8::try_from(number).expect("within the grid");
    Ok(PlacedBlock {
        block: block.to_owned(),
        x: cell(x),
        y: cell(y),
        w: cell(w),
        h: cell(h),
        image,
        settings,
    })
}

fn variant(value: &Value, at: &str) -> Result<Variant, Invalid> {
    let map = object(value, at)?;
    only_keys(map, at, &VARIANT_KEYS)?;
    let size = |key: &str| -> Result<u8, Invalid> {
        let number = whole_at(map, at, key, (1, u64::from(MAX_GRID)), None)?;
        Ok(u8::try_from(number).expect("at most MAX_GRID"))
    };
    let columns = size("columns")?;
    let rows = size("rows")?;
    let fit_rows = fitted(map, at, "fit_rows", rows)?;
    let fit_columns = fitted(map, at, "fit_columns", columns)?;
    let padding = padding(map, at)?;
    let gap = match map.get("gap") {
        None => 0,
        Some(gap) => spacing(gap, &join(at, "gap"))?,
    };
    let blocks_field = join(at, "blocks");
    let list = map
        .get("blocks")
        .and_then(Value::as_array)
        .filter(|list| list.len() <= MAX_BLOCKS)
        .ok_or_else(|| {
            bad_value(
                &blocks_field,
                format!("{blocks_field} must list at most {MAX_BLOCKS} blocks"),
            )
        })?;
    let blocks = list
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            placed_block(entry, &format!("{blocks_field}[{index}]"), columns, rows)
        })
        .collect::<Result<_, _>>()?;
    Ok(Variant {
        columns,
        rows,
        fit_rows,
        fit_columns,
        padding,
        gap,
        blocks,
    })
}

impl LayoutFile {
    /// Reads and checks a manifest's `layout`. Whether the images it names
    /// are in the package, and images, is checked with the package's files.
    /// The first rule broken is told, with its field
    /// (`layout.variants.wide.blocks[3].x`).
    pub fn from_value(value: &Value) -> Result<LayoutFile, Invalid> {
        let map = object(value, AT).map_err(|error| Invalid {
            reason: Reason::BadManifest,
            ..error
        })?;
        only_keys(map, AT, &["variants"])?;
        let at = join(AT, "variants");
        let variants = object(map.get("variants").unwrap_or(&Value::Null), &at)?;
        let names: Vec<&str> = VariantName::ALL.iter().map(|name| name.as_str()).collect();
        only_keys(variants, &at, &names)?;
        let one = |name: VariantName| {
            variants
                .get(name.as_str())
                .map(|value| variant(value, &join(&at, name.as_str())))
                .transpose()
        };
        let wide_field = join(&at, "wide");
        let wide = one(VariantName::Wide)?.ok_or_else(|| {
            bad_value(
                &wide_field,
                format!("{wide_field} is missing: every layout has it"),
            )
        })?;
        Ok(LayoutFile {
            variants: Variants {
                wide,
                tall: one(VariantName::Tall)?,
                phone: one(VariantName::Phone)?,
            },
        })
    }

    /// The images the layout names, in the order of the manifest (variant
    /// by variant, block by block), each with its field.
    pub fn files(&self) -> Vec<FileUse> {
        let mut uses = Vec::new();
        for (name, variant) in self.variants.present() {
            for (index, block) in variant.blocks.iter().enumerate() {
                if let Some(image) = &block.image {
                    uses.push(FileUse {
                        field: format!("{AT}.variants.{}.blocks[{index}].image", name.as_str()),
                        path: image.clone(),
                        font: false,
                    });
                }
            }
        }
        uses
    }
}

/// The starter layout, as `schemas/examples/extension.v1.layout-starter.json`
/// holds it, which the UI reads too.
const STARTER: &str = include_str!("../../../schemas/examples/extension.v1.layout-starter.json");

/// The layout a new one starts with: the logo, the clock, the lane cards
/// and the standings, in all three variants, without files. It is the
/// example `extension.v1.layout-starter.json`, the one source for the
/// service and the UI.
pub fn starter_layout() -> LayoutFile {
    let manifest: Value = serde_json::from_str(STARTER).expect("the starter layout is JSON");
    let layout = first_part(&manifest, Kind::Layout).expect("the starter has a layout");
    LayoutFile::from_value(&layout).expect("the starter layout is valid")
}

/// How the service's OpenAPI specification describes what serde alone
/// cannot tell: a pair of numbers and a setting's value.
#[cfg(feature = "openapi")]
pub(crate) mod openapi {
    use std::borrow::Cow;

    use utoipa::openapi::schema::{
        ArrayBuilder, ObjectBuilder, OneOfBuilder, Schema, SchemaType, Type,
    };
    use utoipa::openapi::{Array, RefOr};

    use super::SettingValue;

    /// Two whole numbers from 0, a list of exactly two.
    pub(crate) fn pair() -> Array {
        let number = || {
            ObjectBuilder::new()
                .schema_type(Type::Integer)
                .minimum(Some(0))
                .build()
        };
        ArrayBuilder::new()
            .prefix_items([number(), number()])
            .items(utoipa::openapi::schema::ArrayItems::False)
            .min_items(Some(2))
            .max_items(Some(2))
            .build()
    }

    impl utoipa::PartialSchema for SettingValue {
        fn schema() -> RefOr<Schema> {
            let of = |kind: Type| ObjectBuilder::new().schema_type(SchemaType::from(kind));
            OneOfBuilder::new()
                .item(of(Type::String))
                .item(of(Type::Number))
                .item(of(Type::Boolean))
                .description(Some(
                    "The value of a block's setting: a text of up to 500 characters, a \
                     number, or yes or no.",
                ))
                .into()
        }
    }

    impl utoipa::ToSchema for SettingValue {
        fn name() -> Cow<'static, str> {
            Cow::Borrowed("LayoutSettingValue")
        }
    }
}

#[cfg(test)]
mod tests;
