//! Forms from a description: settings a package describes in its manifest
//! (a plugin's own, and those of its views and blocks) as a list of fields
//! and groups of fields in plain JSON ([`Form`]), which the UI shows as a
//! form. `ui/src/lib/form/described.ts` is the UI's side of the same
//! description; its test holds the kinds and the keys of each kind in step
//! with this file.
//!
//! A field has a key (where its value goes), a kind ([`FieldKind`]), a
//! label and maybe a help line, `required` and a placeholder, and what its
//! kind adds: a default, limits, the options of a choice. Texts for people
//! are one text or one per language ([`Text`]). The UI knows two more
//! kinds, `font` and `image`, for the theme editor only: no package
//! describes them.
//!
//! [`form`] reads a description and checks it: the form of each value, the
//! limits, each key once, and a default that keeps its field's rules. The
//! caller says which kinds a form may have there. Every value has its field
//! in an [`Invalid`], named as in the manifest
//! (`plugin.settings[2].options[0].value`).

use std::collections::{BTreeMap, BTreeSet};

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use serde_json::{Map, Number, Value};

use crate::extensions::{Invalid, Reason};
use crate::theme::{is_color, only_keys};

mod values;

pub use values::{ProblemCode, ValueProblem};

/// The most fields of a form, those of its groups included.
pub const MAX_FIELDS: usize = 32;

/// The most characters of a key (of a field or a group).
pub const MAX_KEY_CHARS: usize = 32;

/// The most characters of a label, and of a language's text in one.
pub const MAX_LABEL_CHARS: usize = 100;

/// The most characters of a help line, a placeholder or a unit, and of a
/// text field's default.
pub const MAX_TEXT_CHARS: usize = 500;

/// The most options of a choice.
pub const MAX_OPTIONS: usize = 50;

/// The most characters of a choice's value.
pub const MAX_OPTION_CHARS: usize = 40;

/// The largest `max_length` of a text or a secret.
pub const MAX_LENGTH: u32 = 10_000;

/// The most languages of a text given per language.
pub const MAX_LANGUAGES: usize = 20;

/// The keys every field may have, besides those of its kind
/// ([`FieldKind::own_keys`]).
pub const COMMON_KEYS: [&str; 6] = ["type", "key", "label", "help", "required", "placeholder"];

/// The keys of a group of fields.
pub const GROUP_KEYS: [&str; 5] = ["type", "key", "label", "help", "fields"];

/// The kind of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    /// A line of text.
    Text,
    /// A number, maybe within limits, of steps and with a unit.
    Number,
    /// One of a list of options.
    Choice,
    /// A hex colour, maybe partly transparent.
    Color,
    /// On or off.
    Switch,
    /// A password or key, never shown back.
    Secret,
}

impl FieldKind {
    pub const ALL: [FieldKind; 6] = [
        FieldKind::Text,
        FieldKind::Number,
        FieldKind::Choice,
        FieldKind::Color,
        FieldKind::Switch,
        FieldKind::Secret,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FieldKind::Text => "text",
            FieldKind::Number => "number",
            FieldKind::Choice => "choice",
            FieldKind::Color => "color",
            FieldKind::Switch => "switch",
            FieldKind::Secret => "secret",
        }
    }

    pub fn parse(text: &str) -> Option<FieldKind> {
        FieldKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }

    /// The keys a field of the kind has besides [`COMMON_KEYS`].
    pub fn own_keys(self) -> &'static [&'static str] {
        match self {
            FieldKind::Text => &["default", "max_length"],
            FieldKind::Number => &["default", "min", "max", "step", "unit"],
            FieldKind::Choice => &["default", "options"],
            FieldKind::Color => &["default", "alpha"],
            FieldKind::Switch => &["default"],
            FieldKind::Secret => &["max_length"],
        }
    }
}

/// A text for people: one for every language, or one per language code
/// (`{"de": "Tafel", "en": "Board"}`), shown in the UI's language, else in
/// English, else in any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = FormText))]
#[serde(untagged)]
pub enum Text {
    One(String),
    PerLanguage(BTreeMap<String, String>),
}

/// An option of a choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChoiceOption {
    pub value: String,
    pub label: Text,
}

/// What a field of each kind adds to the common part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldType {
    Text {
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max_length: Option<u32>,
    },
    Number {
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<Number>,
        #[serde(skip_serializing_if = "Option::is_none")]
        min: Option<Number>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max: Option<Number>,
        /// The value is `min` (or 0) plus a whole number of steps.
        #[serde(skip_serializing_if = "Option::is_none")]
        step: Option<Number>,
        #[serde(skip_serializing_if = "Option::is_none")]
        unit: Option<Text>,
    },
    Choice {
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<String>,
        options: Vec<ChoiceOption>,
    },
    Color {
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<String>,
        /// May be partly transparent (`#rrggbbaa`).
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        alpha: bool,
    },
    Switch {
        /// Off unless given.
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<bool>,
    },
    Secret {
        #[serde(skip_serializing_if = "Option::is_none")]
        max_length: Option<u32>,
    },
}

impl FieldType {
    pub fn kind(&self) -> FieldKind {
        match self {
            FieldType::Text { .. } => FieldKind::Text,
            FieldType::Number { .. } => FieldKind::Number,
            FieldType::Choice { .. } => FieldKind::Choice,
            FieldType::Color { .. } => FieldKind::Color,
            FieldType::Switch { .. } => FieldKind::Switch,
            FieldType::Secret { .. } => FieldKind::Secret,
        }
    }
}

/// A field of a form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Field {
    /// Where its value goes.
    pub key: String,
    pub label: Text,
    /// A line below the field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<Text>,
    /// The field may not be left empty.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    /// What the empty field shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<Text>,
    #[serde(flatten)]
    pub kind: FieldType,
}

/// Fields under a heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub key: String,
    pub label: Text,
    pub help: Option<Text>,
    pub fields: Vec<Field>,
}

/// A field, or fields under a heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormEntry {
    Field(Field),
    Group(Group),
}

impl Serialize for FormEntry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            FormEntry::Field(field) => field.serialize(serializer),
            FormEntry::Group(group) => {
                let mut map = serializer.serialize_map(None)?;
                map.serialize_entry("type", "group")?;
                map.serialize_entry("key", &group.key)?;
                map.serialize_entry("label", &group.label)?;
                if let Some(help) = &group.help {
                    map.serialize_entry("help", help)?;
                }
                map.serialize_entry("fields", &group.fields)?;
                map.end()
            }
        }
    }
}

/// A form: its fields and groups of fields in their order; written as the
/// list it was read from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Form(pub Vec<FormEntry>);

impl Form {
    /// Every field, those of its groups in their place.
    pub fn fields(&self) -> impl Iterator<Item = &Field> {
        self.0.iter().flat_map(|entry| match entry {
            FormEntry::Field(field) => std::slice::from_ref(field).iter(),
            FormEntry::Group(group) => group.fields.iter(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn bad(field: &str, detail: impl Into<String>) -> Invalid {
    Invalid::new(Reason::BadValue, detail).with_field(field)
}

/// Whether `key` has the form of a key: a lowercase letter and up to
/// [`MAX_KEY_CHARS`]` - 1` of `a-z 0-9 _`.
pub fn is_key(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_lowercase())
        && key.len() <= MAX_KEY_CHARS
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Whether `code` has the form of a language's code: two or three
/// lowercase letters, maybe with a region or script (`pt-BR`).
fn is_language(code: &str) -> bool {
    let (language, rest) = match code.split_once('-') {
        Some((language, rest)) => (language, Some(rest)),
        None => (code, None),
    };
    (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_lowercase())
        && rest.is_none_or(|rest| {
            (2..=8).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

/// A text for people at `field`: one text or one per language, none
/// blank, each of at most `max` characters.
pub fn text(value: &Value, field: &str, max: usize) -> Result<Text, Invalid> {
    let fits = |text: &str| !text.trim().is_empty() && text.chars().count() <= max;
    let wrong = || {
        bad(
            field,
            format!(
                "{field} is no text of 1 to {max} characters, nor one per language ({{\"en\": …}})"
            ),
        )
    };
    match value {
        Value::String(one) if fits(one) => Ok(Text::One(one.clone())),
        Value::Object(map) if !map.is_empty() && map.len() <= MAX_LANGUAGES => {
            let mut texts = BTreeMap::new();
            for (language, text) in map {
                let at = format!("{field}.{language}");
                if !is_language(language) {
                    return Err(bad(
                        &at,
                        format!("{at}: {language:?} is no language's code such as en or pt-BR"),
                    ));
                }
                match text.as_str() {
                    Some(text) if fits(text) => {
                        texts.insert(language.clone(), text.to_owned());
                    }
                    _ => return Err(wrong().with_field(at)),
                }
            }
            Ok(Text::PerLanguage(texts))
        }
        _ => Err(wrong()),
    }
}

fn optional_text(
    map: &Map<String, Value>,
    at: &str,
    key: &str,
    max: usize,
) -> Result<Option<Text>, Invalid> {
    map.get(key)
        .map(|value| text(value, &format!("{at}.{key}"), max))
        .transpose()
}

fn length(map: &Map<String, Value>, at: &str) -> Result<Option<u32>, Invalid> {
    let Some(value) = map.get("max_length") else {
        return Ok(None);
    };
    let field = format!("{at}.max_length");
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| (1..=MAX_LENGTH).contains(n))
        .map(Some)
        .ok_or_else(|| {
            bad(
                &field,
                format!("{field} is no whole number from 1 to {MAX_LENGTH}"),
            )
        })
}

fn number(map: &Map<String, Value>, at: &str, key: &str) -> Result<Option<Number>, Invalid> {
    match map.get(key) {
        None => Ok(None),
        Some(Value::Number(number)) => Ok(Some(number.clone())),
        Some(_) => {
            let field = format!("{at}.{key}");
            Err(bad(&field, format!("{field} is no number")))
        }
    }
}

fn as_f64(number: &Option<Number>) -> Option<f64> {
    number.as_ref().and_then(Number::as_f64)
}

fn number_field(map: &Map<String, Value>, at: &str) -> Result<FieldType, Invalid> {
    let default = number(map, at, "default")?;
    let min = number(map, at, "min")?;
    let max = number(map, at, "max")?;
    let step = number(map, at, "step")?;
    let unit = optional_text(map, at, "unit", MAX_LABEL_CHARS)?;
    if let (Some(low), Some(high)) = (as_f64(&min), as_f64(&max))
        && low > high
    {
        let field = format!("{at}.max");
        return Err(bad(&field, format!("{field} is below the min")));
    }
    if as_f64(&step).is_some_and(|step| step <= 0.0) {
        let field = format!("{at}.step");
        return Err(bad(&field, format!("{field} is not above 0")));
    }
    if let Some(value) = as_f64(&default) {
        let field = format!("{at}.default");
        let below = as_f64(&min).is_some_and(|low| value < low);
        let above = as_f64(&max).is_some_and(|high| value > high);
        if below || above {
            return Err(bad(&field, format!("{field} is out of min and max")));
        }
        if let Some(step) = as_f64(&step) {
            let steps = (value - as_f64(&min).unwrap_or(0.0)) / step;
            if (steps - steps.round()).abs() >= 1e-9 {
                return Err(bad(
                    &field,
                    format!("{field} is not min (or 0) plus a whole number of steps"),
                ));
            }
        }
    }
    Ok(FieldType::Number {
        default,
        min,
        max,
        step,
        unit,
    })
}

fn choice_field(map: &Map<String, Value>, at: &str) -> Result<FieldType, Invalid> {
    let field = format!("{at}.options");
    let list = map
        .get("options")
        .and_then(Value::as_array)
        .filter(|list| (1..=MAX_OPTIONS).contains(&list.len()))
        .ok_or_else(|| {
            bad(
                &field,
                format!("{field} is no list of 1 to {MAX_OPTIONS} options"),
            )
        })?;
    let mut options = Vec::with_capacity(list.len());
    let mut values = BTreeSet::new();
    for (index, option) in list.iter().enumerate() {
        let at = format!("{field}[{index}]");
        let option_map = option
            .as_object()
            .ok_or_else(|| bad(&at, format!("{at} is not an object")))?;
        only_keys(option_map, &at, &["value", "label"])?;
        let value_field = format!("{at}.value");
        let value = option_map
            .get("value")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty() && value.chars().count() <= MAX_OPTION_CHARS)
            .ok_or_else(|| {
                bad(
                    &value_field,
                    format!("{value_field} is no text of 1 to {MAX_OPTION_CHARS} characters"),
                )
            })?;
        if !values.insert(value) {
            return Err(bad(
                &value_field,
                format!("{value_field}: {value:?} is an option twice"),
            ));
        }
        let label = text(
            option_map.get("label").unwrap_or(&Value::Null),
            &format!("{at}.label"),
            MAX_LABEL_CHARS,
        )?;
        options.push(ChoiceOption {
            value: value.to_owned(),
            label,
        });
    }
    let default = match map.get("default") {
        None => None,
        Some(Value::String(value)) if values.contains(value.as_str()) => Some(value.clone()),
        Some(_) => {
            let field = format!("{at}.default");
            return Err(bad(&field, format!("{field} is none of the options")));
        }
    };
    Ok(FieldType::Choice { default, options })
}

fn text_field(map: &Map<String, Value>, at: &str) -> Result<FieldType, Invalid> {
    let max_length = length(map, at)?;
    let default = match map.get("default") {
        None => None,
        Some(Value::String(text))
            if text.chars().count() <= max_length.map_or(MAX_TEXT_CHARS, |n| n as usize) =>
        {
            Some(text.clone())
        }
        Some(_) => {
            let field = format!("{at}.default");
            return Err(bad(
                &field,
                format!("{field} is no text within its max_length (at most {MAX_TEXT_CHARS})"),
            ));
        }
    };
    Ok(FieldType::Text {
        default,
        max_length,
    })
}

fn flag(map: &Map<String, Value>, at: &str, key: &str) -> Result<Option<bool>, Invalid> {
    match map.get(key) {
        None => Ok(None),
        Some(Value::Bool(on)) => Ok(Some(*on)),
        Some(_) => {
            let field = format!("{at}.{key}");
            Err(bad(&field, format!("{field} is neither true nor false")))
        }
    }
}

fn color_field(map: &Map<String, Value>, at: &str) -> Result<FieldType, Invalid> {
    let alpha = flag(map, at, "alpha")?.unwrap_or(false);
    let default = match map.get("default") {
        None => None,
        Some(Value::String(color)) if is_color(color) && (alpha || color.len() != 9) => {
            Some(color.clone())
        }
        Some(_) => {
            let field = format!("{at}.default");
            return Err(Invalid::new(
                Reason::BadColor,
                format!("{field} is no colour in hex (#rrggbbaa only with alpha)"),
            )
            .with_field(field));
        }
    };
    Ok(FieldType::Color { default, alpha })
}

fn the_key(map: &Map<String, Value>, at: &str) -> Result<String, Invalid> {
    let field = format!("{at}.key");
    map.get("key")
        .and_then(Value::as_str)
        .filter(|key| is_key(key))
        .map(str::to_owned)
        .ok_or_else(|| {
            bad(
                &field,
                format!(
                    "{field} is no key: a lowercase letter and up to {} of a-z, 0-9 and _",
                    MAX_KEY_CHARS - 1
                ),
            )
        })
}

fn field(value: &Value, at: &str, kinds: &[FieldKind]) -> Result<Field, Invalid> {
    let map = value
        .as_object()
        .ok_or_else(|| bad(at, format!("{at} is not an object")))?;
    let type_field = format!("{at}.type");
    let kind = map
        .get("type")
        .and_then(Value::as_str)
        .and_then(FieldKind::parse)
        .filter(|kind| kinds.contains(kind))
        .ok_or_else(|| {
            let names: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
            bad(
                &type_field,
                format!(
                    "{type_field} is none of the kinds a field may have here: {}",
                    names.join(", ")
                ),
            )
        })?;
    let mut keys = COMMON_KEYS.to_vec();
    keys.extend_from_slice(kind.own_keys());
    only_keys(map, at, &keys)?;
    let key = the_key(map, at)?;
    let label = text(
        map.get("label").unwrap_or(&Value::Null),
        &format!("{at}.label"),
        MAX_LABEL_CHARS,
    )?;
    let help = optional_text(map, at, "help", MAX_TEXT_CHARS)?;
    let placeholder = optional_text(map, at, "placeholder", MAX_TEXT_CHARS)?;
    let required = flag(map, at, "required")?.unwrap_or(false);
    let kind = match kind {
        FieldKind::Text => text_field(map, at)?,
        FieldKind::Number => number_field(map, at)?,
        FieldKind::Choice => choice_field(map, at)?,
        FieldKind::Color => color_field(map, at)?,
        FieldKind::Switch => FieldType::Switch {
            default: flag(map, at, "default")?,
        },
        FieldKind::Secret => FieldType::Secret {
            max_length: length(map, at)?,
        },
    };
    Ok(Field {
        key,
        label,
        help,
        required,
        placeholder,
        kind,
    })
}

/// Reads the form at `at` (a list of fields and groups of fields, none
/// within another group) whose fields may be of `kinds` only: each value
/// of its form, at most [`MAX_FIELDS`] fields, each key (of a field or a
/// group) once.
pub fn form(value: &Value, at: &str, kinds: &[FieldKind]) -> Result<Form, Invalid> {
    let list = value
        .as_array()
        .ok_or_else(|| bad(at, format!("{at} is no list of fields")))?;
    let mut entries = Vec::with_capacity(list.len());
    let mut keys = BTreeSet::new();
    let mut count = 0;
    let mut once = |key: &str, at: &str| -> Result<(), Invalid> {
        if keys.insert(key.to_owned()) {
            Ok(())
        } else {
            let field = format!("{at}.key");
            Err(bad(&field, format!("{field}: {key:?} is a key twice")))
        }
    };
    for (index, entry) in list.iter().enumerate() {
        let at = format!("{at}[{index}]");
        if entry.get("type").and_then(Value::as_str) != Some("group") {
            let field = field(entry, &at, kinds)?;
            once(&field.key, &at)?;
            count += 1;
            entries.push(FormEntry::Field(field));
            continue;
        }
        let map = entry.as_object().expect("has a type");
        only_keys(map, &at, &GROUP_KEYS)?;
        let key = the_key(map, &at)?;
        once(&key, &at)?;
        let label = text(
            map.get("label").unwrap_or(&Value::Null),
            &format!("{at}.label"),
            MAX_LABEL_CHARS,
        )?;
        let help = optional_text(map, &at, "help", MAX_TEXT_CHARS)?;
        let fields_at = format!("{at}.fields");
        let fields = map
            .get("fields")
            .and_then(Value::as_array)
            .ok_or_else(|| bad(&fields_at, format!("{fields_at} is no list of fields")))?;
        let mut group = Group {
            key,
            label,
            help,
            fields: Vec::with_capacity(fields.len()),
        };
        for (index, value) in fields.iter().enumerate() {
            let at = format!("{fields_at}[{index}]");
            let field = field(value, &at, kinds)?;
            once(&field.key, &at)?;
            count += 1;
            group.fields.push(field);
        }
        entries.push(FormEntry::Group(group));
    }
    if count > MAX_FIELDS {
        return Err(bad(at, format!("{at} has more than {MAX_FIELDS} fields")));
    }
    Ok(Form(entries))
}

/// How the service's OpenAPI specification describes a form: a list of
/// fields and groups as `described.ts` types them, which the UI takes as
/// its `FormDescription`.
#[cfg(feature = "openapi")]
mod openapi {
    use std::borrow::Cow;

    use utoipa::openapi::RefOr;
    use utoipa::openapi::schema::{ArrayBuilder, ObjectBuilder, Schema, Type};

    use super::Form;

    impl utoipa::PartialSchema for Form {
        fn schema() -> RefOr<Schema> {
            let entry = ObjectBuilder::new()
                .schema_type(Type::Object)
                .property("type", ObjectBuilder::new().schema_type(Type::String))
                .required("type")
                .property("key", ObjectBuilder::new().schema_type(Type::String))
                .required("key")
                .additional_properties(Some(
                    utoipa::openapi::schema::AdditionalProperties::FreeForm(true),
                ))
                .description(Some(
                    "A field (`type` its kind: `text`, `number`, `choice`, `color`, `switch`, \
                     with `key`, `label` and the keys of its kind) or a group of fields \
                     (`type` `group`, with `fields`)",
                ))
                .build();
            ArrayBuilder::new()
                .items(entry)
                .description(Some(
                    "A form a package describes: fields and groups of fields in their order, \
                     as the handbook's page on the plugin format describes them",
                ))
                .into()
        }
    }

    impl utoipa::ToSchema for Form {
        fn name() -> Cow<'static, str> {
            Cow::Borrowed("FormDescription")
        }
    }
}

#[cfg(test)]
mod tests;
