//! Why a connection to a controller ended.

use std::fmt;
use std::io;

/// Why a reader thread stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// Nobody uses the connection any more.
    Closed,
    /// The controller left this many requests in a row unanswered.
    NoAnswer { missed: u32 },
    /// Reading or writing failed, or an answer made no sense; the system's
    /// own words.
    Failed(String),
}

impl From<io::Error> for Ended {
    fn from(error: io::Error) -> Ended {
        Ended::Failed(error.to_string())
    }
}

impl fmt::Display for Ended {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ended::Closed => write!(f, "closed"),
            Ended::NoAnswer { missed } => write!(f, "no answer to {missed} requests in a row"),
            Ended::Failed(message) => write!(f, "{message}"),
        }
    }
}

impl Ended {
    /// Logs why the connection to `controller` ended: a warning unless it
    /// was closed on purpose.
    pub fn log(&self, controller: &str) {
        match self {
            Ended::Closed => tracing::debug!("{controller}: connection closed"),
            ended => tracing::warn!("{controller}: connection ended: {ended}"),
        }
    }
}
