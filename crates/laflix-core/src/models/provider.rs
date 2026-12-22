use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Kind of external provider the user can configure. Every provider produces
/// normalized `StreamCandidate`s through the same `StreamProvider` trait.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ProviderKind {
    /// HTTP / HLS / DASH URLs derived from a template (e.g. an external
    /// streaming service or personal media server that exposes direct URLs).
    DirectUrl,
    /// Local folders scanned for media files; titles are matched by filename.
    LocalLibrary,
}

/// A user-configured provider stored in SQLite. `config` is validated by the
/// providers crate for the given `kind` before use.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderRecord {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    #[serde(default)]
    pub config: serde_json::Value,
    pub enabled: bool,
    pub priority: i32,
    pub created_at: DateTime<Utc>,
}

/// Config for `ProviderKind::DirectUrl`.
///
/// `url_template` is rendered with `{id}`, `{type}`, `{season}`, `{episode}`,
/// `{imdb_id}`, `{title}` and must produce an http(s), HLS or DASH URL. The
/// template never points anywhere by default — the user supplies it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirectUrlProviderConfig {
    /// Default template or per-title overrides.
    #[serde(default)]
    pub url_template: Option<String>,
    /// Optional per-title map: `{ "tt0816692": "https://host/movie.mp4" }`.
    #[serde(default)]
    pub entries: Vec<DirectUrlEntry>,
    /// Hint for how the URLs should be interpreted: `auto` detects HLS/DASH by
    /// extension; `http` / `hls` / `dash` force it.
    #[serde(default = "default_auto")]
    pub mode: String,
    /// Optional quality label attached to every candidate from this provider.
    #[serde(default)]
    pub quality: Option<String>,
    /// Optional language label for audio.
    #[serde(default)]
    pub language: Option<String>,
    /// Extra HTTP headers forwarded to the player (e.g. Authorization).
    #[serde(default)]
    pub headers: Vec<ProviderHeader>,
}

fn default_auto() -> String {
    "auto".into()
}

impl Default for DirectUrlProviderConfig {
    fn default() -> Self {
        Self {
            url_template: None,
            entries: Vec::new(),
            mode: default_auto(),
            quality: None,
            language: None,
            headers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirectUrlEntry {
    pub match_id: String,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    pub url: String,
    #[serde(default)]
    pub quality: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderHeader {
    pub name: String,
    pub value: String,
}

/// Config for `ProviderKind::LocalLibrary`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocalLibraryProviderConfig {
    pub roots: Vec<String>,
    #[serde(default = "default_true")]
    pub recursive: bool,
}

fn default_true() -> bool {
    true
}

/// Body for creating / updating a provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUpsert {
    #[serde(rename = "kind")]
    pub kind: ProviderKind,
    pub name: String,
    #[serde(default)]
    pub config: serde_json::Value,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub priority: i32,
}
