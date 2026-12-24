//! Why a source cannot be read at all. What only affects parts of it is a
//! [`Warning`](crate::Warning) of the model.

use std::fmt;

#[derive(Debug)]
pub enum ImportError {
    /// No format has this id.
    UnknownFormat,
    /// The files the format needs are not in the source.
    FilesMissing,
    /// The files are there more than once, in several folders; which to
    /// take is not for us to say.
    SeveralCopies,
    /// A file or the whole source is larger than the limits allow, or has
    /// more files or rows.
    TooLarge { what: String },
    /// The ZIP archive cannot be read, or needs a password.
    BadArchive { reason: String },
    /// The other program was still running or had ended in the middle of
    /// writing: its journal lies beside the file.
    StillInUse { file: String },
    /// The file is encrypted.
    Encrypted { file: String },
    /// The file is not what its name says, or is damaged.
    Damaged { file: String, reason: String },
    /// Our own files could not be written or read.
    Io(std::io::Error),
}

impl ImportError {
    pub(crate) fn damaged(file: &str, reason: impl fmt::Display) -> Self {
        Self::Damaged {
            file: file.to_owned(),
            reason: reason.to_string(),
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFormat => f.write_str("unknown source format"),
            Self::FilesMissing => f.write_str("the files this format needs are missing"),
            Self::SeveralCopies => f.write_str("the files are there more than once"),
            Self::TooLarge { what } => write!(f, "too large: {what}"),
            Self::BadArchive { reason } => write!(f, "the ZIP archive cannot be read: {reason}"),
            Self::StillInUse { file } => write!(f, "{file} is still in use by the other program"),
            Self::Encrypted { file } => write!(f, "{file} is encrypted"),
            Self::Damaged { file, reason } => write!(f, "{file} is damaged: {reason}"),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for ImportError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}
