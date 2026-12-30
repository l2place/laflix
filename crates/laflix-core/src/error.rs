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

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, LaflixError>;
