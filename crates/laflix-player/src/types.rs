//! Public contract types for the LAFLIX mpv playback engine.

use std::path::PathBuf;

use laflix_core::models::{MediaTrack, PlaybackStats};

/// Options applied on top of a `loadfile` command.
#[derive(Debug, Clone, Default)]
pub struct MpvLoadOptions {
    /// Start position in seconds. Values `<= 0` or non-finite are ignored.
    pub start_seconds: Option<f64>,
    /// Extra HTTP headers applied through `http-header-fields`.
    pub http_headers: Vec<(String, String)>,
    /// External subtitle files as `(path, lang, title)`.
    pub subtitle_files: Vec<(PathBuf, String, String)>,
    /// Subtitle scale as a percentage (`100` = default size).
    pub subtitle_scale: Option<u32>,
    /// Preferred audio language (`alang`).
    pub audio_language: Option<String>,
    /// Preferred subtitle language (`slang`); when absent subtitles stay off.
    pub subtitle_language: Option<String>,
}

/// Events broadcast by [`crate::MpvEngine`] subscribers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MpvEvent {
    /// mpv finished loading the current file (`file-loaded`).
    FileLoaded,
    /// mpv unloaded the current file (`end-file`); `reason` is mpv's reason
    /// string (`eof`, `stop`, `quit`, `error`, `redirect`, `unknown`).
    Ended { reason: String },
    /// Playback error detail; also emitted after an `end-file` with reason
    /// `error`.
    Error(String),
    /// The IPC connection closed and the engine is no longer usable.
    Exited,
}

/// Point-in-time view of mpv state, updated from observed properties and events.
#[derive(Debug, Clone, Default)]
pub struct MpvSnapshot {
    pub alive: bool,
    pub idle: bool,
    pub paused: bool,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub fullscreen: bool,
    /// Track ids as strings (`"1"`, `"2"`, `"no"`, `"auto"`).
    pub tracks: Vec<MediaTrack>,
    pub current_audio_id: Option<String>,
    pub current_subtitle_id: Option<String>,
    pub current_video_id: Option<String>,
    pub video_width: Option<u64>,
    pub video_height: Option<u64>,
    pub dropped_frames: Option<u64>,
    pub cache_seconds: Option<f64>,
    pub aspect_ratio: Option<String>,
    pub ended: bool,
    pub last_error: Option<String>,
    pub stats: PlaybackStats,
}
