use serde::{Deserialize, Serialize};

/// One error type for every LAFLIX subsystem. The API layer maps `status()`
/// and `code()` straight onto the HTTP response so clients can branch on code
/// instead of parsing prose.
#[derive(Debug, Clone, thiserror::Error, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum LaflixError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("blocked url: {0}")]
    BlockedUrl(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("unavailable: {0}")]
    Unavailable(String),
    #[error("timed out: {0}")]
    Timeout(String),
    #[error("upstream error: {0}")]
    Upstream(String),
    #[error("database error: {0}")]
    Database(String),
    #[error("i/o error: {0}")]
    Io(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("{0}")]
    Other(String),
}

impl LaflixError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::InvalidInput(_) => "invalid_input",
            Self::Validation(_) => "validation_failed",
            Self::Network(_) => "network_error",
            Self::BlockedUrl(_) => "blocked_url",
            Self::PermissionDenied(_) => "permission_denied",
            Self::Unavailable(_) => "unavailable",
            Self::Timeout(_) => "timeout",
            Self::Upstream(_) => "upstream_error",
            Self::Database(_) => "database_error",
            Self::Io(_) => "io_error",
            Self::Conflict(_) => "conflict",
            Self::Unauthorized(_) => "unauthorized",
            Self::Unsupported(_) => "unsupported",
            Self::Other(_) => "error",
        }
    }

    /// HTTP status used by `laflix-api` when this error reaches the boundary.
    pub fn status(&self) -> u16 {
        match self {
            Self::NotFound(_) => 404,
            Self::InvalidInput(_) | Self::Validation(_) => 400,
            Self::BlockedUrl(_) | Self::PermissionDenied(_) | Self::Unauthorized(_) => 403,
            Self::Unavailable(_) | Self::Unsupported(_) => 503,
            Self::Timeout(_) => 504,
            Self::Conflict(_) => 409,
            Self::Network(_) | Self::Upstream(_) | Self::Database(_) | Self::Io(_) | Self::Other(_) => {
                500
            }
        }
    }
}

pub type Result<T> = std::result::Result<T, LaflixError>;
