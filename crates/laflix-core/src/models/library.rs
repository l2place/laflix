use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::media::{MediaSummary, ProgressSummary};

/// Full playback progress row persisted for resume.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackProgress {
    pub media_id: String,
    pub media_type: String,
    pub title: String,
    pub poster: Option<String>,
    pub year: Option<String>,
    pub addon_id: Option<String>,
    pub episode_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub episode_title: Option<String>,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub completed: bool,
    pub updated_at: DateTime<Utc>,
}

impl PlaybackProgress {
    pub fn percentage(&self) -> f32 {
        if self.duration_seconds <= 0.0 {
            return 0.0;
        }
        ((self.position_seconds / self.duration_seconds).clamp(0.0, 1.0)) as f32
    }

    pub fn summary(&self) -> ProgressSummary {
        ProgressSummary {
            position_seconds: self.position_seconds,
            duration_seconds: self.duration_seconds,
            percentage: self.percentage(),
            episode_id: self.episode_id.clone(),
            season: self.season,
            episode: self.episode,
            updated_at: self.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WatchHistoryEntry {
    pub id: i64,
    pub media_id: String,
    pub media_type: String,
    pub title: String,
    pub poster: Option<String>,
    pub episode_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub episode_title: Option<String>,
    pub watched_at: DateTime<Utc>,
    pub duration_seconds: Option<f64>,
    /// True when the entry came from a completed playback rather than a resume update.
    pub completed: bool,
}

/// Library filter/tab enum used by `/api/library`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LibraryTab {
    Watchlist,
    Favorites,
    Watching,
    Completed,
    RecentlyWatched,
    Collections,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryResponse {
    pub items: Vec<MediaSummary>,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub items: Vec<MediaSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCollectionRequest {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCollectionRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

/// Adds a title to a collection. Metadata is captured at add-time so a
/// collection still renders when the originating add-on is removed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionItemRequest {
    pub media_id: String,
    #[serde(rename = "type")]
    pub media_type: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub addon_id: Option<String>,
}

/// Request body for watchlist / favorites / history mutations.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaRefRequest {
    pub media_id: String,
    #[serde(rename = "type")]
    pub media_type: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub addon_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressUpdateRequest {
    pub media_id: String,
    #[serde(rename = "type")]
    pub media_type: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub addon_id: Option<String>,
    #[serde(default)]
    pub episode_id: Option<String>,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    #[serde(default)]
    pub episode_title: Option<String>,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    #[serde(default)]
    pub completed: Option<bool>,
}

/// Storage report for the Settings → Storage panel.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StorageReport {
    pub data_dir: String,
    pub cache_dir: String,
    pub download_dir: String,
    pub database_bytes: u64,
    pub cache_bytes: u64,
    pub downloads_bytes: u64,
    pub subtitle_cache_bytes: u64,
    pub metadata_cache_entries: u64,
    pub metadata_cache_bytes: u64,
}

/// Export/backup envelope for local user data.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackupPayload {
    pub version: u32,
    pub exported_at: DateTime<Utc>,
    #[serde(default)]
    pub watchlist: Vec<MediaRefRequest>,
    #[serde(default)]
    pub favorites: Vec<MediaRefRequest>,
    #[serde(default)]
    pub progress: Vec<BackupProgressRow>,
    #[serde(default)]
    pub collections: Vec<BackupCollection>,
    #[serde(default)]
    pub settings: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackupProgressRow {
    pub media_id: String,
    #[serde(rename = "type")]
    pub media_type: String,
    pub title: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub episode_id: Option<String>,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    #[serde(default)]
    pub episode_title: Option<String>,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    #[serde(default)]
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackupCollection {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub items: Vec<MediaRefRequest>,
}
