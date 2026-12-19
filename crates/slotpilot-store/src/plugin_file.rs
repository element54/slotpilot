//! A plugin, a part of an extension package (an entry of the manifest's
//! `plugins`, [`PluginFile`]), and the rules it follows.
//!
//! A plugin brings race views and blocks of its own, each a JavaScript
//! module of the package that the browser loads ([`PluginView`],
//! [`PluginBlock`]), and settings of its own that an administrator fills
//! in (`settings`, a [`Form`]). It names the rights it needs (`role`), the
//! additions to the extension interface it needs (`features`), and the
//! addresses it sends HTTP requests to (`http`, [`HttpTarget`]).
//!
//! The format holds more than this version of SlotPilot runs: a plugin's
//! code in the service (`service`), a race format of its own (`format`),
//! HTTP targets, secret settings and rights beyond `read` belong to later
//! versions. A manifest that asks for any of them is refused with the
//! reason `feature_missing` and the field that asks, so that a plugin made
//! for a later version says why it does not load; once they come, they
//! come as additions to the same interface. A feature this version does
//! not have ([`FEATURES`]) is refused the same way.
//!
//! Every value has its field in an [`Invalid`], named as in the manifest
//! (`plugin.views[0].module`).

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::extensions::{FileKind, Invalid, Reason, file_kind_in, is_valid_id};
use crate::form::{self, FieldKind, Form, Text};
use crate::layout_file::MAX_GRID;
use crate::theme::{FileUse, invalid, join, object, only_keys};

mod http_target;

pub use http_target::{HttpTarget, TargetHost};

/// The additions to the extension interface this version has, which a
/// plugin may ask for in `features`: none yet, as version 1 is the first.
/// A later version that adds to the interface without breaking it names
/// each addition here (and the UI as `VIEW_FEATURES`).
pub const FEATURES: [&str; 0] = [];

/// The most views of a plugin.
pub const MAX_VIEWS: usize = 20;

/// The most blocks of a plugin.
pub const MAX_BLOCKS: usize = 40;

/// The most features a plugin asks for.
pub const MAX_FEATURES: usize = 32;

/// The most HTTP targets of a plugin.
pub const MAX_HTTP_TARGETS: usize = 16;

/// The most characters of a feature's name.
pub const MAX_FEATURE_CHARS: usize = 40;

/// The most characters of a view's or a block's title.
pub const MAX_TITLE_CHARS: usize = 60;

/// The most characters of a view's or a block's note.
pub const MAX_NOTE_CHARS: usize = 200;

/// The kinds of the plugin's own settings.
pub const SETTING_KINDS: [FieldKind; 5] = [
    FieldKind::Text,
    FieldKind::Number,
    FieldKind::Choice,
    FieldKind::Switch,
    FieldKind::Secret,
];

/// The kinds of the settings of a view or a block, as a display's link or
/// a layout gives them (the UI's `viewSettingKinds`).
pub const VIEW_SETTING_KINDS: [FieldKind; 5] = [
    FieldKind::Text,
    FieldKind::Number,
    FieldKind::Choice,
    FieldKind::Color,
    FieldKind::Switch,
];

/// Where in the manifest the plugin is.
const AT: &str = "plugin";

/// The keys of the plugin's part.
const KEYS: [&str; 8] = [
    "role", "features", "settings", "views", "blocks", "http", "service", "format",
];

/// The keys of a view.
const VIEW_KEYS: [&str; 7] = [
    "name", "title", "note", "module", "shape", "lanes", "settings",
];

/// The keys of a block.
const BLOCK_KEYS: [&str; 7] = [
    "name", "title", "note", "module", "size", "lanes", "settings",
];

/// The rights a plugin asks for, as an API token has them, from the least
/// to the most.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PluginRole))]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// What anyone sees without a login: the race and its events.
    #[default]
    Read,
    /// Race control's commands besides; for a later version.
    RaceControl,
    /// Shown as asked for; grants nothing beyond race control. For a later
    /// version.
    Admin,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Read, Role::RaceControl, Role::Admin];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Read => "read",
            Role::RaceControl => "race_control",
            Role::Admin => "admin",
        }
    }

    pub fn parse(text: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|role| role.as_str() == text)
    }
}

/// The shape of screen a view is made for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PluginViewShape))]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// A big screen across.
    #[default]
    Wide,
    /// A screen upright.
    Tall,
    /// A phone.
    Phone,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Wide, Shape::Tall, Shape::Phone];

    pub fn as_str(self) -> &'static str {
        match self {
            Shape::Wide => "wide",
            Shape::Tall => "tall",
            Shape::Phone => "phone",
        }
    }
}

/// A race view of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PluginView))]
pub struct PluginView {
    /// Its name within the plugin; `None` for the plugin's one view named
    /// after the package. See [`view_id`](Self::view_id).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false))]
    pub name: Option<String>,
    pub title: Text,
    /// A line on its tile in the chooser.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false))]
    pub note: Option<Text>,
    /// The JavaScript module of the package that mounts it.
    pub module: String,
    pub shape: Shape,
    /// Whether it shows lanes, and so follows the lanes a display shows.
    pub lanes: bool,
    /// Its own settings, as a link or a preset gives them.
    pub settings: Form,
}

impl PluginView {
    /// Its id among the race views: the plugin's id (`club/board`), or the
    /// plugin's id and its name (`club/board.split`).
    pub fn view_id(&self, plugin: &str) -> String {
        match &self.name {
            None => plugin.to_owned(),
            Some(name) => format!("{plugin}.{name}"),
        }
    }
}

/// The size of a block in cells of a layout's grid, columns then rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PluginBlockSize))]
pub struct BlockSize {
    /// The smallest field it fits in.
    #[cfg_attr(feature = "openapi", schema(schema_with = crate::layout_file::openapi::pair))]
    pub min: [u8; 2],
    /// The field it gets when placed.
    #[cfg_attr(feature = "openapi", schema(schema_with = crate::layout_file::openapi::pair))]
    pub preferred: [u8; 2],
}

impl Default for BlockSize {
    fn default() -> Self {
        BlockSize {
            min: [1, 1],
            preferred: [3, 2],
        }
    }
}

/// A block of a plugin, which a layout places by its type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PluginBlock))]
pub struct PluginBlock {
    /// Its name within the plugin. See [`block_type`](Self::block_type).
    pub name: String,
    pub title: Text,
    /// A line in the editor's palette.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false))]
    pub note: Option<Text>,
    /// The JavaScript module of the package that mounts it.
    pub module: String,
    pub size: BlockSize,
    /// Whether it shows lanes, and so follows the lanes a display shows.
    pub lanes: bool,
    /// Its own settings, as a layout gives them.
    pub settings: Form,
}

impl PluginBlock {
    /// Its type, as a layout names it: `<plugin id>.<name>`, the plugin's
    /// id `<package>/<part>` (`club/board.laps`).
    pub fn block_type(&self, plugin: &str) -> String {
        format!("{plugin}.{}", self.name)
    }
}

/// What a plugin of a package carries, beside its id and name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluginFile {
    /// The rights it asks for: [`Role::Read`] in this version.
    pub role: Role,
    /// The additions to the interface it needs, all of [`FEATURES`].
    pub features: Vec<String>,
    /// Its own settings, which an administrator fills in.
    pub settings: Form,
    pub views: Vec<PluginView>,
    pub blocks: Vec<PluginBlock>,
    /// The addresses it sends HTTP requests to: none in this version.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub http: Vec<HttpTarget>,
}

/// The rights a plugin asks for, as an administrator approves them with
/// its package ([`crate::extension_state`]): its role and the addresses it
/// sends HTTP requests to, as written. A later version of the package that
/// asks for more ([`beyond`](Self::beyond)) needs a new approval.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PluginRights {
    pub role: Role,
    pub http: Vec<String>,
}

/// What a plugin asks for beyond the rights approved
/// ([`PluginRights::beyond`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoreRights {
    /// Its role, if higher than the one approved.
    pub role: Option<Role>,
    /// Its HTTP targets that were not approved.
    pub http: Vec<String>,
}

impl PluginRights {
    /// The rights the `plugin` of a manifest (or as they are kept) asks
    /// for, read leniently, so that a plugin with a problem has them too:
    /// no role is `read`, a role not known counts as the most
    /// ([`Role::Admin`]); an HTTP target that is no text counts as its
    /// JSON, and `http` that is no list as one target.
    pub fn peek(plugin: &Value) -> PluginRights {
        let role = match plugin.get("role") {
            None => Role::default(),
            Some(role) => role.as_str().and_then(Role::parse).unwrap_or(Role::Admin),
        };
        let text = |value: &Value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let http = match plugin.get("http") {
            None => Vec::new(),
            Some(Value::Array(targets)) => targets.iter().map(text).collect(),
            Some(other) => vec![text(other)],
        };
        PluginRights { role, http }
    }

    /// What these rights ask for beyond `approved`: a higher role, HTTP
    /// targets it did not have; `None` if nothing.
    pub fn beyond(&self, approved: &PluginRights) -> Option<MoreRights> {
        let more = MoreRights {
            role: (self.role > approved.role).then_some(self.role),
            http: self
                .http
                .iter()
                .filter(|target| !approved.http.contains(target))
                .cloned()
                .collect(),
        };
        (more.role.is_some() || !more.http.is_empty()).then_some(more)
    }
}

/// Brings the `plugin` of a manifest written for an older `api` up to the
/// current one. Nothing has changed yet: version 1 is the first (and a
/// plugin loads only for its own version).
pub fn migrate(_api: u32, plugin: Value) -> Value {
    plugin
}

fn bad_value(field: &str, detail: impl Into<String>) -> Invalid {
    invalid(Reason::BadValue, field, detail)
}

/// The refusal of what a later version runs.
fn not_yet(field: &str, what: &str) -> Invalid {
    invalid(
        Reason::FeatureMissing,
        field,
        format!("{field}: this version of SlotPilot cannot do this yet ({what})"),
    )
}

fn list<'a>(map: &'a Map<String, Value>, key: &str, max: usize) -> Result<&'a [Value], Invalid> {
    match map.get(key) {
        None => Ok(&[]),
        Some(Value::Array(items)) if items.len() <= max => Ok(items),
        Some(_) => {
            let field = join(AT, key);
            Err(bad_value(
                &field,
                format!("{field} is no list of at most {max}"),
            ))
        }
    }
}

fn lanes(map: &Map<String, Value>, at: &str) -> Result<bool, Invalid> {
    match map.get("lanes") {
        None => Ok(false),
        Some(Value::Bool(lanes)) => Ok(*lanes),
        Some(_) => {
            let field = join(at, "lanes");
            Err(bad_value(
                &field,
                format!("{field} is neither true nor false"),
            ))
        }
    }
}

/// The path of a JavaScript module (`.js`, `.mjs`) of the package.
fn module(map: &Map<String, Value>, at: &str) -> Result<String, Invalid> {
    let field = join(at, "module");
    let path = map
        .get("module")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(Reason::BadPath, &field, format!("{field} is not a path")))?;
    crate::extensions::check_path(path).map_err(|error| error.with_field(&field))?;
    if file_kind_in(true, path) != Some(FileKind::Script) {
        return Err(Invalid::new(
            Reason::WrongFileKind,
            format!("{field}: {path} is no JavaScript module (.js, .mjs)"),
        )
        .with_file(path)
        .with_field(field));
    }
    Ok(path.to_owned())
}

fn title_and_note(map: &Map<String, Value>, at: &str) -> Result<(Text, Option<Text>), Invalid> {
    let title = form::text(
        map.get("title").unwrap_or(&Value::Null),
        &join(at, "title"),
        MAX_TITLE_CHARS,
    )?;
    let note = map
        .get("note")
        .map(|note| form::text(note, &join(at, "note"), MAX_NOTE_CHARS))
        .transpose()?;
    Ok((title, note))
}

fn own_settings(map: &Map<String, Value>, at: &str) -> Result<Form, Invalid> {
    map.get("settings")
        .map(|settings| form::form(settings, &join(at, "settings"), &VIEW_SETTING_KINDS))
        .transpose()
        .map(Option::unwrap_or_default)
}

/// Whether `name` has the form of a feature's name: a lowercase letter
/// and up to [`MAX_FEATURE_CHARS`]` - 1` of `a-z 0-9 _`.
pub fn is_feature(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.len() <= MAX_FEATURE_CHARS
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The name of a view or a block at `field`, of the form of a package's id.
fn name(value: &Value, field: &str) -> Result<String, Invalid> {
    value
        .as_str()
        .filter(|name| is_valid_id(name))
        .map(str::to_owned)
        .ok_or_else(|| {
            bad_value(
                field,
                format!(
                    "{field} is not 1 to 40 of a-z, 0-9 and -, starting with a letter or digit"
                ),
            )
        })
}

fn view(value: &Value, at: &str) -> Result<PluginView, Invalid> {
    let map = object(value, at)?;
    only_keys(map, at, &VIEW_KEYS)?;
    let name = map
        .get("name")
        .map(|value| name(value, &join(at, "name")))
        .transpose()?;
    let (title, note) = title_and_note(map, at)?;
    let module = module(map, at)?;
    let shape = match map.get("shape") {
        None => Shape::default(),
        Some(value) => Shape::ALL
            .into_iter()
            .find(|shape| value.as_str() == Some(shape.as_str()))
            .ok_or_else(|| {
                let field = join(at, "shape");
                bad_value(&field, format!("{field} is none of wide, tall and phone"))
            })?,
    };
    Ok(PluginView {
        name,
        title,
        note,
        module,
        shape,
        lanes: lanes(map, at)?,
        settings: own_settings(map, at)?,
    })
}

/// A size of a block at `field`: columns and rows, each from 1 to
/// [`MAX_GRID`].
fn cells(value: Option<&Value>, field: &str) -> Result<[u8; 2], Invalid> {
    let one = |value: &Value| {
        value
            .as_u64()
            .filter(|n| (1..=u64::from(MAX_GRID)).contains(n))
            .and_then(|n| u8::try_from(n).ok())
    };
    match value.and_then(Value::as_array).map(Vec::as_slice) {
        Some([columns, rows]) => one(columns).zip(one(rows)).map(|(c, r)| [c, r]),
        _ => None,
    }
    .ok_or_else(|| {
        bad_value(
            field,
            format!("{field} is no pair of columns and rows, each from 1 to {MAX_GRID}"),
        )
    })
}

fn block(value: &Value, at: &str) -> Result<PluginBlock, Invalid> {
    let map = object(value, at)?;
    only_keys(map, at, &BLOCK_KEYS)?;
    let name = name(map.get("name").unwrap_or(&Value::Null), &join(at, "name"))?;
    let (title, note) = title_and_note(map, at)?;
    let module = module(map, at)?;
    let size = match map.get("size") {
        None => BlockSize::default(),
        Some(value) => {
            let at = join(at, "size");
            let size_map = object(value, &at)?;
            only_keys(size_map, &at, &["min", "preferred"])?;
            let min = cells(size_map.get("min"), &join(&at, "min"))?;
            let preferred = cells(size_map.get("preferred"), &join(&at, "preferred"))?;
            if min[0] > preferred[0] || min[1] > preferred[1] {
                let field = join(&at, "preferred");
                return Err(bad_value(
                    &field,
                    format!("{field} is smaller than the min"),
                ));
            }
            BlockSize { min, preferred }
        }
    };
    Ok(PluginBlock {
        name,
        title,
        note,
        module,
        size,
        lanes: lanes(map, at)?,
        settings: own_settings(map, at)?,
    })
}

impl PluginFile {
    /// Reads and checks the `plugin` of a manifest: first the form of
    /// every value, then what this version cannot run yet
    /// (`feature_missing`), then that it brings a view or a block.
    pub fn from_value(value: &Value) -> Result<PluginFile, Invalid> {
        let map = value
            .as_object()
            .ok_or_else(|| invalid(Reason::BadManifest, AT, format!("{AT} is not an object")))?;
        only_keys(map, AT, &KEYS)?;
        let role = match map.get("role") {
            None => Role::default(),
            Some(value) => value.as_str().and_then(Role::parse).ok_or_else(|| {
                let field = join(AT, "role");
                bad_value(
                    &field,
                    format!("{field} is none of read, race_control and admin"),
                )
            })?,
        };
        let mut features = Vec::new();
        for (index, feature) in list(map, "features", MAX_FEATURES)?.iter().enumerate() {
            let field = format!("{AT}.features[{index}]");
            let feature = feature
                .as_str()
                .filter(|name| is_feature(name))
                .ok_or_else(|| {
                    bad_value(
                        &field,
                        format!(
                            "{field} is no feature's name: a lowercase letter and up to {} of a-z, 0-9 and _",
                            MAX_FEATURE_CHARS - 1
                        ),
                    )
                })?;
            features.push(feature.to_owned());
        }
        let settings = map
            .get("settings")
            .map(|settings| form::form(settings, &join(AT, "settings"), &SETTING_KINDS))
            .transpose()?
            .unwrap_or_default();
        let text_settings: BTreeSet<&str> = settings
            .fields()
            .filter(|field| field.kind.kind() == FieldKind::Text)
            .map(|field| field.key.as_str())
            .collect();
        let mut http = Vec::new();
        for (index, target) in list(map, "http", MAX_HTTP_TARGETS)?.iter().enumerate() {
            let field = format!("{AT}.http[{index}]");
            let text = target
                .as_str()
                .ok_or_else(|| bad_value(&field, format!("{field} is no address")))?;
            let target = HttpTarget::parse(text)
                .map_err(|why| bad_value(&field, format!("{field}: {text:?} {why}")))?;
            if let Some(key) = target.setting()
                && !text_settings.contains(key)
            {
                return Err(bad_value(
                    &field,
                    format!("{field}: {{{key}}} names no text setting of the plugin"),
                ));
            }
            http.push(target);
        }
        let mut views: Vec<PluginView> = Vec::new();
        for (index, value) in list(map, "views", MAX_VIEWS)?.iter().enumerate() {
            let at = format!("{AT}.views[{index}]");
            let view = view(value, &at)?;
            if views.iter().any(|other| other.name == view.name) {
                let field = join(&at, "name");
                return Err(bad_value(
                    &field,
                    format!(
                        "{field}: the plugin has a view of this name, or without a name, already"
                    ),
                ));
            }
            views.push(view);
        }
        let mut blocks: Vec<PluginBlock> = Vec::new();
        for (index, value) in list(map, "blocks", MAX_BLOCKS)?.iter().enumerate() {
            let at = format!("{AT}.blocks[{index}]");
            let block = block(value, &at)?;
            if blocks.iter().any(|other| other.name == block.name) {
                let field = join(&at, "name");
                return Err(bad_value(
                    &field,
                    format!("{field}: the plugin has a block of this name already"),
                ));
            }
            blocks.push(block);
        }

        // What a later version runs.
        if map.contains_key("service") {
            return Err(not_yet(&join(AT, "service"), "code in the service"));
        }
        if map.contains_key("format") {
            return Err(not_yet(&join(AT, "format"), "a race format of its own"));
        }
        if role != Role::Read {
            return Err(not_yet(
                &join(AT, "role"),
                "a plugin gets no rights beyond read",
            ));
        }
        if !http.is_empty() {
            return Err(not_yet(&format!("{AT}.http[0]"), "HTTP requests"));
        }
        if let Some(index) = settings_index(map, FieldKind::Secret) {
            return Err(not_yet(&index, "secret settings"));
        }
        if let Some(index) = features
            .iter()
            .position(|feature| !FEATURES.contains(&feature.as_str()))
        {
            let field = format!("{AT}.features[{index}]");
            return Err(not_yet(
                &field,
                &format!("it has no feature {:?}", features[index]),
            ));
        }

        if views.is_empty() && blocks.is_empty() {
            return Err(bad_value(AT, "a plugin brings at least one view or block"));
        }
        Ok(PluginFile {
            role,
            features,
            settings,
            views,
            blocks,
            http,
        })
    }

    /// The modules the views and blocks name, each with its field.
    pub fn files(&self) -> Vec<FileUse> {
        let views = self.views.iter().enumerate().map(|(index, view)| FileUse {
            field: format!("{AT}.views[{index}].module"),
            path: view.module.clone(),
            font: false,
        });
        let blocks = self
            .blocks
            .iter()
            .enumerate()
            .map(|(index, block)| FileUse {
                field: format!("{AT}.blocks[{index}].module"),
                path: block.module.clone(),
                font: false,
            });
        views.chain(blocks).collect()
    }
}

/// The field of the first setting of `kind` in the plugin's own settings
/// (`plugin.settings[2]`, `plugin.settings[1].fields[0]`), as written.
fn settings_index(map: &Map<String, Value>, kind: FieldKind) -> Option<String> {
    let is_kind = |value: &Value| value.get("type").and_then(Value::as_str) == Some(kind.as_str());
    let entries = map.get("settings")?.as_array()?;
    entries.iter().enumerate().find_map(|(index, entry)| {
        let at = format!("{AT}.settings[{index}]");
        if is_kind(entry) {
            return Some(at);
        }
        entry
            .get("fields")?
            .as_array()?
            .iter()
            .position(is_kind)
            .map(|inner| format!("{at}.fields[{inner}]"))
    })
}

#[cfg(test)]
mod tests;
