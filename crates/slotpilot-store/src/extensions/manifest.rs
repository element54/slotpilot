//! The manifest of a package, `extension.json`: its kinds of parts, reading
//! and writing it, and the ids of packages and parts.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value};

use super::error::{Invalid, Reason};
use super::{
    EXTENSION_API, EXTENSION_FORMAT, MANIFEST_FILE, MAX_AUTHOR_CHARS, MAX_DESCRIPTION_CHARS,
    MAX_ID_CHARS, MAX_MANIFEST_BYTES, MAX_NAME_CHARS, MAX_PARTS, MAX_VERSION_CHARS,
};
use crate::certificate_file::{self, CertificateFile};
use crate::layout_file::{self, LayoutFile};
use crate::plugin_file::{self, PluginFile};
use crate::theme::{self, FileUse, ThemeFile};

/// What a part of a package is: a package lists its parts by kind, under
/// the kind's list ([`Kind::list`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Colours, fonts, a logo and a background image.
    Theme,
    /// A race view of its own: blocks placed on a grid.
    Layout,
    /// Race views and blocks of its own, in JavaScript; run only once the
    /// package's plugins are approved.
    Plugin,
    /// A certificate design: a page with fields placed on it.
    Certificate,
}

impl Kind {
    /// Every kind, in the order a manifest lists them.
    pub const ALL: [Kind; 4] = [Kind::Theme, Kind::Layout, Kind::Certificate, Kind::Plugin];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Theme => "theme",
            Kind::Layout => "layout",
            Kind::Plugin => "plugin",
            Kind::Certificate => "certificate",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    /// The key of the manifest that lists the parts of the kind.
    pub fn list(self) -> &'static str {
        match self {
            Kind::Theme => "themes",
            Kind::Layout => "layouts",
            Kind::Plugin => "plugins",
            Kind::Certificate => "certificates",
        }
    }

    /// Whether a part of the kind can be switched off and on
    /// ([`Extensions::set_enabled`](super::Extensions::set_enabled)): a
    /// layout and a plugin. Both are on while the service keeps nothing of
    /// them; a plugin runs only once its package's plugins are approved too
    /// ([`Extensions::set_plugins_approved`](super::Extensions::set_plugins_approved)).
    pub fn is_switchable(self) -> bool {
        matches!(self, Kind::Layout | Kind::Plugin)
    }

    /// The field a part's own reader ([`ThemeFile::from_value`],
    /// [`LayoutFile::from_value`], …) names its values under: nothing for
    /// a theme (`dark.accent`), else the kind (`layout.variants…`). The
    /// editors name fields so.
    fn reader_prefix(self) -> &'static str {
        match self {
            Kind::Theme => "",
            other => other.as_str(),
        }
    }
}

/// The field of a manifest that `field`, as the reader of a part of the
/// kind `kind` names it, is for the part at `index` of its list:
/// `dark.accent` of the first theme is `themes[0].dark.accent`,
/// `layout.variants.wide` of the second layout `layouts[1].variants.wide`.
pub fn manifest_field(kind: Kind, index: usize, field: &str) -> String {
    let at = format!("{}[{index}]", kind.list());
    let rest = match kind {
        Kind::Theme if field == "theme" => "",
        Kind::Theme => field,
        other => field
            .strip_prefix(other.as_str())
            .filter(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
            .unwrap_or(field),
    };
    if rest.is_empty() {
        at
    } else if rest.starts_with(['.', '[']) {
        format!("{at}{rest}")
    } else {
        format!("{at}.{rest}")
    }
}

/// The field a part's reader would name for `field` of a manifest, of a
/// part of any list: the way back from [`manifest_field`], for the
/// editors (`themes[0].dark.accent` is `dark.accent`,
/// `layouts[0].variants.wide` `layout.variants.wide`). Another field stays
/// as it is.
pub fn reader_field(field: &str) -> String {
    for kind in Kind::ALL {
        let Some(rest) = field
            .strip_prefix(kind.list())
            .and_then(|rest| rest.strip_prefix('['))
        else {
            continue;
        };
        let Some((index, rest)) = rest.split_once(']') else {
            continue;
        };
        if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let prefix = kind.reader_prefix();
        return match (prefix, rest.strip_prefix('.')) {
            ("", Some(rest)) => rest.to_owned(),
            ("", None) if rest.is_empty() => kind.as_str().to_owned(),
            ("", None) => rest.to_owned(),
            (prefix, _) => format!("{prefix}{rest}"),
        };
    }
    field.to_owned()
}

/// A part of a package: its id within the package, its name and what it
/// carries. In the manifest it is one object of its kind's list, the id
/// and the name beside the part's own values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part<T> {
    /// 1 to [`MAX_ID_CHARS`] of `a-z 0-9 -`, as a package's id; given once
    /// in the package, across all its lists. The part's id everywhere else
    /// is `<package id>/<this id>` ([`part_id`]).
    pub id: String,
    /// 1 to [`MAX_NAME_CHARS`] characters, not blank.
    pub name: String,
    #[serde(flatten)]
    pub content: T,
}

impl<T> Part<T> {
    pub fn new(id: impl Into<String>, name: impl Into<String>, content: T) -> Part<T> {
        Part {
            id: id.into(),
            name: name.into(),
            content,
        }
    }
}

/// A package's manifest, `extension.json`: what the package says of
/// itself, and its parts listed by kind, at least one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Manifest {
    /// The version of the extension interface it was made for; after
    /// reading always [`EXTENSION_API`], as older ones are brought up to
    /// date.
    pub api: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub themes: Vec<Part<ThemeFile>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<Part<LayoutFile>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub certificates: Vec<Part<CertificateFile>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<Part<PluginFile>>,
}

#[derive(Serialize)]
struct Written<'a> {
    format: &'static str,
    #[serde(flatten)]
    manifest: &'a Manifest,
}

/// A part as a package lists it: its kind, its id within the package and
/// its name. Of a package with a problem as far as its manifest can be
/// read ([`Header`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartHeader {
    pub kind: Kind,
    pub id: String,
    pub name: Option<String>,
}

/// What a manifest says about itself, read leniently: for listing a
/// package that has a problem.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Header {
    pub api: Option<u32>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    /// The parts whose id can be read, each once.
    pub parts: Vec<PartHeader>,
}

impl Header {
    pub(super) fn peek(value: &Value) -> Header {
        let text =
            |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let mut parts: Vec<PartHeader> = Vec::new();
        for kind in Kind::ALL {
            for part in value
                .get(kind.list())
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(id) = text(part, "id").filter(|id| is_valid_id(id)) else {
                    continue;
                };
                if parts.iter().all(|known| known.id != id) {
                    parts.push(PartHeader {
                        kind,
                        id,
                        name: text(part, "name"),
                    });
                }
            }
        }
        Header {
            api: value
                .get("api")
                .and_then(Value::as_u64)
                .and_then(|api| u32::try_from(api).ok()),
            name: text(value, "name"),
            version: text(value, "version"),
            author: text(value, "author"),
            description: text(value, "description"),
            parts,
        }
    }
}

/// The manifest of the package in the folder `path` as JSON, read
/// leniently: `None` if it cannot be read.
pub(super) fn manifest_value(path: &Path) -> Option<Value> {
    let file = File::open(path.join(MANIFEST_FILE)).ok()?;
    let mut text = String::new();
    file.take(MAX_MANIFEST_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    serde_json::from_str(&text).ok()
}

/// Whether `id` has the form of a package's id: 1 to [`MAX_ID_CHARS`] of
/// `a-z 0-9 -`, not starting with `-`. A part's id within its package has
/// the same form.
pub fn is_valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.len() <= MAX_ID_CHARS
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The id of the part `part` of the package `package` everywhere but in
/// its manifest: `<package>/<part>`.
pub fn part_id(package: &str, part: &str) -> String {
    format!("{package}/{part}")
}

/// The package's id and the part's id within it of the part id `id`
/// (`club/colours`); `None` for anything not of that form.
pub fn split_part_id(id: &str) -> Option<(&str, &str)> {
    id.split_once('/')
        .filter(|(package, part)| is_valid_id(package) && is_valid_id(part))
}

/// Whether `id` has the form of a part's id, `<package>/<part>`.
pub fn is_part_id(id: &str) -> bool {
    split_part_id(id).is_some()
}

fn bad_manifest(field: &str, detail: impl Into<String>) -> Invalid {
    Invalid::new(Reason::BadManifest, detail).with_field(field)
}

fn text_field(
    map: &Map<String, Value>,
    key: &str,
    max: usize,
    required: bool,
) -> Result<Option<String>, Invalid> {
    text_at(map, key, key, max, required)
}

/// The text `key` of `map`, named `field` when refused.
fn text_at(
    map: &Map<String, Value>,
    key: &str,
    field: &str,
    max: usize,
    required: bool,
) -> Result<Option<String>, Invalid> {
    match map.get(key) {
        None if required => Err(bad_manifest(field, format!("the manifest has no {field}"))),
        None => Ok(None),
        Some(Value::String(text)) if text.chars().count() <= max => {
            if required && text.trim().is_empty() {
                Err(bad_manifest(field, format!("{field} is empty")))
            } else {
                Ok(Some(text.clone()))
            }
        }
        Some(_) => Err(bad_manifest(
            field,
            format!("{field} is no text of at most {max} characters"),
        )),
    }
}

fn is_version(version: &str) -> bool {
    let mut chars = version.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && version.chars().count() <= MAX_VERSION_CHARS
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'))
}

/// The keys of a manifest besides the lists of parts.
const MANIFEST_KEYS: [&str; 8] = [
    "format",
    "api",
    "id",
    "name",
    "version",
    "author",
    "description",
    "license",
];

/// Reads the parts of the kind `kind` from its list `list` of a manifest
/// of the interface `api`, each by `read` after its id and name are taken
/// off; `ids` are the ids of the parts read so far, each given once.
fn read_parts<T>(
    list: Option<&Value>,
    kind: Kind,
    api: u32,
    ids: &mut Vec<String>,
    read: impl Fn(&Value) -> Result<T, Invalid>,
) -> Result<Vec<Part<T>>, Invalid> {
    let Some(list) = list else {
        return Ok(Vec::new());
    };
    let key = kind.list();
    let Value::Array(items) = list else {
        return Err(bad_manifest(key, format!("{key} is no list")));
    };
    if items.len() > MAX_PARTS {
        return Err(Invalid::new(
            Reason::BadValue,
            format!("{key} lists more than {MAX_PARTS} parts"),
        )
        .with_field(key));
    }
    let mut parts = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let at = format!("{key}[{index}]");
        let Value::Object(map) = item else {
            return Err(bad_manifest(&at, format!("{at} is no object")));
        };
        let id_field = format!("{at}.id");
        let id = map.get("id").and_then(Value::as_str).unwrap_or_default();
        if !is_valid_id(id) {
            return Err(Invalid::new(
                Reason::BadId,
                format!(
                    "the id {id:?} of {at} is not 1 to {MAX_ID_CHARS} of a-z, 0-9 and -, starting with a letter or digit"
                ),
            )
            .with_field(id_field));
        }
        if ids.iter().any(|known| known == id) {
            return Err(Invalid::new(
                Reason::BadId,
                format!("the id {id:?} of {at} is given to another part of the package"),
            )
            .with_field(id_field));
        }
        ids.push(id.to_owned());
        let name_field = format!("{at}.name");
        let name = text_at(map, "name", &name_field, MAX_NAME_CHARS, true)?.unwrap_or_default();
        let mut content = map.clone();
        content.remove("id");
        content.remove("name");
        let content = migrate_part(kind, api, Value::Object(content));
        let content = read(&content).map_err(|invalid| {
            let field = invalid.field.clone().unwrap_or_default();
            Invalid {
                field: Some(manifest_field(kind, index, &field)),
                ..invalid
            }
        })?;
        parts.push(Part {
            id: id.to_owned(),
            name,
            content,
        });
    }
    Ok(parts)
}

/// The values of the first part of the kind `kind` of the manifest
/// `manifest` as JSON, without its id and name: what the part's reader
/// takes ([`ThemeFile::from_value`], …). `None` if it lists none.
pub fn first_part(manifest: &Value, kind: Kind) -> Option<Value> {
    let mut part = manifest.get(kind.list())?.as_array()?.first()?.clone();
    let map = part.as_object_mut()?;
    map.remove("id");
    map.remove("name");
    Some(part)
}

/// A part of the kind `kind` written for the interface `api`, brought up
/// to date.
fn migrate_part(kind: Kind, api: u32, part: Value) -> Value {
    match kind {
        Kind::Theme => theme::migrate(api, part),
        Kind::Layout => layout_file::migrate(api, part),
        Kind::Certificate => certificate_file::migrate(api, part),
        Kind::Plugin => plugin_file::migrate(api, part),
    }
}

impl Manifest {
    /// Reads and checks a manifest: its format, version of the interface
    /// (an older one brought up to date), values and parts. Whether the
    /// files it names are in the package is checked with the package.
    pub fn from_json(text: &str) -> Result<Manifest, Invalid> {
        let value: Value = serde_json::from_str(text).map_err(|error| {
            Invalid::new(
                Reason::BadManifest,
                format!("{MANIFEST_FILE} is no JSON: {error}"),
            )
        })?;
        Manifest::from_value(value)
    }

    /// As [`from_json`](Self::from_json), from JSON already read.
    pub fn from_value(value: Value) -> Result<Manifest, Invalid> {
        let Value::Object(map) = value else {
            return Err(bad_manifest("", format!("{MANIFEST_FILE} is no object")));
        };
        let format = map.get("format").and_then(Value::as_str);
        if format != Some(EXTENSION_FORMAT) {
            return Err(Invalid::new(
                Reason::WrongFormat,
                format!("not a SlotPilot extension (format {format:?})"),
            )
            .with_field("format"));
        }
        let api = map
            .get("api")
            .and_then(Value::as_u64)
            .and_then(|api| u32::try_from(api).ok())
            .filter(|api| *api >= 1)
            .ok_or_else(|| bad_manifest("api", "api is no whole number from 1"))?;
        let has_plugins = map
            .get(Kind::Plugin.list())
            .and_then(Value::as_array)
            .is_some_and(|plugins| !plugins.is_empty());
        if has_plugins && api != EXTENSION_API {
            return Err(Invalid::new(
                Reason::ApiMismatch,
                format!(
                    "plugins made for the extension interface {api}; this SlotPilot runs plugins of {EXTENSION_API} only"
                ),
            )
            .with_field("api"));
        }
        if api > EXTENSION_API {
            return Err(Invalid::new(
                Reason::ApiTooNew,
                format!(
                    "made for a newer SlotPilot (extension interface {api}, this one has {EXTENSION_API})"
                ),
            )
            .with_field("api"));
        }
        if map.contains_key("kind") {
            return Err(bad_manifest(
                "kind",
                "a manifest of an older format: a package lists its parts by kind (themes, \
                 layouts, certificates, plugins), each with its id and name",
            ));
        }
        for (key, value) in &map {
            if MANIFEST_KEYS.contains(&key.as_str())
                || Kind::ALL.iter().any(|kind| kind.list() == key)
            {
                continue;
            }
            // A list of objects: parts of a kind a later version knows.
            let parts = value
                .as_array()
                .is_some_and(|items| items.iter().all(Value::is_object));
            return Err(if parts {
                Invalid::new(
                    Reason::KindUnsupported,
                    format!("parts listed as {key:?} are not supported by this version"),
                )
            } else {
                Invalid::new(
                    Reason::UnknownValue,
                    format!("{key} has no place in the manifest"),
                )
            }
            .with_field(key.clone()));
        }
        let id = map.get("id").and_then(Value::as_str).unwrap_or_default();
        if !is_valid_id(id) {
            return Err(Invalid::new(
                Reason::BadId,
                format!(
                    "the id {id:?} is not 1 to {MAX_ID_CHARS} of a-z, 0-9 and -, starting with a letter or digit"
                ),
            )
            .with_field("id"));
        }
        let name = text_field(&map, "name", MAX_NAME_CHARS, true)?.unwrap_or_default();
        let version = text_field(&map, "version", MAX_VERSION_CHARS, true)?.unwrap_or_default();
        if !is_version(&version) {
            return Err(bad_manifest(
                "version",
                "the version is not of A-Z, a-z, 0-9, ., + and -",
            ));
        }
        let author = text_field(&map, "author", MAX_AUTHOR_CHARS, false)?;
        let description = text_field(&map, "description", MAX_DESCRIPTION_CHARS, false)?;
        let license = text_field(&map, "license", MAX_AUTHOR_CHARS, false)?;
        let none = Kind::ALL.iter().all(|kind| {
            map.get(kind.list())
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty)
        });
        let lists = Kind::ALL
            .iter()
            .all(|kind| map.get(kind.list()).is_none_or(Value::is_array));
        if none && lists {
            return Err(bad_manifest(
                "",
                "the package holds no part: it lists no theme, layout, certificate or plugin",
            ));
        }
        let mut ids = Vec::new();
        let themes = read_parts(
            map.get(Kind::Theme.list()),
            Kind::Theme,
            api,
            &mut ids,
            ThemeFile::from_value,
        )?;
        let layouts = read_parts(
            map.get(Kind::Layout.list()),
            Kind::Layout,
            api,
            &mut ids,
            LayoutFile::from_value,
        )?;
        let certificates = read_parts(
            map.get(Kind::Certificate.list()),
            Kind::Certificate,
            api,
            &mut ids,
            CertificateFile::from_value,
        )?;
        let plugins = read_parts(
            map.get(Kind::Plugin.list()),
            Kind::Plugin,
            api,
            &mut ids,
            PluginFile::from_value,
        )?;
        Ok(Manifest {
            api: EXTENSION_API,
            id: id.to_owned(),
            name,
            version,
            author,
            description,
            license,
            themes,
            layouts,
            certificates,
            plugins,
        })
    }

    /// The parts, each with its kind, id and name, in the order of the
    /// lists.
    pub fn parts(&self) -> Vec<PartHeader> {
        fn headers<T>(kind: Kind, parts: &[Part<T>]) -> impl Iterator<Item = PartHeader> + '_ {
            parts.iter().map(move |part| PartHeader {
                kind,
                id: part.id.clone(),
                name: Some(part.name.clone()),
            })
        }
        headers(Kind::Theme, &self.themes)
            .chain(headers(Kind::Layout, &self.layouts))
            .chain(headers(Kind::Certificate, &self.certificates))
            .chain(headers(Kind::Plugin, &self.plugins))
            .collect()
    }

    /// Whether the package holds a plugin, and so may hold code.
    pub fn has_plugins(&self) -> bool {
        !self.plugins.is_empty()
    }

    /// The theme with the id `part` within the package.
    pub fn theme(&self, part: &str) -> Option<&Part<ThemeFile>> {
        self.themes.iter().find(|theme| theme.id == part)
    }

    /// The layout with the id `part` within the package.
    pub fn layout(&self, part: &str) -> Option<&Part<LayoutFile>> {
        self.layouts.iter().find(|layout| layout.id == part)
    }

    /// The certificate design with the id `part` within the package.
    pub fn certificate(&self, part: &str) -> Option<&Part<CertificateFile>> {
        self.certificates.iter().find(|design| design.id == part)
    }

    /// The plugin with the id `part` within the package.
    pub fn plugin(&self, part: &str) -> Option<&Part<PluginFile>> {
        self.plugins.iter().find(|plugin| plugin.id == part)
    }

    /// The files the parts name, each with its field in the manifest
    /// (`themes[0].logo.dark`, `layouts[1].variants.wide.blocks[2].image`)
    /// and whether it must be a font (else an image, or a plugin's
    /// module).
    pub fn files(&self) -> Vec<FileUse> {
        fn of<T>(
            kind: Kind,
            parts: &[Part<T>],
            files: impl Fn(&T) -> Vec<FileUse>,
        ) -> Vec<FileUse> {
            parts
                .iter()
                .enumerate()
                .flat_map(|(index, part)| {
                    files(&part.content).into_iter().map(move |used| FileUse {
                        field: manifest_field(kind, index, &used.field),
                        ..used
                    })
                })
                .collect()
        }
        let mut uses = of(Kind::Theme, &self.themes, ThemeFile::files);
        uses.extend(of(Kind::Layout, &self.layouts, LayoutFile::files));
        uses.extend(of(
            Kind::Certificate,
            &self.certificates,
            CertificateFile::files,
        ));
        uses.extend(of(Kind::Plugin, &self.plugins, PluginFile::files));
        uses
    }

    /// The paths of the files the parts but the one with the id `part`
    /// name, each once, sorted: those that part may not put or delete.
    pub fn files_of_others(&self, part: &str) -> Vec<String> {
        let mut others = self.clone();
        others.themes.retain(|each| each.id != part);
        others.layouts.retain(|each| each.id != part);
        others.certificates.retain(|each| each.id != part);
        others.plugins.retain(|each| each.id != part);
        others
            .files()
            .into_iter()
            .map(|used| used.path)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// The manifest as JSON, as a package holds it.
    pub fn to_json(&self) -> String {
        let written = Written {
            format: EXTENSION_FORMAT,
            manifest: self,
        };
        let mut json = serde_json::to_string_pretty(&written).expect("a manifest is JSON");
        json.push('\n');
        json
    }
}
