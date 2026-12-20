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
//!
//! The code is split by topic: the manifest and the ids of packages and
//! parts ([`manifest`]), the files a package may hold ([`files`]), the
//! check of a package ([`check`]), the packages as listed ([`listing`]),
//! import, export and deletion ([`install`]), the approval of plugins and
//! switching parts ([`approvals`]), serving files ([`serve`]), exporting
//! the built-in themes ([`builtin`]), the errors ([`error`]) and the write
//! lock ([`lock`]). This module holds the limits and reserved ids of the
//! rules above.

mod approvals;
mod builtin;
mod check;
mod edit;
mod edit_certificate;
mod edit_layout;
mod error;
mod files;
mod install;
mod listing;
mod lock;
mod manifest;
mod serve;

pub use approvals::{ApprovalOnReplace, Withdrawn, plugin_rights};
pub use check::{
    CheckedPackage, FolderSource, MemorySource, PackageEntry, PackageSource, ReadSeek,
    check_package,
};
pub use edit::{
    FontChange, FontFileChange, FontUpload, PackageTarget, Removed, ThemeChange, ThemeSlot,
    id_from_name,
};
pub use edit_certificate::CertificateChange;
pub use edit_layout::{LayoutChange, LayoutStart};
pub use error::{ExtensionError, Invalid, Reason};
pub use files::{FileKind, FontType, check_path, file_kind_in, kind_of};
pub use install::{LeftBehind, Uploaded};
pub use listing::{
    CertificateEntry, Extensions, LayoutEntry, Package, PartEntry, PluginEntry, ThemeEntry,
};
pub use lock::{WriteGuard, write_lock};
pub use manifest::{
    Header, Kind, Manifest, Part, PartHeader, first_part, is_part_id, is_valid_id, manifest_field,
    part_id, reader_field, split_part_id,
};
pub use serve::PackageFile;

#[cfg(test)]
use crate::db::Database;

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

/// Whether no package in the data folder may have `id`.
pub fn is_reserved_id(id: &str) -> bool {
    RESERVED_IDS.contains(&id) || id.starts_with(BUILTIN_PREFIX)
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
