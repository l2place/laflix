use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Content type as understood by LAFLIX. Mirrors the Stremio type vocabulary
/// where it overlaps (`movie`, `series`, `channel`, `tv`) and adds `anime`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum MediaType {
    Movie,
    Series,
    Anime,
    Channel,
    Tv,
    Other,
}

impl MediaType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "series",
            Self::Anime => "anime",
            Self::Channel => "channel",
            Self::Tv => "tv",
            Self::Other => "other",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "movie" | "movies" => Self::Movie,
            "series" | "show" | "shows" | "tvshow" => Self::Series,
            "anime" => Self::Anime,
            "channel" => Self::Channel,
            "tv" => Self::Tv,
            _ => Self::Other,
        }
    }

    /// Series-like content has episodes and seasons.
    pub fn is_episodic(&self) -> bool {
        matches!(self, Self::Series | Self::Anime | Self::Tv | Self::Channel)
    }
}

impl fmt::Display for MediaType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for MediaType {
    fn from(value: &str) -> Self {
        Self::parse(value)
    }
}

/// Compact progress marker attached to cards.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProgressSummary {
    pub position_seconds: f64,
    pub duration_seconds: f64,
    /// 0.0 – 1.0
    pub percentage: f32,
    pub episode_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub updated_at: DateTime<Utc>,
}

/// Card-sized media record. Metadata fields come from add-ons; user flags are
/// enriched by the API from SQLite before the record is sent to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaSummary {
    pub id: String,
    #[serde(rename = "type")]
    pub media_type: MediaType,
    pub name: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub release_info: Option<String>,
    #[serde(default)]
    pub imdb_rating: Option<f32>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub runtime: Option<String>,
    /// Add-on that supplied this record (for provenance / stream lookups).
    #[serde(default)]
    pub addon_id: Option<String>,
    #[serde(default)]
    pub catalog_id: Option<String>,
    // ---- user state (enriched) ----
    #[serde(default)]
    pub in_watchlist: bool,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub watched: bool,
    #[serde(default)]
    pub progress: Option<ProgressSummary>,
}

impl MediaSummary {
    pub fn new(id: impl Into<String>, media_type: MediaType, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            media_type,
            name: name.into(),
            poster: None,
            background: None,
            logo: None,
            year: None,
            release_info: None,
            imdb_rating: None,
            genres: Vec::new(),
            description: None,
            runtime: None,
            addon_id: None,
            catalog_id: None,
            in_watchlist: false,
            is_favorite: false,
            watched: false,
            progress: None,
        }
    }
}

/// One episode (or one item in a series' video list, as Stremio calls it).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    #[serde(default)]
    pub released: Option<String>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub rating: Option<f32>,
}

impl Video {
    pub fn label(&self) -> String {
        match (self.season, self.episode) {
            (Some(s), Some(e)) if s > 0 => format!("S{:02}E{:02}", s, e),
            (_, Some(e)) => format!("E{:02}", e),
            _ => self.title.clone(),
        }
    }
}

/// Full metadata record for a detail page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaDetail {
    #[serde(flatten)]
    pub media: MediaSummary,
    #[serde(default)]
    pub cast: Vec<String>,
    #[serde(default)]
    pub director: Vec<String>,
    #[serde(default)]
    pub writer: Vec<String>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub awards: Option<String>,
    #[serde(default)]
    pub website: Option<String>,
    #[serde(default)]
    pub videos: Vec<Video>,
    #[serde(default)]
    pub similar: Vec<MediaSummary>,
    #[serde(default)]
    pub trailer_youtube_ids: Vec<String>,
    /// Add-ons that returned metadata for this title.
    #[serde(default)]
    pub sources: Vec<String>,
}

impl MetaDetail {
    pub fn from_summary(media: MediaSummary) -> Self {
        Self {
            media,
            cast: Vec::new(),
            director: Vec::new(),
            writer: Vec::new(),
            country: None,
            awards: None,
            website: None,
            videos: Vec::new(),
            similar: Vec::new(),
            trailer_youtube_ids: Vec::new(),
            sources: Vec::new(),
        }
    }
}

/// Catalog descriptor advertised by an add-on manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogDef {
    pub addon_id: String,
    pub addon_name: String,
    #[serde(rename = "type")]
    pub media_type: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub extra_supported: Vec<String>,
    #[serde(default)]
    pub genres: Vec<String>,
}

/// One page of a catalog.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPage {
    pub addon_id: String,
    pub catalog_id: String,
    pub media_type: MediaType,
    pub name: String,
    pub items: Vec<MediaSummary>,
    #[serde(default)]
    pub has_more: bool,
    pub skip: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SectionLayout {
    Poster,
    Wide,
    Continue,
}

/// A resolved homepage / discover row ready to render.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSection {
    pub id: String,
    pub title: String,
    pub layout: SectionLayout,
    pub items: Vec<MediaSummary>,
    #[serde(default)]
    pub catalog: Option<CatalogRefDto>,
    #[serde(default)]
    pub total: Option<u32>,
}

/// Serializable reference to the catalog that produced a section, used by the
/// UI to open "see all" pages.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRefDto {
    pub addon_id: String,
    #[serde(rename = "type")]
    pub media_type: String,
    pub id: String,
    pub name: String,
    /// Set when the section was produced by a genre-filtered catalog request.
    #[serde(default)]
    pub genre: Option<String>,
}

/// Engine/subsystem readiness reported alongside the homepage so the UI can
/// show honest states (e.g. "mpv not found", "no add-ons installed").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub addons_installed: usize,
    pub addons_enabled: usize,
    pub catalog_capable_addons: usize,
    pub stream_capable_addons: usize,
    pub mpv_available: bool,
    pub mpv_path: Option<String>,
    pub torrent_engine_available: bool,
    pub default_download_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HomeResponse {
    pub hero: Vec<MediaSummary>,
    pub sections: Vec<CatalogSection>,
    pub status: SystemStatus,
    /// Non-fatal problems encountered while assembling the page (e.g. an
    /// add-on timed out). Surfaced as a quiet banner, never hidden.
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Free-form filter/sort options passed through from the Discover UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverFilters {
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub min_rating: Option<f32>,
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub query: String,
    pub results: Vec<MediaSummary>,
    #[serde(default)]
    pub sections: Vec<CatalogSection>,
    #[serde(default)]
    pub suggestions: Vec<String>,
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Client-side search history entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchHistoryEntry {
    pub query: String,
    pub searched_at: DateTime<Utc>,
}
