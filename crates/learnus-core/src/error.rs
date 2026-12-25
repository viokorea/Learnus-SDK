//! Stable, data-free errors for language and logging boundaries.
use serde::Serialize;
use std::fmt;

/// Result of a LearnUs operation.
pub type Result<T> = std::result::Result<T, Fault>;

/// No variant contains a URL, page, cookie, path or nested transport error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    /// No approved session or an initial sign-in page.
    Auth,
    /// A previously verified session now requires sign-in. Discoveries are invalidated.
    Expired,
    /// The server denied access.
    Forbidden,
    /// Origin, storage permission or resource safety checks failed.
    Restricted,
    /// Unknown, stale or absent record.
    Missing,
    /// Recognized operation unavailable for this resource or response.
    Unsupported,
    /// Expected content was absent from an otherwise recognized page.
    Empty,
    /// Unexpected markup, invalid encoding or malformed response.
    Parse,
    /// Transport failure or exhausted server-error retries.
    Network,
    /// Rate limited, queue full or server cooldown in progress.
    Busy,
    /// Client or worker cancellation was requested.
    Cancelled,
    /// Archive worker was paused by its owner.
    Paused,
    /// A page, file or collection exceeded a configured safety bound.
    Limit,
    /// A body was truncated or part of a history listing was unreadable.
    Partial,
    /// An HTTP deadline expired.
    Timeout,
    /// Invalid configuration, filter or fixture envelope.
    Invalid,
    /// Local client state is no longer accessible.
    Closed,
    /// The consumer could not accept a chunk.
    Sink,
}
impl Fault {
    pub(crate) fn read_error(error: std::io::Error) -> Fault {
        if error.kind() == std::io::ErrorKind::TimedOut
            || error
                .get_ref()
                .and_then(|e| e.downcast_ref::<reqwest::Error>())
                .is_some_and(reqwest::Error::is_timeout)
        {
            Self::Timeout
        } else {
            Self::Partial
        }
    }

    /// Language-independent code, also used as the CLI error and Python exception code.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::Expired => "expired",
            Self::Forbidden => "forbidden",
            Self::Restricted => "restricted",
            Self::Missing => "missing",
            Self::Unsupported => "unsupported",
            Self::Empty => "empty",
            Self::Parse => "parse",
            Self::Network => "network",
            Self::Busy => "busy",
            Self::Cancelled => "cancelled",
            Self::Paused => "paused",
            Self::Limit => "limit",
            Self::Partial => "partial",
            Self::Timeout => "timeout",
            Self::Invalid => "invalid",
            Self::Closed => "closed",
            Self::Sink => "sink",
        }
    }
    pub(crate) fn terminal(self) -> bool {
        matches!(
            self,
            Self::Auth | Self::Expired | Self::Cancelled | Self::Paused | Self::Closed
        )
    }
}
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
impl std::error::Error for Fault {}
impl From<reqwest::Error> for Fault {
    fn from(err: reqwest::Error) -> Self {
        if err.is_timeout() {
            Self::Timeout
        } else if err.is_decode() {
            Self::Parse
        } else {
            Self::Network
        }
    }
}
