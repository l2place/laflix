use serde::{Deserialize, Serialize};

use super::media::{MediaSummary, Video};

/// Transport shape of a playable source.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum SourceType {
    Torrent,
    Magnet,
    Http,
    Hls,
    Dash,
    Local,
    PersonalMedia,
    External,
    Unknown,
}

impl SourceType {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Torrent => "Torrent",
            Self::Magnet => "Magnet",
            Self::Http => "HTTP",
            Self::Hls => "HLS",
            Self::Dash => "MPEG-DASH",
            Self::Local => "Local file",
            Self::PersonalMedia => "Personal media",
            Self::External => "External service",
            Self::Unknown => "Unknown",
        }
    }

    pub fn is_torrent_like(&self) -> bool {
        matches!(self, Self::Torrent | Self::Magnet)
    }

    /// Order used by the default source preference list (highest first).
    pub fn default_preference() -> Vec<SourceType> {
        vec![
            Self::Http,
            Self::Hls,
            Self::Dash,
            Self::Magnet,
            Self::Torrent,
            Self::PersonalMedia,
            Self::Local,
            Self::External,
            Self::Unknown,
        ]
    }
}

/// Whether the source can actually be reached/used right now. `Unverified`
/// means LAFLIX has no evidence either way — the UI must not claim it works.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SourceAvailability {
    Available,
    Unavailable,
    Unverified,
}

/// Whether the configured playback engines can play this source type.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PlaybackCompatibility {
    Supported,
    Unavailable,
    Unknown,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleRef {
    pub id: String,
    pub url: String,
    pub lang: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub format: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StreamBehaviorHints {
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub binge_group: Option<String>,
    #[serde(default)]
    pub video_size: Option<u64>,
    #[serde(default)]
    pub video_hash: Option<String>,
}

/// Normalized stream candidate returned by every provider. Nothing in the UI
/// touches raw provider payloads.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StreamCandidate {
    /// Stable id: `{provider_id}:{index}:{short_hash}`.
    pub id: String,
    pub provider_id: String,
    pub provider_name: String,
    #[serde(default)]
    pub addon_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    pub source_type: SourceType,
    /// Playable target: HTTP(S) URL, magnet URI, or local file path.
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub info_hash: Option<String>,
    #[serde(default)]
    pub quality: Option<String>,
    #[serde(default)]
    pub resolution: Option<String>,
    #[serde(default)]
    pub video_codec: Option<String>,
    #[serde(default)]
    pub audio_codec: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub size_text: Option<String>,
    #[serde(default)]
    pub seeders: Option<u32>,
    #[serde(default)]
    pub subtitles: Vec<SubtitleRef>,
    pub availability: SourceAvailability,
    pub compatibility: PlaybackCompatibility,
    #[serde(default)]
    pub compatibility_note: Option<String>,
    /// Resolver score (higher is better). Recomputed on every resolve.
    #[serde(default)]
    pub score: f32,
    #[serde(default)]
    pub behavior_hints: StreamBehaviorHints,
}

/// Capabilities of the local engines, used to judge playback compatibility
/// without pretending an engine exists.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackCapabilities {
    pub mpv_available: bool,
    pub torrent_engine_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StreamsResponse {
    pub media: MediaSummary,
    #[serde(default)]
    pub episode: Option<Video>,
    pub sources: Vec<StreamCandidate>,
    pub providers_queried: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Resolver preferences mirrored from `StreamingSettings` at request time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvePreferences {
    pub auto_select: bool,
    pub preferred_quality: String,
    pub preferred_languages: Vec<String>,
    pub source_preferences: Vec<SourceType>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResolveOutcome {
    pub sources: Vec<StreamCandidate>,
    /// The candidate the resolver recommends, if any source is compatible.
    #[serde(default)]
    pub recommended: Option<String>,
    /// Per-provider failures collected while resolving (never fatal).
    #[serde(default)]
    pub warnings: Vec<String>,
}
