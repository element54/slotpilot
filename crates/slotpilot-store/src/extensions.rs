//! Extension packages in the data folder: `extensions/<id>/`, each with
//! its manifest `extension.json` ([`Manifest`]) and the files it names.
//!
//! A package holds parts, listed by kind ([`Kind`], [`Part`]): themes
//! ([`crate::theme`]), layouts ([`crate::layout_file`]), certificate
//! designs ([`crate::certificate_file`]) and plugins
//! ([`crate::plugin_file`]), any mix, at least one. A part has an id
//! within its package; everywhere else it is `<package>/<part>`
//! ([`part_id`]). The themes built into the program keep their short ids.
//!
//! Every package is checked by the same rules wherever it comes from
//! ([`check_package`]): a ZIP archive imported, a folder copied in by hand
//! or one built into the program ([`crate::builtin_themes`]). A package that
//! breaks one is listed with its problem ([`Invalid`], a machine-readable
//! [`Reason`]) and not loaded. The rules:
//!
//! - at most [`MAX_FILES`] files, [`MAX_UNPACKED_BYTES`] together;
//! - paths of at most [`MAX_PATH_DEPTH`] parts and [`MAX_PATH_CHARS`]
//!   characters, each part of `A-Z a-z 0-9 . _ -` and not starting with a
//!   dot; no two paths that differ only in case; no links;
//! - only the manifest, fonts (`.woff2 .woff .ttf .otf`, at most
//!   [`MAX_FONT_BYTES`]), images (`.png .jpg .jpeg .webp .svg`, at most
//!   [`MAX_IMAGE_BYTES`] and [`MAX_IMAGE_EDGE`] pixels a side) and texts
//!   (`LICENSE*`, `.txt`, `.md`), and code and its files if the package
//!   holds a plugin ([`file_kind_in`]); each file's first bytes must fit
//!   its extension;
//! - the manifest's id is the folder's name, and none of
//!   [`RESERVED_IDS`] nor starting with [`BUILTIN_PREFIX`].
//!
//! Leftovers of macOS (`__MACOSX/`, `.DS_Store`) are passed over.
//!
//! Folders in `extensions/` whose names start with a dot belong to the
//! service: an import unpacks into `.incoming-<random>/`, a replaced
//! package waits in `.old-<id>-<random>/` and a deleted one in
//! `.deleted-<id>-<random>/` until it is gone. They are never listed;
//! [`Extensions::remove_left_behind`] clears those a crash left behind.
//!
//! Everything that writes to `extensions/` holds one lock
//! ([`write_lock`]), so writes run one after the other. Reading takes no
//! lock; a reader that finds a problem with a package looks again once
//! the write under way is done, so it never reports a package half
//! written.
//!
//! Themes are also made and changed through the service, a value or a file
//! at a time ([`edit`]), and so are layouts and certificate designs, the
//! whole layout or design or a file at a time ([`edit_layout`],
//! [`edit_certificate`]). An editor makes a package of one part, the
//! package's own ([`crate::extension_state::PackageState::own`]), and
//! changes only parts of such packages: the parts of an uploaded package
//! can only be copied.
//!
//! What the service keeps of the packages is in the database
//! ([`crate::extension_state`]): a layout or a plugin can be switched off
//! and on ([`Extensions::set_enabled`]), the plugins of a package are
//! approved together ([`Extensions::set_plugins_approved`]), and deleting
//! a package removes what is kept of it ([`Extensions::delete`]). A
//! package replaced by an upload keeps its plugins' approval only if it
//! brings no new plugin and none asks for more rights than approved
//! ([`Extensions::upload`], [`Withdrawn`]).
//!
//! The themes a user can choose ([`Extensions::themes`]) are the standard
//! ([`STANDARD_THEME`], no package: the base itself), those built into the
//! program and those in the data folder. Reading, exporting and serving
//! the files of a theme take a built-in one from the program; one can be
//! neither changed nor deleted ([`Extensions::check_changeable`]).
//!
//! The layouts ([`Extensions::layouts`]), certificate designs
//! ([`Extensions::certificate_designs`]) and plugins
//! ([`Extensions::plugins`]) are the parts of those kinds of the packages
//! in the data folder; the race views and certificate designs built into
//! the UI are no packages.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader, Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use slotpilot_core::LockExt;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::atomic_file;
use crate::backup::{STALE_AFTER, remove_left_behind};
use crate::builtin_themes::{self, BuiltinTheme};
use crate::certificate_file::{self, CertificateFile, Page};
use crate::db::{Database, DbError};
use crate::extension_state::ApprovedPlugins;
use crate::layout_file::{self, LayoutFile};
use crate::melodies::AudioType;
use crate::photos::ImageType;
use crate::plugin_file::{self, MoreRights, PluginFile, PluginRights};
use crate::theme::{self, FileUse, ThemeFile};
use crate::zip_paths::safe_path;

/// The folder of the extension packages in the data folder.
pub const EXTENSIONS_FOLDER: &str = "extensions";

/// The `format` of every manifest.
pub const EXTENSION_FORMAT: &str = "slotpilot.extension";

/// The version of the extension interface: of the package format, the
/// public design values and what else packages build on. A package for a
/// newer one is not loaded; one for an older one is brought up to date as
/// it is read.
pub const EXTENSION_API: u32 = 1;

/// The manifest's name, at the top of the package.
pub const MANIFEST_FILE: &str = "extension.json";

/// The most bytes of a ZIP archive to import.
pub const MAX_ARCHIVE_BYTES: u64 = 20 * 1024 * 1024;

/// The most bytes of all files of a package together, counted as they are
/// unpacked, not as the archive claims.
pub const MAX_UNPACKED_BYTES: u64 = 50 * 1024 * 1024;

/// The most files in a package.
pub const MAX_FILES: usize = 200;

/// The most bytes of a font file.
pub const MAX_FONT_BYTES: u64 = 5 * 1024 * 1024;

/// The most bytes of an image.
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

/// The longest side of an image, in pixels, as its header states it.
pub const MAX_IMAGE_EDGE: u32 = 8192;

/// The most bytes of a text (licence, read-me).
pub const MAX_TEXT_BYTES: u64 = 1024 * 1024;

/// The most bytes of a plugin's script (`.js`, `.mjs`) or stylesheet
/// (`.css`).
pub const MAX_CODE_BYTES: u64 = 2 * 1024 * 1024;

/// The most bytes of a plugin's sound (`.ogg`, `.mp3`, `.wav`), as of a
/// winner melody.
pub const MAX_SOUND_BYTES: u64 = 2 * 1024 * 1024;

/// The most bytes of a plugin's data (`.json`).
pub const MAX_DATA_BYTES: u64 = 1024 * 1024;

/// The most bytes of the manifest.
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;

/// The most characters of a path in a package.
pub const MAX_PATH_CHARS: usize = 120;

/// The most parts of a path in a package, the file's name included.
pub const MAX_PATH_DEPTH: usize = 4;

/// The most characters of an id.
pub const MAX_ID_CHARS: usize = 40;

/// The most characters of a package's name.
pub const MAX_NAME_CHARS: usize = 60;

/// The most characters of a package's version.
pub const MAX_VERSION_CHARS: usize = 40;

/// The most characters of the author and of the licence.
pub const MAX_AUTHOR_CHARS: usize = 100;

/// The most characters of the description.
pub const MAX_DESCRIPTION_CHARS: usize = 500;

/// The most parts of one kind a package may list.
pub const MAX_PARTS: usize = 20;

/// Ids no package in the data folder may have: the built-in standard
/// theme, words of the UI's paths and the colour schemes, and the old names
/// of the built-in race views, which links and presets still take as
/// aliases.
pub const RESERVED_IDS: [&str; 15] = [
    "standard", "new", "copy", "light", "dark", "tv", "tower", "cockpit", "columns", "phone",
    "sport", "chrono", "vintage", "bracket", "chaos",
];

/// The start of the ids of the themes and race views built into the
/// program, which no package in the data folder may have, so that a later
/// version can bring a new one without meeting a club's package.
pub const BUILTIN_PREFIX: &str = "slotpilot-";

/// The id of the standard theme: no package, but the base every theme
/// builds on, as the UI's stylesheet defines it.
pub const STANDARD_THEME: &str = "standard";

/// The name the theme list gives the standard theme (the UI shows its own).
pub const STANDARD_THEME_NAME: &str = "Standard";

const INCOMING_PREFIX: &str = ".incoming-";
const OLD_PREFIX: &str = ".old-";
const DELETED_PREFIX: &str = ".deleted-";

/// More entries than this in an archive are refused before any is read,
/// whatever they are: [`MAX_FILES`] files, with room for folders and the
/// leftovers of macOS.
const MAX_ARCHIVE_ENTRIES: usize = 4 * MAX_FILES;

mod edit;
mod edit_certificate;
mod edit_layout;

pub use edit::{
    FontChange, FontFileChange, FontUpload, PackageTarget, Removed, ThemeChange, ThemeSlot,
    id_from_name,
};
pub use edit_certificate::CertificateChange;
pub use edit_layout::{LayoutChange, LayoutStart};

/// Held by everything that writes to `extensions/`.
static WRITING: Mutex<()> = Mutex::new(());

thread_local! {
    /// Whether this thread holds [`WRITING`].
    static HOLDING: Cell<bool> = const { Cell::new(false) };
}

/// The write lock held ([`write_lock`]); released when dropped.
#[must_use = "the lock is released at once"]
pub struct WriteGuard {
    _guard: MutexGuard<'static, ()>,
}

impl Drop for WriteGuard {
    fn drop(&mut self) {
        HOLDING.with(|holding| holding.set(false));
    }
}

/// The lock for writing to the extensions folder: import, replace and
/// delete take it, as do making and changing a theme or a certificate
/// design. Writes are rare, so one lock for all of them is enough. It is
/// not reentrant: a function that holds it must not call another that
/// takes it.
pub fn write_lock() -> WriteGuard {
    let guard = WRITING.lock_or_recover();
    HOLDING.with(|holding| holding.set(true));
    WriteGuard { _guard: guard }
}

/// Whether this thread holds the write lock.
fn holding_write_lock() -> bool {
    HOLDING.with(Cell::get)
}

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
    /// ([`Extensions::set_enabled`]): a layout and a plugin. Both are on
    /// while the service keeps nothing of them; a plugin runs only once
    /// its package's plugins are approved too
    /// ([`Extensions::set_plugins_approved`]).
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

/// Why a package is not usable, as a code for programs (`snake_case`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Not a ZIP archive, or a broken one.
    NotAZip,
    /// More than [`MAX_FILES`] files.
    TooManyEntries,
    /// More than [`MAX_UNPACKED_BYTES`] unpacked.
    UnpackedTooLarge,
    /// A file larger than its type allows.
    FileTooLarge,
    /// An image with a side longer than [`MAX_IMAGE_EDGE`].
    ImageTooLarge,
    /// A path that would leave the package (`..`, absolute) or a link.
    UnsafePath,
    /// A path that breaks the rules on characters, dots, depth or length.
    BadPath,
    /// Two paths that differ only in case.
    DuplicatePath,
    /// A file of a type no package of its kind may hold.
    ForbiddenFile,
    /// A file whose content does not fit its extension.
    TypeMismatch,
    /// No `extension.json` at the top.
    NoManifest,
    /// The manifest is no JSON object of the format, or lacks a part.
    BadManifest,
    /// The manifest names another `format`.
    WrongFormat,
    /// Made for a newer version of the extension interface.
    ApiTooNew,
    /// A kind this version does not load.
    KindUnsupported,
    /// A plugin made for another version of the extension interface: code
    /// is never brought up to date, so a plugin loads only for its own.
    ApiMismatch,
    /// A plugin that asks for what this version cannot do: a feature it
    /// does not have, or a part of the format a later version runs (code
    /// in the service, a race format, HTTP requests, secret settings,
    /// rights beyond `read`).
    FeatureMissing,
    /// An id that is not `a-z 0-9 -`, 1 to 40 long, starting with no `-`.
    BadId,
    /// The id is not the folder's name.
    IdMismatch,
    /// An id reserved for the program.
    ReservedId,
    /// A value a theme may not set.
    UnknownValue,
    /// A colour that is not hex.
    BadColor,
    /// A font family's name with other characters.
    BadFamily,
    /// A family without files that is neither bundled nor generic.
    UnknownFamily,
    /// Another value of the manifest of the wrong form.
    BadValue,
    /// A text of a certificate design that names a placeholder the format
    /// does not know, or has a brace without its partner.
    UnknownPlaceholder,
    /// A file the manifest names is not in the package.
    MissingFile,
    /// A file the manifest names is of the wrong kind for its use.
    WrongFileKind,
    /// A file of the package cannot be read.
    Unreadable,
}

impl Reason {
    pub const ALL: [Reason; 29] = [
        Reason::NotAZip,
        Reason::TooManyEntries,
        Reason::UnpackedTooLarge,
        Reason::FileTooLarge,
        Reason::ImageTooLarge,
        Reason::UnsafePath,
        Reason::BadPath,
        Reason::DuplicatePath,
        Reason::ForbiddenFile,
        Reason::TypeMismatch,
        Reason::NoManifest,
        Reason::BadManifest,
        Reason::WrongFormat,
        Reason::ApiTooNew,
        Reason::KindUnsupported,
        Reason::ApiMismatch,
        Reason::FeatureMissing,
        Reason::BadId,
        Reason::IdMismatch,
        Reason::ReservedId,
        Reason::UnknownValue,
        Reason::BadColor,
        Reason::BadFamily,
        Reason::UnknownFamily,
        Reason::BadValue,
        Reason::UnknownPlaceholder,
        Reason::MissingFile,
        Reason::WrongFileKind,
        Reason::Unreadable,
    ];

    /// The code, as programs see it.
    pub fn code(self) -> &'static str {
        match self {
            Reason::NotAZip => "not_a_zip",
            Reason::TooManyEntries => "too_many_entries",
            Reason::UnpackedTooLarge => "unpacked_too_large",
            Reason::FileTooLarge => "file_too_large",
            Reason::ImageTooLarge => "image_too_large",
            Reason::UnsafePath => "unsafe_path",
            Reason::BadPath => "bad_path",
            Reason::DuplicatePath => "duplicate_path",
            Reason::ForbiddenFile => "forbidden_file",
            Reason::TypeMismatch => "type_mismatch",
            Reason::NoManifest => "no_manifest",
            Reason::BadManifest => "bad_manifest",
            Reason::WrongFormat => "wrong_format",
            Reason::ApiTooNew => "api_too_new",
            Reason::KindUnsupported => "kind_unsupported",
            Reason::ApiMismatch => "api_mismatch",
            Reason::FeatureMissing => "feature_missing",
            Reason::BadId => "bad_id",
            Reason::IdMismatch => "id_mismatch",
            Reason::ReservedId => "reserved_id",
            Reason::UnknownValue => "unknown_value",
            Reason::BadColor => "bad_color",
            Reason::BadFamily => "bad_family",
            Reason::UnknownFamily => "unknown_family",
            Reason::BadValue => "bad_value",
            Reason::UnknownPlaceholder => "unknown_placeholder",
            Reason::MissingFile => "missing_file",
            Reason::WrongFileKind => "wrong_file_kind",
            Reason::Unreadable => "unreadable",
        }
    }
}

/// What is wrong with a package: the reason, an English sentence, and
/// where known the file in the package and the field of the manifest
/// (`dark.accent`, `fonts.text.family`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Invalid {
    pub reason: Reason,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

impl Invalid {
    pub fn new(reason: Reason, detail: impl Into<String>) -> Invalid {
        Invalid {
            reason,
            detail: detail.into(),
            file: None,
            field: None,
        }
    }

    pub fn with_file(mut self, file: impl Into<String>) -> Invalid {
        self.file = Some(file.into());
        self
    }

    pub fn with_field(mut self, field: impl Into<String>) -> Invalid {
        let field = field.into();
        self.field = (!field.is_empty()).then_some(field);
        self
    }
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.detail, self.reason.code())
    }
}

impl std::error::Error for Invalid {}

/// Why an extension could not be imported, exported, deleted or served.
#[derive(Debug)]
pub enum ExtensionError {
    /// The archive is larger than [`MAX_ARCHIVE_BYTES`].
    TooLarge,
    /// The package breaks a rule.
    Invalid(Invalid),
    /// A package with parts of a kind this version does not load (the
    /// list that holds them).
    KindUnsupported(String),
    /// A package with this id is there, and it was not to be replaced.
    Exists(String),
    /// No package with this id in the data folder.
    Unknown(String),
    /// No package with this id to add a part to: none in the data folder,
    /// or a theme built into the program.
    UnknownPackage(String),
    /// The theme (named) is the standard or built into the program, which
    /// can be neither changed nor deleted.
    Builtin(String),
    /// The theme, layout or certificate design has a problem, so it can be
    /// neither changed nor copied.
    Unusable(Invalid),
    /// No such file in the package, or not one that is served (a package
    /// with a problem serves none).
    UnknownFile,
    /// The part is of a kind that cannot be switched off and on
    /// ([`Kind::is_switchable`]), or the package holds no plugin to
    /// approve.
    NotSwitchable(String),
    /// The part (named) belongs to a package that was uploaded, not made
    /// by an editor: it can be copied, not changed. Also such a package
    /// named to add a part to.
    ReadOnly(String),
    /// The part (named) is the last of its package, which would be left
    /// empty: only the whole package can go.
    LastPart(String),
    Io(io::Error),
    /// What the database keeps of the packages could not be read or
    /// written ([`crate::extension_state`]).
    Db(DbError),
}

impl fmt::Display for ExtensionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExtensionError::TooLarge => write!(
                f,
                "the archive is larger than {} MiB",
                MAX_ARCHIVE_BYTES / 1024 / 1024
            ),
            ExtensionError::Invalid(invalid) => write!(f, "{invalid}"),
            ExtensionError::KindUnsupported(kind) => {
                write!(f, "parts listed as {kind:?} are not supported")
            }
            ExtensionError::Exists(id) => write!(f, "a package {id:?} is there already"),
            ExtensionError::Unknown(id) => write!(f, "no package {id:?}"),
            ExtensionError::UnknownPackage(id) => {
                write!(f, "no package {id:?} of one's own to add the part to")
            }
            ExtensionError::Builtin(id) => write!(
                f,
                "the theme {id:?} is built into SlotPilot and cannot be changed or deleted"
            ),
            ExtensionError::Unusable(invalid) => {
                write!(f, "the package has a problem: {invalid}")
            }
            ExtensionError::UnknownFile => write!(f, "no such file"),
            ExtensionError::NotSwitchable(id) => {
                write!(f, "{id:?} cannot be switched off and on")
            }
            ExtensionError::ReadOnly(id) => write!(
                f,
                "{id:?} belongs to an uploaded package: copy it to change it"
            ),
            ExtensionError::LastPart(id) => write!(
                f,
                "{id:?} is the last part of its package: delete the package instead"
            ),
            ExtensionError::Io(error) => write!(f, "{error}"),
            ExtensionError::Db(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ExtensionError {}

impl From<io::Error> for ExtensionError {
    fn from(error: io::Error) -> Self {
        ExtensionError::Io(error)
    }
}

impl From<DbError> for ExtensionError {
    fn from(error: DbError) -> Self {
        ExtensionError::Db(error)
    }
}

impl From<Invalid> for ExtensionError {
    fn from(invalid: Invalid) -> Self {
        ExtensionError::Invalid(invalid)
    }
}

/// The error for a package that has `invalid`: one that holds parts of a
/// kind not supported is told apart, by the list that holds them.
fn refused(invalid: Invalid) -> ExtensionError {
    if invalid.reason != Reason::KindUnsupported {
        return ExtensionError::Invalid(invalid);
    }
    ExtensionError::KindUnsupported(invalid.field.unwrap_or_default())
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
    fn peek(value: &Value) -> Header {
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

/// The rights each plugin of the manifest `manifest` asks for, by its id
/// within the package, read leniently ([`PluginRights::peek`]), so that a
/// package with a problem has them as far as its manifest can be read: of
/// a plugin whose id is given twice, the first.
pub fn plugin_rights(manifest: &Value) -> ApprovedPlugins {
    let mut rights = ApprovedPlugins::new();
    for plugin in manifest
        .get(Kind::Plugin.list())
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = plugin
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| is_valid_id(id))
        else {
            continue;
        };
        rights
            .entry(id.to_owned())
            .or_insert_with(|| PluginRights::peek(plugin));
    }
    rights
}

/// Why a package replaced by an upload lost its plugins' approval: what it
/// asks for beyond what was approved ([`Withdrawn::between`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withdrawn {
    /// The plugins not approved before, by their ids `<package>/<part>`.
    pub new_plugins: Vec<String>,
    /// The plugins approved before that ask for more rights now, by their
    /// ids, with what more.
    pub more_rights: Vec<(String, MoreRights)>,
}

impl Withdrawn {
    /// What the plugins of the package `id`, asking for `asked`, ask for
    /// beyond those `approved`; `None` if nothing, so that the approval
    /// stays (a change of code only, or fewer plugins or rights).
    pub fn between(
        id: &str,
        approved: &ApprovedPlugins,
        asked: &ApprovedPlugins,
    ) -> Option<Withdrawn> {
        let mut withdrawn = Withdrawn {
            new_plugins: Vec::new(),
            more_rights: Vec::new(),
        };
        for (part, rights) in asked {
            match approved.get(part) {
                None => withdrawn.new_plugins.push(part_id(id, part)),
                Some(before) => {
                    if let Some(more) = rights.beyond(before) {
                        withdrawn.more_rights.push((part_id(id, part), more));
                    }
                }
            }
        }
        (!withdrawn.new_plugins.is_empty() || !withdrawn.more_rights.is_empty())
            .then_some(withdrawn)
    }
}

/// What became of the approval of the plugins of a package replaced by an
/// upload whose plugins were approved ([`Uploaded::approval`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalOnReplace {
    /// It stays: no plugin is new and none asks for more rights.
    Kept,
    /// It was taken back: the plugins do not run until an administrator
    /// approves them again.
    Withdrawn(Withdrawn),
}

/// A package uploaded ([`Extensions::upload`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uploaded {
    pub package: Package,
    /// What became of its plugins' approval, for a package replaced whose
    /// plugins were approved; `None` for any other.
    pub approval: Option<ApprovalOnReplace>,
}

/// The manifest of the package in the folder `path` as JSON, read
/// leniently: `None` if it cannot be read.
fn manifest_value(path: &Path) -> Option<Value> {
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

/// Whether no package in the data folder may have `id`.
pub fn is_reserved_id(id: &str) -> bool {
    RESERVED_IDS.contains(&id) || id.starts_with(BUILTIN_PREFIX)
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

/// The type of a font file, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontType {
    Woff2,
    Woff,
    Ttf,
    Otf,
}

impl FontType {
    /// The MIME type, for the `Content-Type` header.
    pub fn content_type(self) -> &'static str {
        match self {
            FontType::Woff2 => "font/woff2",
            FontType::Woff => "font/woff",
            FontType::Ttf => "font/ttf",
            FontType::Otf => "font/otf",
        }
    }

    /// Whether the file's first bytes are those of the type. TrueType and
    /// OpenType files share theirs.
    fn fits(self, head: &[u8]) -> bool {
        match self {
            FontType::Woff2 => head.starts_with(b"wOF2"),
            FontType::Woff => head.starts_with(b"wOFF"),
            FontType::Ttf | FontType::Otf => [&b"\0\x01\0\0"[..], b"OTTO", b"true"]
                .iter()
                .any(|magic| head.starts_with(magic)),
        }
    }
}

/// What a file in a package is, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// `extension.json` at the top.
    Manifest,
    Font(FontType),
    Image(ImageType),
    /// A licence or read-me, never served.
    Text,
    /// A plugin's JavaScript (`.js`, `.mjs`), UTF-8.
    Script,
    /// A plugin's stylesheet (`.css`), UTF-8.
    Style,
    /// A plugin's sound, of the types of winner melodies.
    Sound(AudioType),
    /// A plugin's data (`.json`), JSON in UTF-8.
    Data,
}

impl FileKind {
    /// The most bytes of a file of the kind.
    pub fn max_bytes(self) -> u64 {
        match self {
            FileKind::Manifest => MAX_MANIFEST_BYTES,
            FileKind::Font(_) => MAX_FONT_BYTES,
            FileKind::Image(_) => MAX_IMAGE_BYTES,
            FileKind::Text => MAX_TEXT_BYTES,
            FileKind::Script | FileKind::Style => MAX_CODE_BYTES,
            FileKind::Sound(_) => MAX_SOUND_BYTES,
            FileKind::Data => MAX_DATA_BYTES,
        }
    }

    /// The MIME type of what may be served: all but the manifest and
    /// texts.
    pub fn content_type(self) -> Option<&'static str> {
        match self {
            FileKind::Font(font) => Some(font.content_type()),
            FileKind::Image(image) => Some(image.content_type()),
            FileKind::Script => Some("text/javascript; charset=utf-8"),
            FileKind::Style => Some("text/css; charset=utf-8"),
            FileKind::Sound(sound) => Some(sound.content_type()),
            FileKind::Data => Some("application/json"),
            FileKind::Manifest | FileKind::Text => None,
        }
    }
}

/// What a file at `path` in a package is, or `None` if a package may not
/// hold it. Extensions are in lower case.
pub fn kind_of(path: &str) -> Option<FileKind> {
    if path == MANIFEST_FILE {
        return Some(FileKind::Manifest);
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.starts_with("LICENSE") {
        return Some(FileKind::Text);
    }
    let (_, extension) = name.rsplit_once('.')?;
    Some(match extension {
        "woff2" => FileKind::Font(FontType::Woff2),
        "woff" => FileKind::Font(FontType::Woff),
        "ttf" => FileKind::Font(FontType::Ttf),
        "otf" => FileKind::Font(FontType::Otf),
        "png" => FileKind::Image(ImageType::Png),
        "jpg" | "jpeg" => FileKind::Image(ImageType::Jpeg),
        "webp" => FileKind::Image(ImageType::Webp),
        "svg" => FileKind::Image(ImageType::Svg),
        "txt" | "md" => FileKind::Text,
        _ => return None,
    })
}

/// What a file at `path` in a package is, or `None` if it may not hold
/// it: [`kind_of`], and if the package holds a plugin (`code`) also
/// scripts (`.js`, `.mjs`), stylesheets (`.css`), sounds (`.ogg`, `.mp3`,
/// `.wav`) and data (`.json`).
pub fn file_kind_in(code: bool, path: &str) -> Option<FileKind> {
    if let Some(file) = kind_of(path) {
        return Some(file);
    }
    if !code {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let (_, extension) = name.rsplit_once('.')?;
    Some(match extension {
        "js" | "mjs" => FileKind::Script,
        "css" => FileKind::Style,
        "ogg" => FileKind::Sound(AudioType::Ogg),
        "mp3" => FileKind::Sound(AudioType::Mp3),
        "wav" => FileKind::Sound(AudioType::Wav),
        "json" => FileKind::Data,
        _ => return None,
    })
}

fn path_error(reason: Reason, path: &str, why: &str) -> Invalid {
    Invalid::new(reason, format!("{path:?}: {why}")).with_file(path)
}

/// The file `path` that a package may not hold; `code`: whether it holds
/// a plugin.
fn forbidden_file(path: &str, code: bool) -> Invalid {
    path_error(
        Reason::ForbiddenFile,
        path,
        if code {
            "may not be in a package"
        } else {
            "may not be in a package without a plugin"
        },
    )
}

/// Checks the characters of a path in a package and that it stays inside
/// it; with `limits`, also its depth and length.
fn check_path_parts(path: &str, limits: bool) -> Result<(), Invalid> {
    if path.starts_with('/') || path.contains('\\') || path.contains(':') {
        return Err(path_error(
            Reason::UnsafePath,
            path,
            "absolute, or with \\ or :",
        ));
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.iter().any(|part| *part == ".." || *part == ".") {
        return Err(path_error(Reason::UnsafePath, path, "leaves its folder"));
    }
    for part in &parts {
        if part.is_empty() {
            return Err(path_error(Reason::BadPath, path, "has an empty part"));
        }
        if part.starts_with('.') {
            return Err(path_error(
                Reason::BadPath,
                path,
                "has a part starting with a dot",
            ));
        }
        if !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(path_error(
                Reason::BadPath,
                path,
                "has characters other than A-Z, a-z, 0-9, ., _ and -",
            ));
        }
    }
    if limits && parts.len() > MAX_PATH_DEPTH {
        return Err(path_error(
            Reason::BadPath,
            path,
            &format!("is more than {MAX_PATH_DEPTH} levels deep"),
        ));
    }
    if limits && path.len() > MAX_PATH_CHARS {
        return Err(path_error(
            Reason::BadPath,
            path,
            &format!("is longer than {MAX_PATH_CHARS} characters"),
        ));
    }
    Ok(())
}

/// Checks a path in a package (`fonts/club.woff2`): parts of `A-Z a-z
/// 0-9 . _ -` separated by `/`, none starting with a dot, at most
/// [`MAX_PATH_DEPTH`] of them and [`MAX_PATH_CHARS`] characters in all.
pub fn check_path(path: &str) -> Result<(), Invalid> {
    check_path_parts(path, true)
}

/// Whether `name` is a leftover of macOS's archive tool or its file
/// manager, passed over in archives and folders alike.
fn is_mac_leftover(path: &str) -> bool {
    path == "__MACOSX"
        || path.starts_with("__MACOSX/")
        || path == ".DS_Store"
        || path.ends_with("/.DS_Store")
}

/// Refuses two paths that are the same but for case, also a file named
/// like a folder.
fn check_unique<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<(), Invalid> {
    let mut seen: BTreeMap<String, (&str, bool)> = BTreeMap::new();
    let mut add = |path: &'a str, folder: bool| -> Result<(), Invalid> {
        match seen.insert(path.to_lowercase(), (path, folder)) {
            Some((other, other_folder)) if !(folder && other_folder && other == path) => {
                Err(path_error(
                    Reason::DuplicatePath,
                    path,
                    &format!("clashes with {other:?}"),
                ))
            }
            _ => Ok(()),
        }
    };
    for path in paths {
        let mut end = 0;
        while let Some(slash) = path[end..].find('/') {
            end += slash;
            add(&path[..end], true)?;
            end += 1;
        }
        add(path, false)?;
    }
    Ok(())
}

/// A [`Read`] that can also [`Seek`].
pub trait ReadSeek: Read + Seek {}

impl<T: Read + Seek> ReadSeek for T {}

/// Where a package's files are read from, for [`check_package`].
pub trait PackageSource {
    /// Every file's path (parts separated by `/`) with its size, leftovers
    /// of macOS left out. Fails for links and for what is neither a file
    /// nor a folder.
    fn files(&self) -> Result<Vec<(String, u64)>, Invalid>;

    /// Opens the file at `path`, one of [`files`](Self::files).
    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek + '_>>;
}

/// A package's folder.
#[derive(Debug, Clone)]
pub struct FolderSource {
    root: PathBuf,
}

impl FolderSource {
    pub fn new(root: &Path) -> FolderSource {
        FolderSource {
            root: root.to_path_buf(),
        }
    }

    fn walk(
        &self,
        folder: &Path,
        prefix: &str,
        out: &mut Vec<(String, u64)>,
    ) -> Result<(), Invalid> {
        let unreadable = |error: io::Error| {
            Invalid::new(
                Reason::Unreadable,
                format!("the package's folder cannot be read: {error}"),
            )
        };
        let mut entries = fs::read_dir(folder)
            .map_err(unreadable)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(unreadable)?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let path = format!("{prefix}{name}");
            if is_mac_leftover(&path) {
                continue;
            }
            let kind = entry.file_type().map_err(unreadable)?;
            if kind.is_symlink() {
                return Err(path_error(Reason::UnsafePath, &path, "is a link"));
            }
            if out.len() >= MAX_FILES && kind.is_file() {
                return Err(Invalid::new(
                    Reason::TooManyEntries,
                    format!("more than {MAX_FILES} files"),
                ));
            }
            if kind.is_dir() {
                check_path_parts(&path, false)?;
                self.walk(&entry.path(), &format!("{path}/"), out)?;
            } else if kind.is_file() {
                let size = entry.metadata().map_err(unreadable)?.len();
                out.push((path, size));
            } else {
                return Err(path_error(
                    Reason::ForbiddenFile,
                    &path,
                    "is neither a file nor a folder",
                ));
            }
        }
        Ok(())
    }
}

impl PackageSource for FolderSource {
    fn files(&self) -> Result<Vec<(String, u64)>, Invalid> {
        let mut out = Vec::new();
        self.walk(&self.root, "", &mut out)?;
        Ok(out)
    }

    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek + '_>> {
        Ok(Box::new(File::open(self.root.join(path))?))
    }
}

/// A package held in memory: its files by path.
#[derive(Debug, Clone, Default)]
pub struct MemorySource {
    pub files: BTreeMap<String, Vec<u8>>,
}

impl PackageSource for MemorySource {
    fn files(&self) -> Result<Vec<(String, u64)>, Invalid> {
        Ok(self
            .files
            .iter()
            .filter(|(path, _)| !is_mac_leftover(path))
            .map(|(path, bytes)| (path.clone(), bytes.len() as u64))
            .collect())
    }

    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek + '_>> {
        let bytes = self.files.get(path).ok_or(io::ErrorKind::NotFound)?;
        Ok(Box::new(Cursor::new(bytes.as_slice())))
    }
}

/// A file of a checked package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageEntry {
    pub kind: FileKind,
    pub size: u64,
    /// The start of the SHA-256 of its content, 16 hexadecimal digits:
    /// changes with the content, so it versions the file's address.
    pub hash: String,
}

/// A package that keeps every rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedPackage {
    pub manifest: Manifest,
    /// Its files by path.
    pub files: BTreeMap<String, PackageEntry>,
    /// All its files together.
    pub size_bytes: u64,
    /// The SHA-256 of what it holds, 64 hexadecimal digits: of each file
    /// by its path, in the order of the paths, its path, a zero byte, the
    /// SHA-256 of its content (hexadecimal) and a line break. The same
    /// files give the same checksum wherever the package comes from, and
    /// any change to a file, its name or the files there changes it.
    pub checksum: String,
}

/// The checksum of the files of a package by path, each with the SHA-256
/// of its content ([`CheckedPackage::checksum`]).
fn package_checksum<'a>(files: impl IntoIterator<Item = (&'a String, &'a String)>) -> String {
    let mut hasher = Sha256::new();
    for (path, sha256) in files {
        hasher.update(path.as_bytes());
        hasher.update([0]);
        hasher.update(sha256.as_bytes());
        hasher.update(b"\n");
    }
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read_all(source: &dyn PackageSource, path: &str, limit: u64) -> Result<Vec<u8>, Invalid> {
    let unreadable = |error: io::Error| {
        path_error(
            Reason::Unreadable,
            path,
            &format!("cannot be read: {error}"),
        )
    };
    let mut bytes = Vec::new();
    source
        .open(path)
        .map_err(unreadable)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > limit {
        return Err(path_error(
            Reason::FileTooLarge,
            path,
            &format!("is larger than {limit} bytes"),
        ));
    }
    Ok(bytes)
}

/// The first `count` bytes of the file (fewer if it is shorter).
fn read_head(source: &dyn PackageSource, path: &str, count: u64) -> Result<Vec<u8>, Invalid> {
    let unreadable = |error: io::Error| {
        path_error(
            Reason::Unreadable,
            path,
            &format!("cannot be read: {error}"),
        )
    };
    let mut head = Vec::new();
    source
        .open(path)
        .map_err(unreadable)?
        .take(count)
        .read_to_end(&mut head)
        .map_err(unreadable)?;
    Ok(head)
}

/// The SHA-256 of the file's content (at most `limit` bytes read), as 64
/// hexadecimal digits.
fn content_hash(source: &dyn PackageSource, path: &str, limit: u64) -> Result<String, Invalid> {
    let unreadable = |error: io::Error| {
        path_error(
            Reason::Unreadable,
            path,
            &format!("cannot be read: {error}"),
        )
    };
    let mut file = source.open(path).map_err(unreadable)?.take(limit);
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(unreadable)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Checks that the file's content fits its kind.
fn check_content(source: &dyn PackageSource, path: &str, kind: FileKind) -> Result<(), Invalid> {
    let mismatch = |why: &str| path_error(Reason::TypeMismatch, path, why);
    match kind {
        FileKind::Manifest => Ok(()),
        FileKind::Text | FileKind::Script | FileKind::Style => {
            let bytes = read_all(source, path, kind.max_bytes())?;
            std::str::from_utf8(&bytes)
                .map(|_| ())
                .map_err(|_| mismatch("is no UTF-8 text"))
        }
        FileKind::Data => {
            let bytes = read_all(source, path, MAX_DATA_BYTES)?;
            serde_json::from_slice::<Value>(&bytes)
                .map(|_| ())
                .map_err(|_| mismatch("is no JSON in UTF-8"))
        }
        FileKind::Sound(sound) => {
            if AudioType::detect(&read_head(source, path, 16)?) == Some(sound) {
                Ok(())
            } else {
                Err(mismatch("does not begin like a sound of its type"))
            }
        }
        FileKind::Image(ImageType::Svg) => {
            let bytes = read_all(source, path, MAX_IMAGE_BYTES)?;
            if ImageType::detect(&bytes) != Some(ImageType::Svg) {
                return Err(mismatch("is no SVG image"));
            }
            crate::svg::sanitize(&bytes)
                .map(|_| ())
                .map_err(|error| mismatch(&error.to_string()))
        }
        FileKind::Font(font) => {
            if font.fits(&read_head(source, path, 4)?) {
                Ok(())
            } else {
                Err(mismatch("does not begin like a font of its type"))
            }
        }
        FileKind::Image(image) => {
            let unreadable = |error: io::Error| {
                path_error(
                    Reason::Unreadable,
                    path,
                    &format!("cannot be read: {error}"),
                )
            };
            if ImageType::detect(&read_head(source, path, 16)?) != Some(image) {
                return Err(mismatch("does not begin like an image of its type"));
            }
            let file = source.open(path).map_err(unreadable)?;
            let format = match image {
                ImageType::Png => image::ImageFormat::Png,
                ImageType::Jpeg => image::ImageFormat::Jpeg,
                ImageType::Webp => image::ImageFormat::WebP,
                ImageType::Svg => unreachable!("handled above"),
            };
            let (width, height) = image::ImageReader::with_format(BufReader::new(file), format)
                .into_dimensions()
                .map_err(|_| mismatch("has no readable image header"))?;
            if width.max(height) > MAX_IMAGE_EDGE {
                return Err(path_error(
                    Reason::ImageTooLarge,
                    path,
                    &format!("is {width} × {height} pixels, more than {MAX_IMAGE_EDGE} a side"),
                ));
            }
            Ok(())
        }
    }
}

/// Checks a package by every rule (see the module): its files, its
/// manifest, and that the files the manifest names are there and of their
/// kind. `folder` is the name of the package's folder, which the id must
/// equal; `reserved_allowed` lets a package built into the program have a
/// reserved id.
pub fn check_package(
    source: &dyn PackageSource,
    folder: Option<&str>,
    reserved_allowed: bool,
) -> Result<CheckedPackage, Invalid> {
    let files = source.files()?;
    if files.len() > MAX_FILES {
        return Err(Invalid::new(
            Reason::TooManyEntries,
            format!("more than {MAX_FILES} files"),
        ));
    }
    let size_bytes: u64 = files.iter().map(|(_, size)| size).sum();
    if size_bytes > MAX_UNPACKED_BYTES {
        return Err(Invalid::new(
            Reason::UnpackedTooLarge,
            format!(
                "more than {} MiB of files",
                MAX_UNPACKED_BYTES / 1024 / 1024
            ),
        ));
    }
    for (path, _) in &files {
        check_path(path)?;
    }
    check_unique(files.iter().map(|(path, _)| path.as_str()))?;

    if !files.iter().any(|(path, _)| path == MANIFEST_FILE) {
        return Err(Invalid::new(
            Reason::NoManifest,
            format!("the package has no {MANIFEST_FILE} at its top"),
        ));
    }
    let text = read_all(source, MANIFEST_FILE, MAX_MANIFEST_BYTES)?;
    let text = String::from_utf8(text).map_err(|_| {
        Invalid::new(
            Reason::BadManifest,
            format!("{MANIFEST_FILE} is no UTF-8 text"),
        )
    })?;
    let manifest = Manifest::from_json(&text)?;
    if let Some(folder) = folder
        && folder != manifest.id
    {
        return Err(Invalid::new(
            Reason::IdMismatch,
            format!(
                "the id {:?} is not the folder's name {folder:?}",
                manifest.id
            ),
        )
        .with_field("id"));
    }
    if !reserved_allowed && is_reserved_id(&manifest.id) {
        return Err(Invalid::new(
            Reason::ReservedId,
            format!("the id {:?} is reserved for SlotPilot", manifest.id),
        )
        .with_field("id"));
    }

    let mut entries = BTreeMap::new();
    let mut sums = BTreeMap::new();
    for (path, size) in &files {
        let kind = file_kind_in(manifest.has_plugins(), path)
            .ok_or_else(|| forbidden_file(path, manifest.has_plugins()))?;
        if *size > kind.max_bytes() {
            return Err(path_error(
                Reason::FileTooLarge,
                path,
                &format!("is larger than {} bytes", kind.max_bytes()),
            ));
        }
        check_content(source, path, kind)?;
        let sha256 = content_hash(source, path, kind.max_bytes())?;
        entries.insert(
            path.clone(),
            PackageEntry {
                kind,
                size: *size,
                hash: sha256[..16].to_owned(),
            },
        );
        sums.insert(path.clone(), sha256);
    }
    // Whether each is a font or an image as its place wants was checked
    // with the manifest, by its extension; its content, with the files.
    for used in manifest.files() {
        if !entries.contains_key(&used.path) {
            return Err(Invalid::new(
                Reason::MissingFile,
                format!("{}: {:?} is not in the package", used.field, used.path),
            )
            .with_file(used.path)
            .with_field(used.field));
        }
    }
    Ok(CheckedPackage {
        manifest,
        files: entries,
        size_bytes,
        checksum: package_checksum(&sums),
    })
}

/// A package in the data folder as listed: what its manifest says, its
/// parts, and its problem if it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The name of its folder, which is its id if it has no problem.
    pub id: String,
    pub name: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    /// The version of the extension interface it was made for.
    pub api: Option<u32>,
    /// All its files together.
    pub size_bytes: u64,
    /// Its parts, in the order of the manifest's lists: those of the
    /// checked manifest, or of one with a problem as far as it can be
    /// read.
    pub parts: Vec<PartHeader>,
    /// Why it is not loaded; `None` for a package that is.
    pub problem: Option<Invalid>,
    /// The checked package, if it has no problem.
    pub checked: Option<CheckedPackage>,
}

impl Package {
    /// The part with the id `part` within the package.
    pub fn part(&self, part: &str) -> Option<&PartHeader> {
        self.parts.iter().find(|header| header.id == part)
    }

    /// Its parts of the kind `kind`.
    pub fn parts_of(&self, kind: Kind) -> impl Iterator<Item = &PartHeader> {
        self.parts.iter().filter(move |part| part.kind == kind)
    }

    /// Whether it holds a plugin.
    pub fn has_plugins(&self) -> bool {
        self.parts_of(Kind::Plugin).next().is_some()
    }
}

/// A file of a package, ready to serve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    pub kind: FileKind,
    /// Its content; an SVG image written again with only its harmless
    /// parts.
    pub bytes: Vec<u8>,
}

/// A theme as the list of themes has it: the standard, one built into the
/// program or a theme of a package in the data folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeEntry {
    /// [`STANDARD_THEME`], a built-in theme's id (its package's) or
    /// `<package>/<part>` of a package in the data folder.
    pub id: String,
    /// The id of its package; the standard's is its own.
    pub package: String,
    /// Its id within the package.
    pub part: String,
    /// Its name in the manifest (its id within the package if it has none
    /// it can read), [`STANDARD_THEME_NAME`] for the standard.
    pub name: String,
    /// Its package's version.
    pub version: Option<String>,
    /// The standard or built into the program: can be neither changed nor
    /// deleted.
    pub builtin: bool,
    /// Why it is not loaded; `None` for a theme that is.
    pub problem: Option<Invalid>,
    /// The checked package; `None` for the standard and for a theme with a
    /// problem.
    pub checked: Option<CheckedPackage>,
}

impl ThemeEntry {
    /// The standard: no package, the base itself.
    fn standard() -> ThemeEntry {
        ThemeEntry {
            id: STANDARD_THEME.to_owned(),
            package: STANDARD_THEME.to_owned(),
            part: STANDARD_THEME.to_owned(),
            name: STANDARD_THEME_NAME.to_owned(),
            version: None,
            builtin: true,
            problem: None,
            checked: None,
        }
    }

    /// The theme `part` of the package in the data folder.
    fn of_part(package: &Package, part: &PartHeader) -> ThemeEntry {
        ThemeEntry {
            id: part_id(&package.id, &part.id),
            package: package.id.clone(),
            part: part.id.clone(),
            name: part.name.clone().unwrap_or_else(|| part.id.clone()),
            version: package.version.clone(),
            builtin: false,
            problem: package.problem.clone(),
            checked: package.checked.clone(),
        }
    }

    /// A theme built into the program: its package's one theme, under the
    /// package's id.
    fn of_builtin(theme: &BuiltinTheme) -> ThemeEntry {
        let checked = theme.checked.as_ref().ok();
        let part = checked.and_then(|checked| checked.manifest.themes.first());
        ThemeEntry {
            id: theme.id.clone(),
            package: theme.id.clone(),
            part: part.map_or_else(|| Kind::Theme.as_str().to_owned(), |part| part.id.clone()),
            name: part.map_or_else(|| theme.id.clone(), |part| part.name.clone()),
            version: checked.map(|c| c.manifest.version.clone()),
            builtin: true,
            problem: theme.checked.as_ref().err().cloned(),
            checked: checked.cloned(),
        }
    }

    /// What the theme sets; `None` for the standard and for a theme with a
    /// problem.
    pub fn theme(&self) -> Option<&ThemeFile> {
        let checked = self.checked.as_ref()?;
        Some(&checked.manifest.theme(&self.part)?.content)
    }
}

/// A part of a package in the data folder as the lists of layouts,
/// certificate designs and plugins have it, with its package's problem if
/// it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartEntry {
    /// `<package>/<part>`.
    pub id: String,
    /// The id of its package.
    pub package: String,
    /// Its id within the package.
    pub part: String,
    pub kind: Kind,
    /// Its name in the manifest (its id within the package if it has none
    /// it can read).
    pub name: String,
    /// Its package's version.
    pub version: Option<String>,
    /// Why it is not loaded; `None` for a part that is.
    pub problem: Option<Invalid>,
    /// The checked package; `None` for one with a problem.
    pub checked: Option<CheckedPackage>,
}

/// A layout as [`Extensions::layouts`] lists it.
pub type LayoutEntry = PartEntry;
/// A certificate design as [`Extensions::certificate_designs`] lists it.
pub type CertificateEntry = PartEntry;
/// A plugin as [`Extensions::plugins`] lists it.
pub type PluginEntry = PartEntry;

impl PartEntry {
    /// The part `part` of the package in the data folder.
    fn of_part(package: &Package, part: &PartHeader) -> PartEntry {
        PartEntry {
            id: part_id(&package.id, &part.id),
            package: package.id.clone(),
            part: part.id.clone(),
            kind: part.kind,
            name: part.name.clone().unwrap_or_else(|| part.id.clone()),
            version: package.version.clone(),
            problem: package.problem.clone(),
            checked: package.checked.clone(),
        }
    }

    /// The parts of the kind `kind` of `package`.
    fn all_of(package: &Package, kind: Kind) -> impl Iterator<Item = PartEntry> + '_ {
        package
            .parts_of(kind)
            .map(|part| PartEntry::of_part(package, part))
    }

    fn manifest(&self) -> Option<&Manifest> {
        Some(&self.checked.as_ref()?.manifest)
    }

    /// The checked layout; `None` for one with a problem or a part of
    /// another kind.
    pub fn layout(&self) -> Option<&LayoutFile> {
        Some(&self.manifest()?.layout(&self.part)?.content)
    }

    /// The checked certificate design; `None` for one with a problem or a
    /// part of another kind.
    pub fn design(&self) -> Option<&CertificateFile> {
        Some(&self.manifest()?.certificate(&self.part)?.content)
    }

    /// The design's page; `None` for a design with a problem.
    pub fn page(&self) -> Option<Page> {
        self.design().map(|design| design.page)
    }

    /// The checked plugin; `None` for one with a problem or a part of
    /// another kind.
    pub fn plugin(&self) -> Option<&PluginFile> {
        Some(&self.manifest()?.plugin(&self.part)?.content)
    }

    /// The checksum of its package's files; `None` for one with a problem.
    pub fn checksum(&self) -> Option<&str> {
        Some(&self.checked.as_ref()?.checksum)
    }
}

/// The id a built-in theme is exported under: without [`BUILTIN_PREFIX`],
/// so that the package imports as a theme of the user's own.
fn export_id(id: &str) -> String {
    let free = id.strip_prefix(BUILTIN_PREFIX).unwrap_or(id);
    if is_valid_id(free) && !is_reserved_id(free) {
        free.to_owned()
    } else {
        TEMPLATE_ID.to_owned()
    }
}

/// The id and name of the standard theme's export, a template for a
/// theme of one's own: free to import.
const TEMPLATE_ID: &str = "my-theme";
const TEMPLATE_NAME: &str = "My theme";

/// The files of a package as a ZIP archive under the folder `folder`: in
/// the order given, with no times of their own, fonts and raster images
/// stored as they are, everything else compressed.
fn zip_files<'a>(
    folder: &str,
    files: impl IntoIterator<Item = (String, Box<dyn Read + 'a>)>,
) -> io::Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, mut content) in files {
        let packed = matches!(
            file_kind_in(true, &name),
            Some(
                FileKind::Font(_)
                    | FileKind::Image(ImageType::Png | ImageType::Jpeg | ImageType::Webp)
                    | FileKind::Sound(AudioType::Mp3 | AudioType::Ogg)
            )
        );
        let options = SimpleFileOptions::default()
            .compression_method(if packed {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            })
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644);
        zip.start_file(format!("{folder}/{name}"), options)
            .map_err(zip_to_io)?;
        io::copy(&mut content, &mut zip)?;
    }
    Ok(zip.finish().map_err(zip_to_io)?.into_inner())
}

/// The bytes of a file to serve, if they fit its kind: at most its
/// largest size, beginning as its type does; an SVG image written again
/// with only its harmless parts.
fn served(kind: FileKind, mut bytes: Vec<u8>) -> Result<PackageFile, ExtensionError> {
    if bytes.len() as u64 > kind.max_bytes() {
        return Err(ExtensionError::UnknownFile);
    }
    let fits = match kind {
        FileKind::Font(font) => font.fits(&bytes),
        FileKind::Image(image) => ImageType::detect(&bytes) == Some(image),
        FileKind::Script | FileKind::Style => std::str::from_utf8(&bytes).is_ok(),
        FileKind::Sound(sound) => AudioType::detect(&bytes) == Some(sound),
        FileKind::Data => serde_json::from_slice::<Value>(&bytes).is_ok(),
        FileKind::Manifest | FileKind::Text => false,
    };
    if !fits {
        return Err(ExtensionError::UnknownFile);
    }
    if kind == FileKind::Image(ImageType::Svg) {
        bytes = crate::svg::sanitize(&bytes).map_err(|_| ExtensionError::UnknownFile)?;
    }
    Ok(PackageFile { kind, bytes })
}

/// The kind of a file a package may serve at `path` by
/// [`Extensions::package_file`]: a font or an image, by the path rules. A
/// plugin's other files are served by [`Extensions::plugin_file`].
fn servable(path: &str) -> Result<FileKind, ExtensionError> {
    check_path(path).map_err(|_| ExtensionError::UnknownFile)?;
    kind_of(path)
        .filter(|kind| matches!(kind, FileKind::Font(_) | FileKind::Image(_)))
        .ok_or(ExtensionError::UnknownFile)
}

/// The bytes of the file `path` of the package folder `root`, at most one
/// more than `max`: only if no part of the way is a link and it lies
/// inside the folder.
fn read_inside(root: &Path, path: &str, max: u64) -> Result<Vec<u8>, ExtensionError> {
    let mut file = root.to_path_buf();
    for part in path.split('/') {
        file.push(part);
        let metadata = file
            .symlink_metadata()
            .map_err(|_| ExtensionError::UnknownFile)?;
        if metadata.is_symlink() {
            return Err(ExtensionError::UnknownFile);
        }
    }
    let inside = fs::canonicalize(&file)
        .ok()
        .zip(fs::canonicalize(root).ok())
        .is_some_and(|(file, root)| file.starts_with(root));
    if !inside {
        return Err(ExtensionError::UnknownFile);
    }
    let mut bytes = Vec::new();
    File::open(&file)?.take(max + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// What [`Extensions::remove_left_behind`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LeftBehind {
    /// The hidden folders removed.
    pub removed: Vec<String>,
    /// The packages put back that a crash cut off while it replaced them.
    pub restored: Vec<String>,
}

/// The extension packages in a data folder.
///
/// Checking a package reads all its files, so the result is kept with the
/// package's [`Stamp`] and used again while the stamp is the same: a
/// package copied in or changed by hand is still seen at the next look.
/// Copies of an `Extensions` share what was checked.
#[derive(Debug, Clone)]
pub struct Extensions {
    folder: PathBuf,
    checked: Arc<Mutex<Checked>>,
}

/// What was checked of the packages, by folder.
#[derive(Debug, Default)]
struct Checked {
    packages: HashMap<String, (Stamp, Package)>,
    /// How often each package was written through the service: what was
    /// checked while it was written is not kept, whatever its stamp.
    writes: HashMap<String, u64>,
}

/// What a package's folder holds, read without opening a file: every
/// entry below it (links not followed) with its kind, size and the time
/// it was last changed, the folder's own time first. Any file added,
/// removed, renamed or written changes it (a file written again with the
/// same size within the same instant of the file system's clock aside).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp(Vec<(String, EntryKind, u64, Option<SystemTime>)>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    Folder,
    File,
    Other,
}

impl Stamp {
    /// The stamp of the package folder `root`; `None` if it is no folder,
    /// cannot be read, or holds more or deeper entries than a package may
    /// (such a package is checked every time, and has a problem).
    fn of(root: &Path) -> Option<Stamp> {
        let metadata = root.symlink_metadata().ok()?;
        if !metadata.is_dir() {
            return None;
        }
        let mut entries = vec![(
            String::new(),
            EntryKind::Folder,
            0,
            metadata.modified().ok(),
        )];
        Stamp::walk(root, "", 0, &mut entries)?;
        Some(Stamp(entries))
    }

    fn walk(
        folder: &Path,
        prefix: &str,
        depth: usize,
        out: &mut Vec<(String, EntryKind, u64, Option<SystemTime>)>,
    ) -> Option<()> {
        if depth > MAX_PATH_DEPTH {
            return None;
        }
        let mut entries = fs::read_dir(folder)
            .ok()?
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            if out.len() > MAX_ARCHIVE_ENTRIES {
                return None;
            }
            let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
            // Not following a link. On Windows what the listing says of an
            // entry is a copy the file system updates later, so it may still
            // have the time of a write before the file's time was set again:
            // asked of the entry itself instead (without reading it).
            #[cfg(not(windows))]
            let metadata = entry.metadata().ok()?;
            #[cfg(windows)]
            let metadata = entry.path().symlink_metadata().ok()?;
            let kind = if metadata.is_dir() {
                EntryKind::Folder
            } else if metadata.is_file() {
                EntryKind::File
            } else {
                EntryKind::Other
            };
            out.push((path.clone(), kind, metadata.len(), metadata.modified().ok()));
            if kind == EntryKind::Folder {
                Stamp::walk(&entry.path(), &format!("{path}/"), depth + 1, out)?;
            }
        }
        Some(())
    }
}

/// Whether `name` may name a package's folder: a plain path part.
fn is_folder_name(name: &str) -> bool {
    !name.contains('/') && check_path(name).is_ok()
}

/// Adds the regular files of `folder` (sorted, links and hidden ones
/// left out) to `out`, with their paths below the package.
fn plain_files(folder: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    let mut entries = fs::read_dir(folder)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let path = format!("{prefix}{name}");
        if is_mac_leftover(&path) || check_path_parts(&path, false).is_err() {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            plain_files(&entry.path(), &format!("{path}/"), out)?;
        } else if kind.is_file() {
            out.push((path, entry.path()));
        }
    }
    Ok(())
}

/// A fresh name for a hidden folder in `folder`, starting with `prefix`.
fn hidden_name(folder: &Path, prefix: &str) -> io::Result<PathBuf> {
    let made = tempfile::Builder::new().prefix(prefix).tempdir_in(folder)?;
    let path = made.path().to_path_buf();
    made.close()?;
    Ok(path)
}

impl Extensions {
    /// The packages in `data_dir`'s `extensions/`, made when first needed.
    pub fn new(data_dir: &Path) -> Extensions {
        Extensions {
            folder: data_dir.join(EXTENSIONS_FOLDER),
            checked: Arc::default(),
        }
    }

    /// The `extensions/` folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Every package, sorted by id, with its problem if it has one.
    /// Hidden folders and plain files in `extensions/` are left out; a
    /// missing folder holds none.
    pub fn list(&self) -> io::Result<Vec<Package>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut packages = Vec::new();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() || kind.is_symlink() {
                packages.push(self.inspect(&name));
            }
        }
        packages.sort_by(|a, b| a.id.cmp(&b.id));
        // Forget the packages gone.
        self.checked
            .lock_or_recover()
            .packages
            .retain(|name, _| packages.iter().any(|package| package.id == *name));
        Ok(packages)
    }

    /// The themes to choose from: the standard first, then those built into
    /// the program and those of the packages in the data folder (with their
    /// problems), each sorted by id. A package whose manifest cannot be read
    /// and one under the id of a built-in theme have none (they are in
    /// [`list`](Self::list)).
    pub fn themes(&self) -> io::Result<Vec<ThemeEntry>> {
        let mut themes = vec![ThemeEntry::standard()];
        themes.extend(
            builtin_themes::builtin_themes()
                .iter()
                .map(ThemeEntry::of_builtin),
        );
        for package in self.list()? {
            if package.id == STANDARD_THEME || builtin_themes::is_builtin(&package.id) {
                continue;
            }
            themes.extend(
                package
                    .parts_of(Kind::Theme)
                    .map(|part| ThemeEntry::of_part(&package, part)),
            );
        }
        Ok(themes)
    }

    /// The theme `id` as [`themes`](Self::themes) lists it, with its
    /// problem: the standard, a built-in theme by its id, a theme of a
    /// package by `<package>/<part>`; `None` if there is no such theme.
    pub fn theme(&self, id: &str) -> io::Result<Option<ThemeEntry>> {
        if id == STANDARD_THEME {
            return Ok(Some(ThemeEntry::standard()));
        }
        if let Some(theme) = builtin_themes::builtin_theme(id) {
            return Ok(Some(ThemeEntry::of_builtin(theme)));
        }
        Ok(self
            .part_of(id, Kind::Theme)?
            .map(|(package, part)| ThemeEntry::of_part(&package, &part)))
    }

    /// The package of the part `id` (`<package>/<part>`) and the part, if
    /// the package is in the data folder and has a part of the kind `kind`
    /// with that id (also with a problem, as far as its manifest can be
    /// read).
    pub fn part_of(&self, id: &str, kind: Kind) -> io::Result<Option<(Package, PartHeader)>> {
        let Some((package, part)) = split_part_id(id) else {
            return Ok(None);
        };
        if builtin_themes::is_builtin(package) {
            return Ok(None);
        }
        let package = match self.get(package) {
            Ok(package) => package,
            Err(ExtensionError::Io(error)) => return Err(error),
            Err(_) => return Ok(None),
        };
        let part = package
            .part(part)
            .filter(|header| header.kind == kind)
            .cloned();
        Ok(part.map(|part| (package, part)))
    }

    /// The parts of the kind `kind` of every package in the data folder,
    /// with their packages' problems, sorted by id.
    fn parts(&self, kind: Kind) -> io::Result<Vec<PartEntry>> {
        let mut parts: Vec<PartEntry> = self
            .list()?
            .iter()
            .flat_map(|package| PartEntry::all_of(package, kind).collect::<Vec<_>>())
            .collect();
        parts.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(parts)
    }

    /// The part `id` of the kind `kind` as [`parts`](Self::parts) lists it.
    fn part(&self, id: &str, kind: Kind) -> io::Result<Option<PartEntry>> {
        Ok(self
            .part_of(id, kind)?
            .map(|(package, part)| PartEntry::of_part(&package, &part)))
    }

    /// The layouts: those of the packages in the data folder, with their
    /// packages' problems, sorted by id. A package whose manifest cannot
    /// be read has none (it is in [`list`](Self::list)).
    pub fn layouts(&self) -> io::Result<Vec<LayoutEntry>> {
        self.parts(Kind::Layout)
    }

    /// The layout `id` (`<package>/<part>`) as [`layouts`](Self::layouts)
    /// lists it, with its problem; `None` if there is no such layout.
    pub fn layout(&self, id: &str) -> io::Result<Option<LayoutEntry>> {
        self.part(id, Kind::Layout)
    }

    /// The plugins: those of the packages in the data folder, with their
    /// packages' problems, sorted by id. A package whose manifest cannot
    /// be read has none (it is in [`list`](Self::list)).
    pub fn plugins(&self) -> io::Result<Vec<PluginEntry>> {
        self.parts(Kind::Plugin)
    }

    /// The plugin `id` (`<package>/<part>`) as [`plugins`](Self::plugins)
    /// lists it, with its problem; `None` if there is no such plugin.
    pub fn plugin(&self, id: &str) -> io::Result<Option<PluginEntry>> {
        self.part(id, Kind::Plugin)
    }

    /// The certificate designs: those of the packages in the data folder,
    /// with their packages' problems, sorted by id. A package whose
    /// manifest cannot be read has none (it is in [`list`](Self::list)).
    pub fn certificate_designs(&self) -> io::Result<Vec<CertificateEntry>> {
        self.parts(Kind::Certificate)
    }

    /// The certificate design `id` (`<package>/<part>`) as
    /// [`certificate_designs`](Self::certificate_designs) lists it, with
    /// its problem; `None` if there is no such design.
    pub fn certificate_design(&self, id: &str) -> io::Result<Option<CertificateEntry>> {
        self.part(id, Kind::Certificate)
    }

    /// Whether the theme `id` may be changed or deleted: not the standard
    /// and not one built into the program ([`ExtensionError::Builtin`]).
    pub fn check_changeable(id: &str) -> Result<(), ExtensionError> {
        if id == STANDARD_THEME || builtin_themes::is_builtin(id) {
            Err(ExtensionError::Builtin(id.to_owned()))
        } else {
            Ok(())
        }
    }

    /// The package `id` as [`list`](Self::list) has it.
    pub fn get(&self, id: &str) -> Result<Package, ExtensionError> {
        let path = self.package_folder(id)?;
        match path.symlink_metadata() {
            Ok(_) => Ok(self.inspect(id)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Err(ExtensionError::Unknown(id.to_owned()))
            }
            Err(error) => Err(error.into()),
        }
    }

    /// The package `id`, checked; one with a problem is
    /// [`ExtensionError::Invalid`] (or `KindUnsupported`). A theme built into
    /// the program comes from there.
    pub fn read(&self, id: &str) -> Result<CheckedPackage, ExtensionError> {
        if let Some(theme) = builtin_themes::builtin_theme(id) {
            return theme.checked.clone().map_err(ExtensionError::Invalid);
        }
        let path = self.package_folder(id)?;
        match path.symlink_metadata() {
            Ok(metadata) if metadata.is_dir() => {
                let package = self.inspect(id);
                match (package.checked, package.problem) {
                    (Some(checked), _) => Ok(checked),
                    (None, problem) => {
                        let invalid = problem.unwrap_or_else(|| {
                            Invalid::new(Reason::Unreadable, "the package cannot be read")
                        });
                        Err(refused(invalid))
                    }
                }
            }
            Ok(_) => Err(Invalid::new(Reason::UnsafePath, "the package's folder is a link").into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Err(ExtensionError::Unknown(id.to_owned()))
            }
            Err(error) => Err(error.into()),
        }
    }

    fn package_folder(&self, id: &str) -> Result<PathBuf, ExtensionError> {
        if is_folder_name(id) {
            Ok(self.folder.join(id))
        } else {
            Err(ExtensionError::Unknown(id.to_owned()))
        }
    }

    /// The package in the folder `name` as listed (see [`look`](Self::look)).
    /// One with a problem is looked at again once a write under way is
    /// done, as the problem may be that of a package half written.
    fn inspect(&self, name: &str) -> Package {
        let package = self.look(name);
        if package.problem.is_none() || holding_write_lock() {
            return package;
        }
        let _writing = write_lock();
        self.look(name)
    }

    /// The package in the folder `name`: as checked last if its [`Stamp`]
    /// is the same, else checked anew.
    fn look(&self, name: &str) -> Package {
        let writes = self.writes(name);
        let stamp = Stamp::of(&self.folder.join(name));
        if let Some(stamp) = &stamp
            && let Some((was, package)) = self.checked.lock_or_recover().packages.get(name)
            && was == stamp
        {
            return package.clone();
        }
        let package = self.inspect_anew(name);
        let mut checked = self.checked.lock_or_recover();
        // Written meanwhile: what was read may be half of it.
        if checked.writes.get(name).copied().unwrap_or(0) != writes {
            return package;
        }
        match stamp {
            Some(stamp) => {
                checked
                    .packages
                    .insert(name.to_owned(), (stamp, package.clone()));
            }
            None => {
                checked.packages.remove(name);
            }
        }
        package
    }

    fn writes(&self, name: &str) -> u64 {
        self.checked
            .lock_or_recover()
            .writes
            .get(name)
            .copied()
            .unwrap_or(0)
    }

    /// Forgets what was checked of the package `id`, written through the
    /// service: also what a reader checks while it is written.
    fn forget(&self, id: &str) {
        let mut checked = self.checked.lock_or_recover();
        checked.packages.remove(id);
        *checked.writes.entry(id.to_owned()).or_default() += 1;
    }

    fn inspect_anew(&self, name: &str) -> Package {
        let path = self.folder.join(name);
        let mut package = Package {
            id: name.to_owned(),
            name: None,
            version: None,
            author: None,
            description: None,
            api: None,
            size_bytes: 0,
            parts: Vec::new(),
            problem: None,
            checked: None,
        };
        let is_dir = path.symlink_metadata().is_ok_and(|m| m.is_dir());
        if !is_dir {
            package.problem = Some(Invalid::new(
                Reason::UnsafePath,
                "the package's folder is a link",
            ));
            return package;
        }
        let mut files = Vec::new();
        if plain_files(&path, "", &mut files).is_ok() {
            package.size_bytes = files
                .iter()
                .filter_map(|(_, file)| file.metadata().ok())
                .map(|metadata| metadata.len())
                .sum();
        }
        let header = manifest_value(&path)
            .map(|value| Header::peek(&value))
            .unwrap_or_default();
        package.name = header.name;
        package.version = header.version;
        package.author = header.author;
        package.description = header.description;
        package.api = header.api;
        package.parts = header.parts;
        match check_package(&FolderSource::new(&path), Some(name), false) {
            Ok(checked) => {
                package.size_bytes = checked.size_bytes;
                package.parts = checked.manifest.parts();
                package.checked = Some(checked);
            }
            Err(problem) => package.problem = Some(problem),
        }
        package
    }

    /// Imports the package in the ZIP archive `archive`, which may hold it
    /// in one folder at its top. A package with the same id is replaced if
    /// `replace`, else [`ExtensionError::Exists`]. Nothing changes unless
    /// the package keeps every rule; SVG images are stored with only their
    /// harmless parts. A package replaced keeps what `db` keeps of it
    /// (whether its parts are on, and its plugins' approval unless they ask
    /// for more: [`upload`](Self::upload)), but is no longer one of the
    /// editors' own: its parts came from outside.
    pub fn import(
        &self,
        db: &Database,
        archive: &[u8],
        replace: bool,
    ) -> Result<Package, ExtensionError> {
        Ok(self.upload(db, archive, replace)?.package)
    }

    /// Imports a package as [`import`](Self::import) does, telling what
    /// became of its plugins' approval. A package replaced whose plugins
    /// were approved keeps the approval if no plugin is new (by its id)
    /// and none asks for more rights than approved (a higher role, an HTTP
    /// target not approved): a change of its code only. Else the approval
    /// is taken back ([`ApprovalOnReplace::Withdrawn`]), and its plugins do
    /// not run until an administrator approves them again. An approval
    /// kept by an older version, which names no plugins, counts for the
    /// package as it was before the upload, and is kept so from then on.
    pub fn upload(
        &self,
        db: &Database,
        archive: &[u8],
        replace: bool,
    ) -> Result<Uploaded, ExtensionError> {
        self.import_with(db, archive, replace, atomic_file::rename)
    }

    fn import_with(
        &self,
        db: &Database,
        archive: &[u8],
        replace: bool,
        rename: impl Fn(&Path, &Path) -> io::Result<()>,
    ) -> Result<Uploaded, ExtensionError> {
        if archive.len() as u64 > MAX_ARCHIVE_BYTES {
            return Err(ExtensionError::TooLarge);
        }
        let _writing = write_lock();
        let not_a_zip = |error: zip::result::ZipError| {
            Invalid::new(Reason::NotAZip, format!("not a ZIP archive: {error}"))
        };
        let mut zip = ZipArchive::new(Cursor::new(archive)).map_err(not_a_zip)?;
        if zip.len() > MAX_ARCHIVE_ENTRIES {
            return Err(Invalid::new(
                Reason::TooManyEntries,
                format!("more than {MAX_FILES} files"),
            )
            .into());
        }
        let entries = archive_entries(&mut zip)?;
        let manifest_index = entries
            .iter()
            .find(|entry| entry.path == MANIFEST_FILE)
            .map(|entry| entry.index)
            .ok_or_else(|| {
                Invalid::new(
                    Reason::NoManifest,
                    format!("the package has no {MANIFEST_FILE} at its top"),
                )
            })?;
        // The manifest first: a package of a kind not supported is told
        // so, whatever files it holds.
        let text = unpack(&mut zip, manifest_index, MANIFEST_FILE, MAX_MANIFEST_BYTES)?;
        let text = String::from_utf8(text).map_err(|_| {
            Invalid::new(
                Reason::BadManifest,
                format!("{MANIFEST_FILE} is no UTF-8 text"),
            )
        })?;
        let manifest = Manifest::from_json(&text).map_err(refused)?;
        let asked = serde_json::from_str::<Value>(&text)
            .map(|value| plugin_rights(&value))
            .unwrap_or_default();
        let mut total = 0u64;
        for entry in &entries {
            let kind = file_kind_in(manifest.has_plugins(), &entry.path)
                .ok_or_else(|| forbidden_file(&entry.path, manifest.has_plugins()))?;
            if entry.size > kind.max_bytes() {
                return Err(path_error(
                    Reason::FileTooLarge,
                    &entry.path,
                    &format!("is larger than {} bytes", kind.max_bytes()),
                )
                .into());
            }
            total = total.saturating_add(entry.size);
        }
        if total > MAX_UNPACKED_BYTES {
            return Err(too_much_unpacked().into());
        }

        fs::create_dir_all(&self.folder)?;
        let staging = tempfile::Builder::new()
            .prefix(INCOMING_PREFIX)
            .tempdir_in(&self.folder)?;
        let mut left = MAX_UNPACKED_BYTES;
        for entry in &entries {
            let kind = file_kind_in(manifest.has_plugins(), &entry.path).expect("checked above");
            let limit = kind.max_bytes().min(left);
            let mut bytes = unpack(&mut zip, entry.index, &entry.path, limit).map_err(|error| {
                if error.reason == Reason::FileTooLarge && limit < kind.max_bytes() {
                    too_much_unpacked()
                } else {
                    error
                }
            })?;
            left -= bytes.len() as u64;
            if kind == FileKind::Image(ImageType::Svg) {
                bytes = crate::svg::sanitize(&bytes).map_err(|error| {
                    path_error(Reason::TypeMismatch, &entry.path, &error.to_string())
                })?;
            }
            let target = staging.path().join(&entry.path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&target, &bytes)?;
        }
        let checked = check_package(&FolderSource::new(staging.path()), None, false)?;
        let id = checked.manifest.id.clone();
        let target = self.folder.join(&id);
        let there = target.symlink_metadata().is_ok();
        if there && !replace {
            return Err(ExtensionError::Exists(id));
        }
        // What was approved of the package there, before it goes.
        let approved = if there && db.package_state(&id)?.approved {
            Some(match db.approved_plugins(&id)? {
                Some(approved) => approved,
                None => manifest_value(&target)
                    .map(|value| plugin_rights(&value))
                    .unwrap_or_default(),
            })
        } else {
            None
        };
        let staged = staging.keep();
        self.forget(&id);
        let put = self.put_in(&staged, &target, &id, there, &rename);
        self.forget(&id);
        if let Err(error) = put {
            remove_folder(&staged);
            return Err(error.into());
        }
        let approval = db.atomically(|db| -> Result<_, DbError> {
            db.set_package_own(&id, false)?;
            let Some(approved) = approved else {
                return Ok(None);
            };
            Ok(Some(match Withdrawn::between(&id, &approved, &asked) {
                None => {
                    db.set_plugins_approved(&id, Some(&approved))?;
                    ApprovalOnReplace::Kept
                }
                Some(withdrawn) => {
                    db.set_plugins_approved(&id, None)?;
                    ApprovalOnReplace::Withdrawn(withdrawn)
                }
            }))
        })?;
        Ok(Uploaded {
            package: self.inspect(&id),
            approval,
        })
    }

    /// Moves `staged` to `target`; a package there is moved aside first and
    /// removed once the new one is in, or moved back if that fails.
    fn put_in(
        &self,
        staged: &Path,
        target: &Path,
        id: &str,
        there: bool,
        rename: &impl Fn(&Path, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        if !there {
            return rename(staged, target);
        }
        let old = hidden_name(&self.folder, &format!("{OLD_PREFIX}{id}-"))?;
        rename(target, &old)?;
        if let Err(error) = rename(staged, target) {
            if let Err(back) = rename(&old, target) {
                tracing::error!(
                    "cannot put the extension {id} back from {}: {back}",
                    old.display()
                );
            }
            return Err(error);
        }
        remove_folder(&old);
        Ok(())
    }

    /// The package `id` as a ZIP archive: its files in one folder named
    /// after it, in the order of their paths, with no times of their own, so
    /// the same package always gives the same archive. Works for packages
    /// with a problem too; links and hidden files are left out.
    ///
    /// A theme built into the program comes from there, under its id
    /// without [`BUILTIN_PREFIX`] (in its manifest and as the folder), so
    /// that it imports as a theme of the user's own. The standard gives a
    /// template with every value of the base a theme can set, as `my-theme`.
    pub fn export(&self, id: &str) -> Result<Vec<u8>, ExtensionError> {
        if let Some(theme) = builtin_themes::builtin_theme(id) {
            return Ok(export_builtin(theme)?);
        }
        if id == STANDARD_THEME {
            return Ok(export_standard()?);
        }
        let path = self.package_folder(id)?;
        if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(ExtensionError::Unknown(id.to_owned()));
        }
        let mut files = Vec::new();
        plain_files(&path, "", &mut files)?;
        let mut opened = Vec::new();
        for (name, file) in files {
            opened.push((name, Box::new(File::open(file)?) as Box<dyn Read>));
        }
        Ok(zip_files(id, opened)?)
    }

    /// The id the package `id` is exported under ([`export`](Self::export)):
    /// its own, without [`BUILTIN_PREFIX`] for a built-in theme, `my-theme`
    /// for the standard.
    pub fn export_name(id: &str) -> String {
        if id == STANDARD_THEME {
            TEMPLATE_ID.to_owned()
        } else if builtin_themes::is_builtin(id) {
            export_id(id)
        } else {
            id.to_owned()
        }
    }

    /// Deletes the package `id` with all its parts, with or without a
    /// problem: moved aside at once, then removed. What `db` keeps of it
    /// and of its parts ([`crate::extension_state`]) goes with it, in one
    /// step: if the package cannot be moved aside, the rows stay. Besides
    /// removing a part ([`remove_part`](Self::remove_part)), this is the
    /// only way a row is removed.
    /// The standard and themes built into the program are refused
    /// ([`ExtensionError::Builtin`]).
    pub fn delete(&self, id: &str, db: &Database) -> Result<(), ExtensionError> {
        Extensions::check_changeable(id)?;
        let _writing = write_lock();
        self.delete_held(id, db)
    }

    /// Deletes the package `id` as [`delete`](Self::delete) does, under
    /// the write lock the caller holds.
    pub(super) fn delete_held(&self, id: &str, db: &Database) -> Result<(), ExtensionError> {
        debug_assert!(holding_write_lock());
        let path = self.package_folder(id)?;
        let metadata = match path.symlink_metadata() {
            Ok(metadata) if metadata.is_dir() || metadata.is_symlink() => metadata,
            Ok(_) => return Err(ExtensionError::Unknown(id.to_owned())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(ExtensionError::Unknown(id.to_owned()));
            }
            Err(error) => return Err(error.into()),
        };
        let aside = db.atomically(|db| -> Result<Option<PathBuf>, ExtensionError> {
            db.forget_extension_state(id)?;
            self.forget(id);
            if metadata.is_symlink() {
                fs::remove_file(&path)?;
                return Ok(None);
            }
            let aside = hidden_name(&self.folder, &format!("{DELETED_PREFIX}{id}-"))?;
            let moved = atomic_file::rename(&path, &aside);
            self.forget(id);
            moved?;
            Ok(Some(aside))
        })?;
        if let Some(aside) = aside {
            remove_folder(&aside);
        }
        Ok(())
    }

    /// Switches the part `id` (`<package>/<part>`) off or on, keeping it in
    /// `db` ([`crate::extension_state`]); also one of a package with a
    /// problem, as far as its manifest can be read. A part of a kind that
    /// cannot be switched ([`Kind::is_switchable`]) is
    /// [`ExtensionError::NotSwitchable`]; no such part in the data folder
    /// [`ExtensionError::Unknown`]. Returns its kind.
    pub fn set_enabled(
        &self,
        db: &Database,
        id: &str,
        enabled: bool,
    ) -> Result<Kind, ExtensionError> {
        let unknown = || ExtensionError::Unknown(id.to_owned());
        let (package, part) = split_part_id(id).ok_or_else(unknown)?;
        let _writing = write_lock();
        let package = self.get(package)?;
        let kind = package.part(part).ok_or_else(unknown)?.kind;
        if !kind.is_switchable() {
            return Err(ExtensionError::NotSwitchable(id.to_owned()));
        }
        db.set_extension_enabled(id, kind, enabled)?;
        Ok(kind)
    }

    /// Approves the plugins of the package `id` or takes the approval back,
    /// keeping it in `db` ([`crate::extension_state`]): the
    /// administrator's confirmation that the code of all its plugins may
    /// run in the browsers of the displays. An approval keeps the plugins
    /// and the rights each asks for ([`crate::extension_state`]), so that a
    /// later version that asks for more needs a new one
    /// ([`upload`](Self::upload)). A plugin runs only while its
    /// package's plugins are approved and it is on. Also a package with a
    /// problem, as far as its manifest can be read. A package without a
    /// plugin is [`ExtensionError::NotSwitchable`]; one not in the data
    /// folder [`ExtensionError::Unknown`]. Returns its plugins' ids.
    pub fn set_plugins_approved(
        &self,
        db: &Database,
        id: &str,
        approved: bool,
    ) -> Result<Vec<String>, ExtensionError> {
        let _writing = write_lock();
        let package = self.get(id)?;
        if !package.has_plugins() {
            return Err(ExtensionError::NotSwitchable(id.to_owned()));
        }
        let path = self.package_folder(id)?;
        let plugins = approved.then(|| {
            manifest_value(&path)
                .map(|value| plugin_rights(&value))
                .unwrap_or_default()
        });
        db.set_plugins_approved(id, plugins.as_ref())?;
        Ok(package
            .parts_of(Kind::Plugin)
            .map(|part| part_id(id, &part.id))
            .collect())
    }

    /// The file `path` of the package `id` as it is at the version
    /// `checksum` ([`CheckedPackage::checksum`]), for serving a plugin's
    /// files: any file of a package without a problem that holds a plugin
    /// but its manifest and texts, only while its checksum is `checksum`
    /// (so an address names one version of the plugins' code, and one of
    /// an older version is no file), only if no part of the way is a link,
    /// it lies inside the package and its content is still the one
    /// checked. Whether a plugin of it runs is the caller's affair.
    pub fn plugin_file(
        &self,
        id: &str,
        checksum: &str,
        path: &str,
    ) -> Result<PackageFile, ExtensionError> {
        let root = self.package_folder(id)?;
        if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(ExtensionError::Unknown(id.to_owned()));
        }
        check_path(path).map_err(|_| ExtensionError::UnknownFile)?;
        let checked = self
            .inspect(id)
            .checked
            .filter(|checked| checked.manifest.has_plugins() && checked.checksum == checksum)
            .ok_or(ExtensionError::UnknownFile)?;
        let entry = checked
            .files
            .get(path)
            .filter(|entry| entry.kind.content_type().is_some())
            .ok_or(ExtensionError::UnknownFile)?;
        let bytes = read_inside(&root, path, entry.kind.max_bytes())?;
        if !hex(&Sha256::digest(&bytes)).starts_with(&entry.hash) {
            return Err(ExtensionError::UnknownFile);
        }
        served(entry.kind, bytes)
    }

    /// The font or image `path` of the package `id`, for serving: only of
    /// a package without a problem, only by the path rules, only if no
    /// part of the way is a link and it lies inside the package. A theme
    /// built into the program serves its files from there, by the same
    /// rules.
    pub fn package_file(&self, id: &str, path: &str) -> Result<PackageFile, ExtensionError> {
        if let Some(theme) = builtin_themes::builtin_theme(id) {
            let kind = servable(path)?;
            let checked = theme
                .checked
                .as_ref()
                .map_err(|_| ExtensionError::UnknownFile)?;
            let bytes = theme
                .source
                .files
                .get(path)
                .filter(|_| checked.files.contains_key(path))
                .ok_or(ExtensionError::UnknownFile)?;
            return served(kind, bytes.clone());
        }
        let root = self.package_folder(id)?;
        if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(ExtensionError::Unknown(id.to_owned()));
        }
        let kind = servable(path)?;
        let checked = self
            .inspect(id)
            .checked
            .ok_or(ExtensionError::UnknownFile)?;
        if !checked.files.contains_key(path) {
            return Err(ExtensionError::UnknownFile);
        }
        served(kind, read_inside(&root, path, kind.max_bytes())?)
    }

    /// At the start: removes the hidden folders an import, a replace or a
    /// delete cut off by a crash left behind, once [`STALE_AFTER`] old.
    /// A package that a crash cut off while it was replaced, so that only
    /// its old folder is left, is put back first.
    pub fn remove_left_behind(&self) -> LeftBehind {
        self.remove_left_behind_with(STALE_AFTER)
    }

    fn remove_left_behind_with(&self, stale_after: Duration) -> LeftBehind {
        let _writing = write_lock();
        let mut left = LeftBehind::default();
        if let Ok(entries) = fs::read_dir(&self.folder) {
            let mut names: Vec<String> = entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(OLD_PREFIX))
                .collect();
            names.sort();
            for name in names {
                let id = name[OLD_PREFIX.len()..]
                    .rsplit_once('-')
                    .map(|(id, _)| id)
                    .unwrap_or_default();
                if !is_folder_name(id) {
                    continue;
                }
                let target = self.folder.join(id);
                if target.symlink_metadata().is_err()
                    && fs::rename(self.folder.join(&name), &target).is_ok()
                {
                    left.restored.push(id.to_owned());
                }
            }
        }
        left.removed = remove_left_behind(
            &self.folder,
            stale_after,
            |name| {
                [INCOMING_PREFIX, OLD_PREFIX, DELETED_PREFIX]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
            },
            |_| false,
        );
        left
    }
}

/// A built-in theme as a ZIP archive under its id for export
/// ([`export_id`]), with its manifest written for that id.
fn export_builtin(theme: &BuiltinTheme) -> io::Result<Vec<u8>> {
    let id = export_id(&theme.id);
    let manifest = theme.checked.as_ref().ok().map(|checked| {
        let mut manifest = checked.manifest.clone();
        manifest.id.clone_from(&id);
        manifest.to_json().into_bytes()
    });
    let files = theme.source.files.iter().map(|(name, bytes)| {
        let content: &[u8] = match &manifest {
            Some(manifest) if name == MANIFEST_FILE => manifest,
            _ => bytes,
        };
        (name.clone(), Box::new(content) as Box<dyn Read + '_>)
    });
    zip_files(&id, files)
}

/// The standard theme as a ZIP archive for export: a template with every
/// value of the base a theme can set ([`theme::standard_theme`]), under a
/// free id, without files.
fn export_standard() -> io::Result<Vec<u8>> {
    let manifest = Manifest {
        api: EXTENSION_API,
        id: TEMPLATE_ID.to_owned(),
        name: TEMPLATE_NAME.to_owned(),
        version: "1.0.0".to_owned(),
        author: None,
        description: Some(
            "The standard look of SlotPilot with every value written out: a template for a \
             theme of one's own."
                .to_owned(),
        ),
        license: None,
        themes: vec![Part::new(
            Kind::Theme.as_str(),
            TEMPLATE_NAME,
            theme::standard_theme(),
        )],
        layouts: Vec::new(),
        certificates: Vec::new(),
        plugins: Vec::new(),
    };
    let json = manifest.to_json().into_bytes();
    zip_files(
        TEMPLATE_ID,
        [(
            MANIFEST_FILE.to_owned(),
            Box::new(json.as_slice()) as Box<dyn Read>,
        )],
    )
}

fn too_much_unpacked() -> Invalid {
    Invalid::new(
        Reason::UnpackedTooLarge,
        format!(
            "unpacks to more than {} MiB",
            MAX_UNPACKED_BYTES / 1024 / 1024
        ),
    )
}

fn zip_to_io(error: zip::result::ZipError) -> io::Error {
    match error {
        zip::result::ZipError::Io(error) => error,
        error => io::Error::other(error),
    }
}

/// Removes a hidden folder, saying so in the log if it cannot.
fn remove_folder(path: &Path) {
    if let Err(error) = fs::remove_dir_all(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!("cannot remove {}: {error}", path.display());
    }
}

/// A file of an archive to import.
struct ArchiveEntry {
    index: usize,
    /// Its path in the package, a folder at the top of the archive taken
    /// off.
    path: String,
    /// The size the archive claims.
    size: u64,
}

/// The files of an archive, checked by the path rules, without the
/// leftovers of macOS and a folder at the top that holds all of them.
fn archive_entries<R: Read + Seek>(zip: &mut ZipArchive<R>) -> Result<Vec<ArchiveEntry>, Invalid> {
    let mut entries = Vec::new();
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|error| {
            Invalid::new(Reason::NotAZip, format!("a broken ZIP archive: {error}"))
        })?;
        let name = entry
            .name()
            .map_err(|_| Invalid::new(Reason::BadPath, "an entry's name is unreadable"))?
            .into_owned();
        let trimmed = name.strip_suffix('/').unwrap_or(&name);
        if is_mac_leftover(trimmed) {
            continue;
        }
        check_path_parts(trimmed, false)?;
        if safe_path(entry.enclosed_name().as_deref(), entry.is_symlink()).is_none() {
            return Err(path_error(
                Reason::UnsafePath,
                trimmed,
                "is a link or leaves its folder",
            ));
        }
        if entry.is_dir() {
            continue;
        }
        if entries.len() >= MAX_FILES {
            return Err(Invalid::new(
                Reason::TooManyEntries,
                format!("more than {MAX_FILES} files"),
            ));
        }
        entries.push(ArchiveEntry {
            index,
            path: trimmed.to_owned(),
            size: entry.size(),
        });
    }
    // A zipped folder: all files in one folder at the top.
    let top = entries
        .first()
        .and_then(|entry| entry.path.split_once('/'))
        .map(|(top, _)| format!("{top}/"));
    if let Some(top) = top
        && entries.iter().all(|entry| entry.path.starts_with(&top))
    {
        for entry in &mut entries {
            entry.path = entry.path[top.len()..].to_owned();
        }
    }
    for entry in &entries {
        check_path(&entry.path)?;
    }
    check_unique(entries.iter().map(|entry| entry.path.as_str()))?;
    Ok(entries)
}

/// The content of entry `index`, at most `limit` bytes, counted as they
/// come out whatever the archive claims.
fn unpack<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    index: usize,
    path: &str,
    limit: u64,
) -> Result<Vec<u8>, Invalid> {
    let broken = |error: &dyn fmt::Display| {
        path_error(Reason::NotAZip, path, &format!("is broken: {error}"))
    };
    let entry = zip.by_index(index).map_err(|error| broken(&error))?;
    let mut bytes = Vec::new();
    entry
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| broken(&error))?;
    if bytes.len() as u64 > limit {
        return Err(path_error(
            Reason::FileTooLarge,
            path,
            &format!("is larger than {limit} bytes"),
        ));
    }
    Ok(bytes)
}

/// A database for the tests of this thread (each test runs in a thread of
/// its own), kept for the whole test: what an editor marks its own must
/// still be known when the test changes the package.
#[cfg(test)]
pub(crate) fn test_db() -> &'static Database {
    thread_local! {
        static DB: &'static Database =
            Box::leak(Box::new(Database::open_in_memory().expect("a database")));
    }
    DB.with(|db| *db)
}

#[cfg(test)]
mod tests;
