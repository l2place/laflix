use thiserror::Error;

#[derive(Debug, Error)]
pub enum LaflixError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("database error: {0}")]
    Database(String),

    #[error("network error: {0}")]
    Network(String),

    #[error("blocked address: {0}")]
    Blocked(String),

    #[error("response too large: {0}")]
    TooLarge(String),

    #[error("invalid add-on: {0}")]
    InvalidAddon(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("playback error: {0}")]
    Playback(String),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("unsupported: {0}")]
    Unsupported(String),

    #[error("timed out: {0}")]
    Timeout(String),

    #[error("upstream error: {0}")]
    Upstream(String),

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("{0}")]
    Message(String),
}

impl LaflixError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "io",
            Self::Config(_) => "config",
            Self::Database(_) => "database",
            Self::Network(_) => "network",
            Self::Blocked(_) => "blocked",
            Self::TooLarge(_) => "too_large",
            Self::InvalidAddon(_) => "invalid_addon",
            Self::NotFound(_) => "not_found",
            Self::Playback(_) => "playback",
            Self::InvalidInput(_) => "invalid_input",
            Self::Unsupported(_) => "unsupported",
            Self::Timeout(_) => "timeout",
            Self::Upstream(_) => "upstream",
            Self::Conflict(_) => "conflict",
            Self::Serialization(_) => "serialization",
            Self::Message(_) => "message",
        }
    }
}

pub type Result<T> = std::result::Result<T, LaflixError>;
