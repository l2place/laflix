use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::stream::{SourceType, StreamBehaviorHints, StreamCandidate};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PlayerStatus {
    Idle,
    Loading,
    Playing,
    Paused,
    Ended,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
}

/// A track exposed by mpv (`track-list`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaTrack {
    pub id: String,
    pub kind: TrackKind,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub codec: Option<String>,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub external: bool,
    #[serde(default)]
    pub default: bool,
}

/// Snapshot of the active playback session (what is playing, independent of
/// the transient mpv state).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackSessionInfo {
    pub session_id: String,
    pub media_id: String,
    pub media_type: String,
    pub title: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub episode_id: Option<String>,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    #[serde(default)]
    pub episode_title: Option<String>,
    pub provider_id: String,
    pub provider_name: String,
    pub source_type: SourceType,
    pub source_title: String,
    #[serde(default)]
    pub quality: Option<String>,
    #[serde(default)]
    pub behavior_hints: StreamBehaviorHints,
    pub engine: String,
    /// Resolved URL actually handed to the engine (local bridge URL for torrents).
    pub stream_url: Option<String>,
    pub started_at: DateTime<Utc>,
    /// True when playback started from a saved resume position.
    #[serde(default)]
    pub resumed_from: Option<f64>,
    /// Title of the next episode in the same season (for "Next episode").
    #[serde(default)]
    pub next_episode: Option<Box<NextEpisodeRef>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NextEpisodeRef {
    pub video_id: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub title: String,
}

/// JSON payload accepted by `POST /api/player/command`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlayerCommand {
    Play,
    Pause,
    TogglePause,
    Seek { position_seconds: f64 },
    SeekBy { delta_seconds: f64 },
    SetVolume { volume: f64 },
    SetMute { muted: bool },
    SetSpeed { speed: f64 },
    SetFullscreen { fullscreen: bool },
    SetAudioTrack { id: String },
    SetSubtitleTrack { id: String },
    AddSubtitle { url: String, lang: Option<String>, title: Option<String> },
    SetAspectRatio { ratio: String },
    Stop,
}

/// Full player state polled by the player UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    /// Whether a working mpv binary was located at startup.
    pub engine_available: bool,
    pub engine_name: String,
    #[serde(default)]
    pub engine_path: Option<String>,
    #[serde(default)]
    pub engine_version: Option<String>,
    pub status: PlayerStatus,
    #[serde(default)]
    pub session: Option<PlaybackSessionInfo>,
    pub paused: bool,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub fullscreen: bool,
    #[serde(default)]
    pub video_width: Option<u64>,
    #[serde(default)]
    pub video_height: Option<u64>,
    #[serde(default)]
    pub dropped_frames: Option<u64>,
    #[serde(default)]
    pub cache_seconds: Option<f64>,
    #[serde(default)]
    pub tracks: Vec<MediaTrack>,
    #[serde(default)]
    pub aspect_ratio: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
}

impl PlayerState {
    pub fn default_for_engine(available: bool, path: Option<String>, version: Option<String>) -> Self {
        Self {
            engine_available: available,
            engine_name: "mpv".into(),
            engine_path: path,
            engine_version: version,
            status: PlayerStatus::Idle,
            session: None,
            paused: false,
            position_seconds: 0.0,
            duration_seconds: 0.0,
            volume: 100.0,
            muted: false,
            speed: 1.0,
            fullscreen: false,
            video_width: None,
            video_height: None,
            dropped_frames: None,
            cache_seconds: None,
            tracks: Vec::new(),
            aspect_ratio: None,
            error: None,
            updated_at: None,
        }
    }
}

/// Body for `POST /api/play`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayRequest {
    pub source: StreamCandidate,
    pub media_id: String,
    #[serde(rename = "type")]
    pub media_type: String,
    pub title: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub episode_id: Option<String>,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    #[serde(default)]
    pub episode_title: Option<String>,
    /// Resume position in seconds; `None` or 0 starts from the beginning.
    #[serde(default)]
    pub start_position_seconds: Option<f64>,
    #[serde(default)]
    pub next_episode: Option<NextEpisodeRef>,
}

/// Diagnostics snapshot from mpv (`--stats`-style), shown in the player stats panel.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackStats {
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub video_width: Option<u64>,
    pub video_height: Option<u64>,
    pub container_fps: Option<f64>,
    pub estimated_fps: Option<f64>,
    pub dropped_frames: Option<u64>,
    pub display_sync_active: Option<bool>,
    pub cache_seconds: Option<f64>,
    pub demuxer_cache_bytes: Option<u64>,
    pub hardware_decoding: Option<String>,
    pub audio_channels: Option<String>,
    pub audio_sample_rate: Option<u64>,
    pub file_size: Option<u64>,
}
