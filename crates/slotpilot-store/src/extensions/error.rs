//! Why a package is not usable ([`Reason`], [`Invalid`]) and why an
//! extension could not be imported, exported, deleted or served
//! ([`ExtensionError`]).

use std::fmt;
use std::io;

use serde::Serialize;

use super::MAX_ARCHIVE_BYTES;
use crate::db::DbError;

/// Why a package is not usable, as a code for programs (`snake_case`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Not a ZIP archive, or a broken one.
    NotAZip,
    /// More than [`MAX_FILES`](super::MAX_FILES) files.
    TooManyEntries,
    /// More than [`MAX_UNPACKED_BYTES`](super::MAX_UNPACKED_BYTES) unpacked.
    UnpackedTooLarge,
    /// A file larger than its type allows.
    FileTooLarge,
    /// An image with a side longer than [`MAX_IMAGE_EDGE`](super::MAX_IMAGE_EDGE).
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
    /// ([`Kind::is_switchable`](super::Kind::is_switchable)), or the
    /// package holds no plugin to approve.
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
pub(super) fn refused(invalid: Invalid) -> ExtensionError {
    if invalid.reason != Reason::KindUnsupported {
        return ExtensionError::Invalid(invalid);
    }
    ExtensionError::KindUnsupported(invalid.field.unwrap_or_default())
}
