//! Embedded (in-window) playback engine.
//!
//! The in-app player plays media inside the webview using an HTML `<video>`
//! element. Direct progressive MP4/WebM URLs are handed to the browser as-is;
//! everything else (HLS, DASH, MKV/HEVC files, torrents, local files) is turned
//! into a local fragmented HLS stream by FFmpeg, stored under
//! `<cache>/hls/<session>/<epoch>/` and served to the authenticated frontend.
//!
//! Seeking and audio-track switching for transcoded streams restart FFmpeg at
//! the requested position (new epoch directory) which keeps the implementation
//! deterministic and bounds disk usage to the current playback window.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use laflix_core::{
    AppPaths, LaflixError, NextEpisodeRef, PlayRequest, Result, SourceType, StreamBehaviorHints,
    TorrentOptions, TorrentStreamRequest,
};
use laflix_database::Database;
use laflix_security::{validate_url, UrlPolicy};
use laflix_torrent::TorrentEngine;
use serde::{Deserialize, Serialize};
use crate::subtitle_sync::{
    analyze_alignment, SyncSubtitleRequest, SyncSubtitleResult, SYNC_MAX_WINDOW_SECONDS,
    SYNC_SAMPLE_RATE,
};
use serde_json::Value;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const PLAYLIST_NAME: &str = "index.m3u8";
const HLS_TIME: &str = "4";
/// Turbo streams use shorter segments so the first playlist entry appears
/// quickly (a 2 s output segment at 50x covers 100 s of source).
const HLS_TIME_TURBO: &str = "2";
const DIRECT_EXTENSIONS: [&str; 5] = ["mp4", "webm", "m4v", "mov", "ogv"];

/// Chromium/WebView2 throw NotSupportedError when `HTMLMediaElement.playbackRate`
/// is set above 16, so native playback is capped here.
pub const NATIVE_MAX_SPEED: f64 = 16.0;
/// Fastest FFmpeg time-compressed stream (`atempo` accepts up to 100x).
pub const MAX_STREAM_SPEED: f64 = 50.0;
/// Slowest speed accepted by the playback-speed command (matches the UI).
pub const MIN_SPEED: f64 = 0.5;

/// Map a requested playback speed to the multiplier baked into the HLS stream.
/// Speeds the media element can handle natively stay on a 1x stream; speeds
/// above [`NATIVE_MAX_SPEED`] are compressed by FFmpeg instead.
pub fn stream_speed_for(speed: f64) -> f64 {
    if speed > NATIVE_MAX_SPEED {
        speed
    } else {
        1.0
    }
}

/// FFmpeg/FFprobe pair discovered on the machine.
#[derive(Debug, Clone)]
pub struct FfmpegTools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub version: Option<String>,
}

impl FfmpegTools {
    pub fn ffmpeg_path(&self) -> String {
        self.ffmpeg.to_string_lossy().to_string()
    }
}

fn binary_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let exe = binary_name(name);
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(&exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(local) = dirs::data_local_dir() {
        dirs.push(local.join("Programs").join("ffmpeg").join("bin"));
        // Destination used by the Windows installer's automatic FFmpeg setup.
        dirs.push(local.join("LAFLIX").join("ffmpeg").join("bin"));
    }
    if let Some(program_files) = std::env::var_os("ProgramFiles") {
        dirs.push(PathBuf::from(program_files).join("ffmpeg").join("bin"));
    }
    #[cfg(windows)]
    {
        dirs.push(PathBuf::from(r"C:\ffmpeg\bin"));
    }
    #[cfg(not(windows))]
    {
        for p in ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin", "/snap/bin"] {
            dirs.push(PathBuf::from(p));
        }
    }
    dirs
}

fn find_tool(name: &str, env_var: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env_var).map(PathBuf::from) {
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(path) = find_in_path(name) {
        return Some(path);
    }
    let exe = binary_name(name);
    for dir in candidate_dirs() {
        let candidate = dir.join(&exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn sibling_tool(ffmpeg: &Path, name: &str) -> Option<PathBuf> {
    let dir = ffmpeg.parent()?;
    let candidate = dir.join(binary_name(name));
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

/// Locate FFmpeg and FFprobe. Both are required for the transcoding pipeline;
/// when either is missing the embedded player still supports direct MP4/WebM.
pub async fn discover_ffmpeg_tools() -> Option<FfmpegTools> {
    let ffmpeg = find_tool("ffmpeg", "LAFLIX_FFMPEG_PATH")?;
    let ffprobe = std::env::var_os("LAFLIX_FFPROBE_PATH")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| sibling_tool(&ffmpeg, "ffprobe"))
        .or_else(|| find_tool("ffprobe", "LAFLIX_FFPROBE_PATH"))?;
    let version = probe_version(&ffmpeg).await;
    Some(FfmpegTools {
        ffmpeg,
        ffprobe,
        version,
    })
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW: FFmpeg/FFprobe are console programs. Without this flag
    // Windows allocates (and focuses) a black console window for every child.
    command.as_std_mut().creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide_console(_command: &mut Command) {}

async fn probe_version(ffmpeg: &Path) -> Option<String> {
    let mut command = Command::new(ffmpeg);
    command.arg("-version").stdin(Stdio::null());
    hide_console(&mut command);
    let output = tokio::time::timeout(Duration::from_secs(4), command.output())
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().next().map(|l| l.trim().to_string()).filter(|l| !l.is_empty())
}

// ------------------------------------------------------------------- models

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebAudioTrack {
    /// Global FFprobe stream index used for `-map 0:<index>`.
    pub index: i64,
    pub title: Option<String>,
    pub language: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<u32>,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPlayerSession {
    pub session_id: String,
    /// `direct` (browser plays the URL) or `hls` (local FFmpeg-backed HLS).
    pub mode: String,
    /// `preparing` | `ready` | `error`
    pub status: String,
    /// Remote URL for `direct`, or `/api/webplayer/hls/<sid>/<epoch>/index.m3u8`.
    pub stream_url: String,
    /// Absolute media time that corresponds to `video.currentTime === 0`.
    pub start_offset_seconds: f64,
    pub duration_seconds: f64,
    pub audio_tracks: Vec<WebAudioTrack>,
    pub media_id: String,
    pub media_type: String,
    pub title: String,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub episode_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub episode_title: Option<String>,
    pub provider_id: String,
    pub provider_name: String,
    pub source_type: SourceType,
    pub source_title: String,
    pub quality: Option<String>,
    pub seeders: Option<u32>,
    pub behavior_hints: StreamBehaviorHints,
    pub next_episode: Option<NextEpisodeRef>,
    pub resumed_from: Option<f64>,
    pub error: Option<String>,
    pub started_at: DateTime<Utc>,
    pub epoch: u64,
    pub ffmpeg_used: bool,
    /// How much faster the stream timeline advances than source media time.
    /// `1.0` normally; `>1.0` when FFmpeg pre-accelerates playback (above 16x).
    pub stream_speed: f64,
    pub torrent_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum WebPlayerCommand {
    Seek { position_seconds: f64 },
    SetAudio { index: i64, #[serde(default)] position_seconds: f64 },
    /// Change playback speed. Values above [`NATIVE_MAX_SPEED`] restart FFmpeg
    /// with a time-compressed stream at `position_seconds` (source media time);
    /// returning to a native speed restarts a normal 1x stream.
    SetSpeed { speed: f64, #[serde(default)] position_seconds: Option<f64> },
    /// Abort an in-flight `/api/webplayer/start` (torrent metadata fetch,
    /// FFprobe probe, ...). Returns `null`. No-op when nothing is starting.
    CancelStart,
    Stop,
}

#[derive(Debug, Clone, Default)]
struct ProbeAudio {
    index: i64,
    codec: Option<String>,
    channels: Option<u32>,
    language: Option<String>,
    title: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ProbeInfo {
    duration: Option<f64>,
    video_codec: Option<String>,
    audio: Vec<ProbeAudio>,
}

struct LiveSession {
    info: WebPlayerSession,
    /// Generation of the start that published this session (lets a racing
    /// `cancelStart` stop a session that committed after it was requested).
    start_generation: u64,
    input: String,
    probe: ProbeInfo,
    video_copy: bool,
    audio_index: Option<i64>,
    child: Option<Child>,
    /// `<cache>/hls/<session_id>`
    root_dir: Option<PathBuf>,
    /// Current epoch output directory.
    epoch_dir: Option<PathBuf>,
    log_path: Option<PathBuf>,
    /// True while this session owns the torch bridge and should stop it.
    owns_torrent: bool,
}

#[derive(Default)]
struct WebInner {
    live: Option<LiveSession>,
}

// ------------------------------------------------------------------ helpers

/// True when the URL points at a progressive container the webview can play
/// natively (MP4/WebM family) without FFmpeg.
pub fn is_direct_media_url(url: &str) -> bool {
    let without_fragment = url.split('#').next().unwrap_or(url);
    let without_query = without_fragment.split('?').next().unwrap_or(without_fragment);
    let last = without_query.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    DIRECT_EXTENSIONS.iter().any(|ext| last.ends_with(&format!(".{ext}")))
}

/// FFmpeg HLS segment file name (`seg_00001.ts`).
pub fn is_segment_file(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("seg_") else { return false };
    let Some(digits) = rest.strip_suffix(".ts") else { return false };
    !digits.is_empty() && digits.len() <= 8 && digits.chars().all(|c| c.is_ascii_digit())
}

pub fn is_safe_session_component(value: &str) -> bool {
    value.len() >= 8
        && value.len() <= 64
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn is_safe_epoch(epoch: &str) -> bool {
    let Some(rest) = epoch.strip_prefix('e') else { return false };
    !rest.is_empty() && rest.len() <= 6 && rest.chars().all(|c| c.is_ascii_digit())
}

fn playlist_has_media(path: &Path) -> bool {
    match std::fs::read_to_string(path) {
        Ok(text) => text.contains("#EXTINF") && text.contains(".ts"),
        Err(_) => false,
    }
}

fn tail_text(path: &Path, max_chars: usize) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return String::new();
    };
    let trimmed = text.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    let start = chars.len().saturating_sub(max_chars);
    chars[start..].iter().collect::<String>().replace('\n', " | ")
}

/// Parse the JSON produced by `ffprobe -print_format json -show_format -show_streams`.
pub fn parse_probe_json(value: &Value) -> ProbeInfo {
    let mut info = ProbeInfo::default();
    info.duration = value
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0);
    if let Some(streams) = value.get("streams").and_then(Value::as_array) {
        for stream in streams {
            let kind = stream.get("codec_type").and_then(Value::as_str).unwrap_or("");
            match kind {
                "video" => {
                    if info.video_codec.is_none() {
                        info.video_codec = stream
                            .get("codec_name")
                            .and_then(Value::as_str)
                            .map(|s| s.to_ascii_lowercase());
                    }
                }
                "audio" => {
                    let Some(index) = stream.get("index").and_then(Value::as_i64) else { continue };
                    let codec = stream
                        .get("codec_name")
                        .and_then(Value::as_str)
                        .map(|s| s.to_ascii_lowercase());
                    let channels = stream.get("channels").and_then(Value::as_u64).map(|c| c as u32);
                    let tags = stream.get("tags");
                    let language = tags
                        .and_then(|t| t.get("language"))
                        .and_then(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    let title = tags
                        .and_then(|t| t.get("title"))
                        .and_then(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    info.audio.push(ProbeAudio {
                        index,
                        codec,
                        channels,
                        language,
                        title,
                    });
                }
                _ => {}
            }
        }
    }
    info
}

/// Pick the default audio stream: preferred language match, otherwise the first
/// audio stream. Returns its global stream index.
pub fn pick_default_audio(probe: &ProbeInfo, preferred_language: &str) -> Option<i64> {
    let wanted = preferred_language.trim().to_ascii_lowercase();
    if !wanted.is_empty() {
        let matched = probe.audio.iter().find(|a| {
            a.language
                .as_deref()
                .map(|l| {
                    let l = l.to_ascii_lowercase();
                    l == wanted || wanted.starts_with(&l) || l.starts_with(&wanted)
                })
                .unwrap_or(false)
        });
        if let Some(found) = matched {
            return Some(found.index);
        }
    }
    probe.audio.first().map(|a| a.index)
}

fn audio_tracks_from_probe(probe: &ProbeInfo, selected: Option<i64>) -> Vec<WebAudioTrack> {
    probe
        .audio
        .iter()
        .enumerate()
        .map(|(i, a)| WebAudioTrack {
            index: a.index,
            title: a.title.clone(),
            language: a.language.clone(),
            codec: a.codec.clone(),
            channels: a.channels,
            selected: selected == Some(a.index) || (selected.is_none() && i == 0),
        })
        .collect()
}

// ------------------------------------------------------------------- player

#[derive(Default)]
struct StartControl {
    /// Monotonic start identifier so a finished start never clears the
    /// in-progress flag of a newer one.
    generation: u64,
    token: CancellationToken,
    in_progress: bool,
}

/// Clears the in-progress flag when the start handler returns, is cancelled,
/// or is dropped because the client disconnected.
struct StartFinish<'a> {
    player: &'a WebPlayer,
    generation: u64,
}

impl Drop for StartFinish<'_> {
    fn drop(&mut self) {
        let mut ctl = self.player.start_ctl.lock();
        if ctl.generation == self.generation {
            ctl.in_progress = false;
        }
    }
}

pub struct WebPlayer {
    db: Arc<Database>,
    torrent: Option<Arc<TorrentEngine>>,
    paths: AppPaths,
    tools: Option<FfmpegTools>,
    inner: Mutex<WebInner>,
    /// Serialises `start()` calls. Network work happens without holding
    /// `inner`, so `state()`/`command()` stay responsive during a slow start.
    start_gate: Mutex<()>,
    start_ctl: parking_lot::Mutex<StartControl>,
}

impl WebPlayer {
    pub fn new(
        db: Arc<Database>,
        torrent: Option<Arc<TorrentEngine>>,
        paths: AppPaths,
        tools: Option<FfmpegTools>,
    ) -> Self {
        Self {
            db,
            torrent,
            paths,
            tools,
            inner: Mutex::new(WebInner::default()),
            start_gate: Mutex::new(()),
            start_ctl: parking_lot::Mutex::new(StartControl::default()),
        }
    }

    /// Begin a start attempt, cancelling any previous in-flight start it
    /// supersedes. Returns `(generation, token)`.
    fn begin_start(&self) -> (u64, CancellationToken) {
        let mut ctl = self.start_ctl.lock();
        ctl.token.cancel();
        ctl.generation = ctl.generation.wrapping_add(1);
        let token = CancellationToken::new();
        ctl.token = token.clone();
        ctl.in_progress = true;
        (ctl.generation, token)
    }

    /// Cancel an in-flight start (torrent metadata fetch, FFprobe probe, ...).
    /// Returns the cancelled generation when a start was pending, so callers
    /// can also stop a session that committed in the same instant. Safe to
    /// call when idle.
    pub fn cancel_start(&self) -> Option<u64> {
        let mut ctl = self.start_ctl.lock();
        if !ctl.in_progress {
            return None;
        }
        ctl.token.cancel();
        ctl.in_progress = false;
        Some(ctl.generation)
    }

    pub fn start_pending(&self) -> bool {
        self.start_ctl.lock().in_progress
    }

    pub fn ffmpeg_available(&self) -> bool {
        self.tools.is_some()
    }

    pub fn ffmpeg_path(&self) -> Option<String> {
        self.tools.as_ref().map(|t| t.ffmpeg_path())
    }

    pub fn ffmpeg_version(&self) -> Option<String> {
        self.tools.as_ref().and_then(|t| t.version.clone())
    }

    async fn kill_child(child: &mut Option<Child>) {
        if let Some(mut proc) = child.take() {
            let _ = proc.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(2), proc.wait()).await;
        }
    }

    async fn stop_locked(&self, inner: &mut WebInner) {
        let Some(mut live) = inner.live.take() else { return };
        Self::kill_child(&mut live.child).await;
        if live.owns_torrent {
            if let (Some(engine), Some(id)) = (&self.torrent, live.info.torrent_id.as_deref()) {
                let cleanup = self
                    .db
                    .get_settings()
                    .await
                    .map(|s| s.streaming.torrent_stop_after_playback)
                    .unwrap_or(true);
                if let Err(err) = engine.stop(id, cleanup).await {
                    tracing::warn!(%err, torrent = id, "web player could not stop torrent");
                }
            }
        }
        if let Some(root) = &live.root_dir {
            let _ = tokio::fs::remove_dir_all(root).await;
        }
    }

    pub async fn stop(&self) {
        self.cancel_start();
        let mut inner = self.inner.lock().await;
        self.stop_locked(&mut inner).await;
    }

    pub async fn shutdown(&self) {
        self.stop().await;
    }

    fn refresh_live(live: &mut LiveSession) {
        if live.info.mode != "hls" {
            return;
        }
        let mut exited: Option<std::process::ExitStatus> = None;
        if let Some(child) = live.child.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => exited = Some(status),
                Ok(None) => {}
                Err(err) => {
                    tracing::warn!(%err, "web player could not poll ffmpeg");
                }
            }
        }
        if let Some(status) = exited {
            live.child = None;
            if !status.success() && live.info.error.is_none() {
                let detail = live
                    .log_path
                    .as_deref()
                    .map(|p| tail_text(p, 280))
                    .unwrap_or_default();
                live.info.status = "error".into();
                live.info.error = Some(if detail.is_empty() {
                    format!("FFmpeg stopped unexpectedly ({status})")
                } else {
                    format!("FFmpeg stopped unexpectedly ({status}): {detail}")
                });
            }
        }
        let ready = live
            .epoch_dir
            .as_ref()
            .map(|dir| playlist_has_media(&dir.join(PLAYLIST_NAME)))
            .unwrap_or(false);
        if ready {
            if live.info.status == "preparing" {
                live.info.status = "ready".into();
            }
        } else if live.child.is_none() && live.info.error.is_none() && live.info.status == "preparing" {
            let detail = live
                .log_path
                .as_deref()
                .map(|p| tail_text(p, 280))
                .unwrap_or_default();
            live.info.status = "error".into();
            live.info.error = Some(if detail.is_empty() {
                "FFmpeg produced no playable segments".into()
            } else {
                format!("FFmpeg produced no playable segments: {detail}")
            });
        }
    }

    pub async fn state(&self) -> Option<WebPlayerSession> {
        let mut inner = self.inner.lock().await;
        let live = inner.live.as_mut()?;
        Self::refresh_live(live);
        Some(live.info.clone())
    }

    async fn resolve_input(
        &self,
        req: &PlayRequest,
        settings: &laflix_core::Settings,
        cancel: &CancellationToken,
    ) -> Result<ResolvedInput> {
        let source = &req.source;
        let url = source.url.clone().filter(|u| !u.trim().is_empty());
        let allow_private = UrlPolicy { allow_private_network: true };
        match source.source_type {
            SourceType::Http => {
                let raw = url.ok_or_else(|| LaflixError::InvalidInput("source has no URL".into()))?;
                let parsed = validate_url(&raw, &allow_private)?;
                let text = parsed.to_string();
                if is_direct_media_url(&text) {
                    Ok(ResolvedInput::Direct(text))
                } else {
                    Ok(ResolvedInput::Transcode { input: text, torrent_id: None })
                }
            }
            SourceType::Hls | SourceType::Dash => {
                let raw = url.ok_or_else(|| LaflixError::InvalidInput("source has no URL".into()))?;
                let parsed = validate_url(&raw, &allow_private)?;
                Ok(ResolvedInput::Transcode { input: parsed.to_string(), torrent_id: None })
            }
            SourceType::Local | SourceType::PersonalMedia => {
                let raw = url.ok_or_else(|| LaflixError::InvalidInput("source has no target".into()))?;
                if raw.starts_with("http://") || raw.starts_with("https://") {
                    let parsed = validate_url(&raw, &allow_private)?;
                    let text = parsed.to_string();
                    if is_direct_media_url(&text) {
                        Ok(ResolvedInput::Direct(text))
                    } else {
                        Ok(ResolvedInput::Transcode { input: text, torrent_id: None })
                    }
                } else {
                    let path = PathBuf::from(&raw);
                    let meta = tokio::fs::metadata(&path)
                        .await
                        .map_err(|e| LaflixError::Unavailable(format!("media file is not accessible: {e}")))?;
                    if !meta.is_file() {
                        return Err(LaflixError::Unavailable("local media target is not a file".into()));
                    }
                    Ok(ResolvedInput::Transcode { input: raw, torrent_id: None })
                }
            }
            SourceType::Magnet | SourceType::Torrent => {
                let engine = self
                    .torrent
                    .as_ref()
                    .ok_or_else(|| LaflixError::Unavailable("torrent engine is not available".into()))?;
                let magnet = url.filter(|u| u.starts_with("magnet:"));
                let info_hash = source.info_hash.clone().filter(|h| !h.trim().is_empty());
                if magnet.is_none() && info_hash.is_none() {
                    return Err(LaflixError::Unsupported(
                        ".torrent file URLs are not supported directly; use a magnet link or info hash".into(),
                    ));
                }
                let status = engine
                    .start_cancellable(
                        TorrentStreamRequest { magnet, info_hash, file_index: None },
                        TorrentOptions {
                            max_download_kbps: settings.streaming.torrent_max_download_kbps,
                            max_upload_kbps: 0,
                            listen_port: settings.streaming.torrent_listen_port,
                            piece_deadline_ms: settings.streaming.torrent_piece_deadline_ms,
                        },
                        Some(cancel.clone()),
                    )
                    .await?;
                let stream_url = status
                    .stream_url
                    .clone()
                    .ok_or_else(|| LaflixError::Unavailable("torrent stream URL was not published".into()))?;
                Ok(ResolvedInput::Transcode {
                    input: stream_url,
                    torrent_id: Some(status.id),
                })
            }
            SourceType::External => Err(LaflixError::Unsupported(
                "external targets cannot be played inside LAFLIX".into(),
            )),
            SourceType::Unknown => Err(LaflixError::Unsupported("unknown source type".into())),
        }
    }

    async fn run_ffprobe(&self, input: &str) -> Result<ProbeInfo> {
        let tools = self
            .tools
            .as_ref()
            .ok_or_else(|| LaflixError::Unavailable("FFmpeg/FFprobe was not found".into()))?;
        let mut command = Command::new(&tools.ffprobe);
        command
            .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", input])
            .stdin(Stdio::null())
            .kill_on_drop(true);
        hide_console(&mut command);
        let output = tokio::time::timeout(Duration::from_secs(30), command.output())
        .await
        .map_err(|_| LaflixError::Timeout("FFprobe timed out while reading the media streams".into()))?
        .map_err(|e| LaflixError::Io(format!("could not run FFprobe: {e}")))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            let snippet: String = err.trim().chars().take(300).collect();
            return Err(LaflixError::Upstream(format!(
                "FFprobe could not read this source{}",
                if snippet.is_empty() { String::new() } else { format!(": {snippet}") }
            )));
        }
        let value: Value = serde_json::from_slice(&output.stdout)
            .map_err(|e| LaflixError::Upstream(format!("could not parse FFprobe output: {e}")))?;
        Ok(parse_probe_json(&value))
    }

    #[allow(clippy::too_many_arguments)]
    async fn spawn_ffmpeg(
        &self,
        input: &str,
        out_dir: &Path,
        log_path: &Path,
        start_seconds: f64,
        audio_index: Option<i64>,
        video_copy: bool,
        audio_copy: bool,
        stream_speed: f64,
    ) -> Result<Child> {
        let tools = self
            .tools
            .as_ref()
            .ok_or_else(|| LaflixError::Unavailable("FFmpeg was not found".into()))?;
        tokio::fs::create_dir_all(out_dir)
            .await
            .map_err(|e| LaflixError::Io(format!("cannot create HLS directory: {e}")))?;
        let log = std::fs::File::create(log_path)
            .map_err(|e| LaflixError::Io(format!("cannot create FFmpeg log: {e}")))?;
        let accelerated = stream_speed > 1.0 + 1e-9;
        let hls_time = if accelerated { HLS_TIME_TURBO } else { HLS_TIME };
        let mut cmd = Command::new(&tools.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "warning", "-nostdin", "-y"]);
        if start_seconds > 0.05 {
            cmd.args(["-ss", &format!("{start_seconds:.3}")]);
        }
        cmd.args(["-i", input]);
        cmd.args(["-map", "0:v:0?"]);
        if let Some(index) = audio_index {
            cmd.args(["-map", &format!("0:{index}")]);
        } else {
            cmd.arg("-an");
        }
        if accelerated {
            // Turbo fast-forward: compress timestamps by the speed factor, then
            // resample to 25 fps output so intermediate frames are dropped rather
            // than encoding a 1000+ fps stream. Always re-encodes H.264.
            cmd.args(["-vf", &format!("setpts=PTS/{stream_speed:.6},fps=25")]);
        }
        if video_copy && !accelerated {
            cmd.args(["-c:v", "copy"]);
        } else {
            cmd.args([
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "23",
                "-pix_fmt",
                "yuv420p",
                "-profile:v",
                "high",
                "-force_key_frames",
                &format!("expr:gte(t,n_forced*{hls_time})"),
            ]);
        }
        if audio_index.is_some() {
            if accelerated {
                // atempo keeps pitch and accepts 0.5x-100x; audio follows the
                // same time compression as the video.
                cmd.args([
                    "-af",
                    &format!("atempo={stream_speed:.6}"),
                    "-c:a",
                    "aac",
                    "-b:a",
                    "160k",
                    "-ac",
                    "2",
                ]);
            } else if audio_copy {
                cmd.args(["-c:a", "copy"]);
            } else {
                cmd.args(["-c:a", "aac", "-b:a", "160k", "-ac", "2"]);
            }
        }
        cmd.args(["-sn", "-dn"]);
        cmd.args([
            "-f",
            "hls",
            "-hls_time",
            hls_time,
            "-hls_list_size",
            "0",
            "-hls_playlist_type",
            "event",
            "-hls_flags",
            "independent_segments+temp_file",
            "-hls_segment_filename",
        ]);
        let segment_pattern = out_dir.join("seg_%05d.ts");
        let playlist = out_dir.join(PLAYLIST_NAME);
        cmd.arg(segment_pattern);
        cmd.arg(&playlist);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .kill_on_drop(true);
        hide_console(&mut cmd);
        cmd.spawn().map_err(|e| LaflixError::Io(format!("could not start FFmpeg: {e}")))
    }

    pub async fn start(&self, req: &PlayRequest) -> Result<WebPlayerSession> {
        // A new start supersedes any still-pending start; the old one unwinds
        // through its cancellation token instead of holding the gate. Register
        // the start before the first await so an immediate cancelStart works.
        let (generation, cancel) = self.begin_start();
        let _finish = StartFinish { player: self, generation };
        let _gate = self.start_gate.lock().await;
        let cancelled = || LaflixError::Conflict("playback start cancelled".into());
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        {
            let mut inner = self.inner.lock().await;
            self.stop_locked(&mut inner).await;
        }
        let settings = self.db.get_settings().await?;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }

        // Cancellation is handled inside `resolve_input` (torrent metadata) and
        // by the token checks below; do not drop the resolve future from an
        // outer select, or engine cleanup would be skipped.
        let resolved = self.resolve_input(req, &settings, &cancel).await?;
        if cancel.is_cancelled() {
            if let ResolvedInput::Transcode { torrent_id: Some(id), .. } = &resolved {
                if let Some(engine) = &self.torrent {
                    let _ = engine.stop(id, true).await;
                }
            }
            return Err(cancelled());
        }

        let start_position = {
            let v = req.start_position_seconds.unwrap_or(0.0);
            if v.is_finite() && v > 0.0 {
                v
            } else {
                0.0
            }
        };
        let session_id = uuid::Uuid::new_v4().to_string();

        let direct_url = match &resolved {
            ResolvedInput::Direct(url) => Some(url.clone()),
            ResolvedInput::Transcode { .. } => None,
        };

        if let Some(url) = direct_url {
            let info = WebPlayerSession {
                session_id,
                mode: "direct".into(),
                status: "ready".into(),
                stream_url: url.clone(),
                start_offset_seconds: start_position,
                duration_seconds: 0.0,
                audio_tracks: vec![WebAudioTrack {
                    index: 0,
                    title: Some("Default".into()),
                    language: None,
                    codec: None,
                    channels: None,
                    selected: true,
                }],
                media_id: req.media_id.clone(),
                media_type: req.media_type.clone(),
                title: req.title.clone(),
                poster: req.poster.clone(),
                background: req.background.clone(),
                episode_id: req.episode_id.clone(),
                season: req.season,
                episode: req.episode,
                episode_title: req.episode_title.clone(),
                provider_id: req.source.provider_id.clone(),
                provider_name: req.source.provider_name.clone(),
                source_type: req.source.source_type,
                source_title: req.source.title.clone(),
                quality: req.source.quality.clone().or_else(|| req.source.resolution.clone()),
                seeders: req.source.seeders,
                behavior_hints: req.source.behavior_hints.clone(),
                next_episode: req.next_episode.clone(),
                resumed_from: if start_position > 0.0 { Some(start_position) } else { None },
                error: None,
                started_at: Utc::now(),
                epoch: 0,
                ffmpeg_used: false,
                stream_speed: 1.0,
                torrent_id: None,
            };
            let live = LiveSession {
                info,
                start_generation: generation,
                input: url,
                probe: ProbeInfo::default(),
                video_copy: true,
                audio_index: None,
                child: None,
                root_dir: None,
                epoch_dir: None,
                log_path: None,
                owns_torrent: false,
            };
            let mut inner = self.inner.lock().await;
            if cancel.is_cancelled() {
                return Err(cancelled());
            }
            inner.live = Some(live);
            let live = inner.live.as_mut().expect("just stored");
            Self::refresh_live(live);
            return Ok(live.info.clone());
        }

        // Transcode / remux path via FFmpeg.
        let ResolvedInput::Transcode { input, torrent_id } = resolved else { unreachable!() };
        let cleanup_torrent = |id: Option<String>| async move {
            if let (Some(engine), Some(id)) = (&self.torrent, id) {
                let _ = engine.stop(&id, true).await;
            }
        };
        if self.tools.is_none() {
            cleanup_torrent(torrent_id).await;
            return Err(LaflixError::Unavailable(
                "FFmpeg was not found. Embedded playback of this source needs FFmpeg (install it or set LAFLIX_FFMPEG_PATH), or switch Player engine to mpv in Settings → Playback.".into(),
            ));
        }

        let probe = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                cleanup_torrent(torrent_id).await;
                return Err(cancelled());
            }
            res = self.run_ffprobe(&input) => match res {
                Ok(p) => p,
                Err(err) => {
                    cleanup_torrent(torrent_id).await;
                    return Err(err);
                }
            },
        };
        let duration = probe.duration.unwrap_or(0.0);
        let selected_audio = pick_default_audio(&probe, &settings.playback.preferred_audio_language);
        let audio_tracks = audio_tracks_from_probe(&probe, selected_audio);
        let video_copy = probe.video_codec.as_deref() == Some("h264");
        let audio_copy = selected_audio
            .and_then(|idx| probe.audio.iter().find(|a| a.index == idx))
            .and_then(|a| a.codec.as_deref())
            == Some("aac");

        if cancel.is_cancelled() {
            cleanup_torrent(torrent_id).await;
            return Err(cancelled());
        }

        if let Some(id) = &torrent_id {
            // Borrow checker: cleanup closure keeps &self; stop previous was already done.
            tracing::debug!(torrent = %id, "web player streaming from torrent bridge");
        }

        let root_dir = self.paths.cache_dir.join("hls").join(&session_id);
        let epoch: u64 = 1;
        let epoch_dir = root_dir.join(format!("e{epoch}"));
        let log_path = root_dir.join(format!("ffmpeg-e{epoch}.log"));
        let child = match self
            .spawn_ffmpeg(
                &input,
                &epoch_dir,
                &log_path,
                start_position,
                selected_audio,
                video_copy,
                audio_copy,
                1.0,
            )
            .await
        {
            Ok(child) => child,
            Err(err) => {
                if let (Some(engine), Some(id)) = (&self.torrent, torrent_id.as_deref()) {
                    let _ = engine.stop(id, true).await;
                }
                let _ = tokio::fs::remove_dir_all(&root_dir).await;
                return Err(err);
            }
        };

        let playlist_url = format!("/api/webplayer/hls/{session_id}/e{epoch}/{PLAYLIST_NAME}");
        let info = WebPlayerSession {
            session_id,
            mode: "hls".into(),
            status: "preparing".into(),
            stream_url: playlist_url,
            start_offset_seconds: start_position,
            duration_seconds: duration,
            audio_tracks,
            media_id: req.media_id.clone(),
            media_type: req.media_type.clone(),
            title: req.title.clone(),
            poster: req.poster.clone(),
            background: req.background.clone(),
            episode_id: req.episode_id.clone(),
            season: req.season,
            episode: req.episode,
            episode_title: req.episode_title.clone(),
            provider_id: req.source.provider_id.clone(),
            provider_name: req.source.provider_name.clone(),
            source_type: req.source.source_type,
            source_title: req.source.title.clone(),
            quality: req.source.quality.clone().or_else(|| req.source.resolution.clone()),
            seeders: req.source.seeders,
            behavior_hints: req.source.behavior_hints.clone(),
            next_episode: req.next_episode.clone(),
            resumed_from: if start_position > 0.0 { Some(start_position) } else { None },
            error: None,
            started_at: Utc::now(),
            epoch,
            ffmpeg_used: true,
            stream_speed: 1.0,
            torrent_id,
        };
        let mut live = LiveSession {
            info,
            start_generation: generation,
            input,
            probe,
            video_copy,
            audio_index: selected_audio,
            child: Some(child),
            root_dir: Some(root_dir),
            epoch_dir: Some(epoch_dir),
            log_path: Some(log_path),
            owns_torrent: true,
        };
        let mut inner = self.inner.lock().await;
        if cancel.is_cancelled() {
            // Cancelled between spawning FFmpeg/torrent and publishing the session.
            Self::kill_child(&mut live.child).await;
            if let Some(root) = &live.root_dir {
                let _ = tokio::fs::remove_dir_all(root).await;
            }
            let torrent_id = live.info.torrent_id.clone();
            drop(inner);
            cleanup_torrent(torrent_id).await;
            return Err(cancelled());
        }
        inner.live = Some(live);
        let live = inner.live.as_mut().expect("just stored");
        Self::refresh_live(live);
        Ok(live.info.clone())
    }

    /// Upgrade a direct (native `<video>`) session to the FFmpeg HLS pipeline.
    /// Needed before a speed above [`NATIVE_MAX_SPEED`] can be baked in, since
    /// `<video>` refuses playbackRate above 16.
    async fn prepare_hls_locked(&self, live: &mut LiveSession) -> Result<()> {
        if live.root_dir.is_some() {
            return Ok(());
        }
        if self.tools.is_none() {
            return Err(LaflixError::Unavailable(
                "Playing faster than 16x on this source needs FFmpeg (direct MP4/WebM playback is native up to 16x). Install FFmpeg or pick a lower speed.".into(),
            ));
        }
        let preferred = self
            .db
            .get_settings()
            .await
            .map(|s| s.playback.preferred_audio_language)
            .unwrap_or_default();
        let probe = self.run_ffprobe(&live.input).await?;
        let selected_audio = pick_default_audio(&probe, &preferred);
        live.info.duration_seconds = probe.duration.unwrap_or(0.0);
        live.info.audio_tracks = audio_tracks_from_probe(&probe, selected_audio);
        live.video_copy = probe.video_codec.as_deref() == Some("h264");
        live.probe = probe;
        live.audio_index = selected_audio;
        live.root_dir = Some(self.paths.cache_dir.join("hls").join(&live.info.session_id));
        live.info.mode = "hls".into();
        live.info.ffmpeg_used = true;
        Ok(())
    }

    /// Restart FFmpeg for the given session at `position` (source media time)
    /// with `audio_index` (defaults to the currently selected audio track) and
    /// an optional new stream-speed factor (defaults to the current one).
    async fn restart_locked(
        &self,
        live: &mut LiveSession,
        position: f64,
        audio_index: Option<i64>,
        stream_speed: Option<f64>,
    ) -> Result<()> {
        let root = live
            .root_dir
            .clone()
            .ok_or_else(|| LaflixError::Other("web player session has no HLS directory".into()))?;
        Self::kill_child(&mut live.child).await;
        let factor = stream_speed
            .map(stream_speed_for)
            .unwrap_or(live.info.stream_speed);
        let epoch = live.info.epoch + 1;
        let epoch_dir = root.join(format!("e{epoch}"));
        let log_path = root.join(format!("ffmpeg-e{epoch}.log"));
        let audio_copy = audio_index
            .and_then(|idx| live.probe.audio.iter().find(|a| a.index == idx))
            .and_then(|a| a.codec.as_deref())
            == Some("aac");
        let child = match self
            .spawn_ffmpeg(
                &live.input,
                &epoch_dir,
                &log_path,
                position,
                audio_index,
                live.video_copy,
                audio_copy,
                factor,
            )
            .await
        {
            Ok(child) => child,
            Err(err) => {
                live.info.status = "error".into();
                live.info.error = Some(err.to_string());
                return Err(err);
            }
        };
        live.child = Some(child);
        live.epoch_dir = Some(epoch_dir);
        live.log_path = Some(log_path);
        live.info.epoch = epoch;
        live.info.stream_url = format!("/api/webplayer/hls/{}/e{epoch}/{PLAYLIST_NAME}", live.info.session_id);
        live.info.start_offset_seconds = position;
        live.info.stream_speed = factor;
        live.info.status = "preparing".into();
        live.info.error = None;
        if let Some(index) = audio_index {
            live.audio_index = Some(index);
            for track in &mut live.info.audio_tracks {
                track.selected = track.index == index;
            }
        }
        Ok(())
    }

    pub async fn command(&self, command: WebPlayerCommand) -> Result<Option<WebPlayerSession>> {
        if matches!(command, WebPlayerCommand::CancelStart) {
            let cancelled = self.cancel_start();
            if let Some(generation) = cancelled {
                // The start may have published its session just before the
                // token cancellation was observed; stop it if it belongs to
                // the cancelled generation.
                let mut inner = self.inner.lock().await;
                let belongs = inner
                    .live
                    .as_ref()
                    .is_some_and(|live| live.start_generation == generation);
                if belongs {
                    self.stop_locked(&mut inner).await;
                }
            }
            tracing::debug!(cancelled = cancelled.is_some(), "webplayer start cancellation requested");
            return Ok(None);
        }
        let mut inner = self.inner.lock().await;
        if matches!(command, WebPlayerCommand::Stop) {
            self.cancel_start();
            self.stop_locked(&mut inner).await;
            return Ok(None);
        }
        let Some(live) = inner.live.as_mut() else {
            return Err(LaflixError::Unavailable("no active embedded playback session".into()));
        };
        match command {
            WebPlayerCommand::Seek { position_seconds } => {
                if !position_seconds.is_finite() {
                    return Err(LaflixError::InvalidInput("seek position must be finite".into()));
                }
                if live.info.mode == "direct" {
                    return Ok(Some(live.info.clone()));
                }
                let max = if live.info.duration_seconds > 0.0 {
                    live.info.duration_seconds
                } else {
                    f64::MAX
                };
                let target = position_seconds.clamp(0.0, max);
                let audio = live.audio_index;
                self.restart_locked(live, target, audio, None).await?;
                Self::refresh_live(live);
                Ok(Some(live.info.clone()))
            }
            WebPlayerCommand::SetAudio { index, position_seconds } => {
                if live.info.mode == "direct" {
                    return Ok(Some(live.info.clone()));
                }
                if !live.info.audio_tracks.iter().any(|t| t.index == index) {
                    return Err(LaflixError::InvalidInput(format!("unknown audio track {index}")));
                }
                if live.audio_index == Some(index) {
                    return Ok(Some(live.info.clone()));
                }
                let max = if live.info.duration_seconds > 0.0 {
                    live.info.duration_seconds
                } else {
                    f64::MAX
                };
                let target = if position_seconds.is_finite() {
                    position_seconds.clamp(0.0, max)
                } else {
                    live.info.start_offset_seconds
                };
                self.restart_locked(live, target, Some(index), None).await?;
                Self::refresh_live(live);
                Ok(Some(live.info.clone()))
            }
            WebPlayerCommand::SetSpeed { speed, position_seconds } => {
                if !speed.is_finite() || !(MIN_SPEED..=MAX_STREAM_SPEED).contains(&speed) {
                    return Err(LaflixError::InvalidInput(format!(
                        "speed must be between {MIN_SPEED} and {MAX_STREAM_SPEED}"
                    )));
                }
                let max = if live.info.duration_seconds > 0.0 {
                    live.info.duration_seconds
                } else {
                    f64::MAX
                };
                let target = position_seconds
                    .filter(|p| p.is_finite())
                    .unwrap_or(live.info.start_offset_seconds)
                    .clamp(0.0, max);
                let factor = stream_speed_for(speed);
                if factor <= 1.0 {
                    // Native element speeds are applied client-side. Only an
                    // active FFmpeg-accelerated stream needs a reset to 1x.
                    if live.info.mode == "hls" && live.info.stream_speed > 1.0 {
                        let audio = live.audio_index;
                        self.restart_locked(live, target, audio, Some(1.0)).await?;
                        Self::refresh_live(live);
                    }
                    return Ok(Some(live.info.clone()));
                }
                if live.info.mode == "hls" && (live.info.stream_speed - factor).abs() < 1e-6 {
                    return Ok(Some(live.info.clone()));
                }
                if live.info.mode == "direct" {
                    self.prepare_hls_locked(live).await?;
                }
                let audio = live.audio_index;
                self.restart_locked(live, target, audio, Some(factor)).await?;
                Self::refresh_live(live);
                Ok(Some(live.info.clone()))
            }
            WebPlayerCommand::CancelStart | WebPlayerCommand::Stop => unreachable!("handled above"),
        }
    }

    /// Automatically align subtitle cues with the audio of the active
    /// session. Extracts a short mono PCM window around `position_seconds`
    /// with FFmpeg and cross-correlates audio energy against subtitle
    /// activity; only a clearly separated correlation peak is marked
    /// `confident` (the frontend applies the offset only when confident).
    pub async fn sync_subtitles(&self, request: &SyncSubtitleRequest) -> Result<SyncSubtitleResult> {
        if request.cues.len() > 5_000 {
            return Err(LaflixError::InvalidInput("too many subtitle cues to align (max 5000)".into()));
        }
        let cues: Vec<(f64, f64)> = request
            .cues
            .iter()
            .filter(|c| c.start.is_finite() && c.end.is_finite() && c.end > c.start)
            .map(|c| (c.start, c.end))
            .collect();
        if cues.is_empty() {
            return Err(LaflixError::InvalidInput("no subtitle cues to align".into()));
        }
        let tools = self
            .tools
            .as_ref()
            .ok_or_else(|| LaflixError::Unavailable("FFmpeg is required for subtitle auto-sync".into()))?;
        let (input, duration, position) = {
            let mut inner = self.inner.lock().await;
            let live = inner
                .live
                .as_mut()
                .ok_or_else(|| LaflixError::Unavailable("no active embedded playback session".into()))?;
            Self::refresh_live(live);
            let pos = if request.position_seconds.is_finite() {
                request.position_seconds.max(0.0)
            } else {
                live.info.start_offset_seconds.max(0.0)
            };
            (live.input.clone(), live.info.duration_seconds, pos)
        };
        if !duration.is_finite() || duration <= 0.0 {
            return Err(LaflixError::Unavailable(
                "media duration is unknown; subtitle auto-sync needs a known length".into(),
            ));
        }
        let span = duration.min(SYNC_MAX_WINDOW_SECONDS);
        // Aim the analysis window at where the user currently is (30 s lead),
        // clamped so the full window stays inside the media.
        let window_start = (position - 30.0).clamp(0.0, (duration - span).max(0.0));

        let mut command = Command::new(&tools.ffmpeg);
        command.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
        if window_start > 0.05 {
            command.args(["-ss", &format!("{window_start:.3}")]);
        }
        command.args([
            "-t",
            &format!("{span:.3}"),
            "-i",
            &input,
            "-vn",
            "-ac",
            "1",
            "-ar",
            &SYNC_SAMPLE_RATE.to_string(),
            "-f",
            "s16le",
            "pipe:1",
        ]);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        hide_console(&mut command);
        let output = tokio::time::timeout(Duration::from_secs(45), command.output())
            .await
            .map_err(|_| LaflixError::Timeout("audio analysis timed out while syncing subtitles".into()))?
            .map_err(|e| LaflixError::Io(format!("could not extract audio for subtitle sync: {e}")))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            let snippet: String = err.trim().chars().take(280).collect();
            return Err(LaflixError::Upstream(format!(
                "could not analyse audio for subtitle sync{}",
                if snippet.is_empty() { String::new() } else { format!(": {snippet}") }
            )));
        }
        let samples: Vec<i16> = output
            .stdout
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let outcome = analyze_alignment(&cues, &samples, window_start, span);
        tracing::debug!(
            offset = outcome.offset_seconds,
            confidence = outcome.confidence,
            margin = outcome.margin,
            confident = outcome.confident,
            cues = cues.len(),
            window_start,
            span,
            "subtitle auto-sync analysed"
        );
        Ok(SyncSubtitleResult {
            offset_seconds: outcome.offset_seconds,
            confidence: outcome.confidence,
            margin: outcome.margin,
            confident: outcome.confident,
            analyzed_seconds: span,
            window_start_seconds: window_start,
        })
    }

    /// Serve one HLS playlist/segment file for the active session.
    pub async fn hls_file(&self, session_id: &str, epoch: &str, file: &str) -> Result<(Vec<u8>, &'static str)> {
        if !is_safe_session_component(session_id) || !is_safe_epoch(epoch) {
            return Err(LaflixError::NotFound("unknown HLS resource".into()));
        }
        let mime = if file == PLAYLIST_NAME {
            "application/vnd.apple.mpegurl; charset=utf-8"
        } else if is_segment_file(file) {
            "video/mp2t"
        } else {
            return Err(LaflixError::NotFound("unknown HLS resource".into()));
        };
        {
            let inner = self.inner.lock().await;
            let active = inner
                .live
                .as_ref()
                .map(|l| l.info.session_id.as_str() == session_id)
                .unwrap_or(false);
            if !active {
                return Err(LaflixError::NotFound("no active HLS session".into()));
            }
        }
        let path = self.paths.cache_dir.join("hls").join(session_id).join(epoch).join(file);
        match tokio::fs::read(&path).await {
            Ok(bytes) => Ok((bytes, mime)),
            Err(_) => Err(LaflixError::NotFound("HLS segment is not ready".into())),
        }
    }
}

enum ResolvedInput {
    Direct(String),
    Transcode { input: String, torrent_id: Option<String> },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn direct_media_urls_detected_without_query_or_fragment() {
        assert!(is_direct_media_url("https://cdn.example.test/movie.mp4"));
        assert!(is_direct_media_url("https://cdn.example.test/Movie.MP4?token=abc"));
        assert!(is_direct_media_url("https://cdn.example.test/clip.webm#t=10"));
        assert!(!is_direct_media_url("https://cdn.example.test/master.m3u8"));
        assert!(!is_direct_media_url("https://cdn.example.test/video.mkv"));
        assert!(!is_direct_media_url("https://cdn.example.test/stream?id=1&ext=mp4"));
    }

    #[test]
    fn hls_file_names_are_strict() {
        assert!(is_segment_file("seg_00001.ts"));
        assert!(is_segment_file("seg_12345678.ts"));
        assert!(!is_segment_file("seg_1.ts.bak"));
        assert!(!is_segment_file("seg_.ts"));
        assert!(!is_segment_file("seg_abcd.ts"));
        assert!(!is_segment_file("../../secret.ts"));
        assert!(is_safe_session_component("0b1c9f5e-2a8a-4d4f-9d7a-8e5f2c1a9b3c"));
        assert!(!is_safe_session_component("short"));
        assert!(!is_safe_session_component("../../etc/passwd"));
        assert!(is_safe_epoch("e12"));
        assert!(!is_safe_epoch("e12/../e1"));
        assert!(!is_safe_epoch("e"));
    }

    #[test]
    fn probe_json_parses_streams_and_picks_audio() {
        let value = json!({
            "format": { "duration": "5400.123" },
            "streams": [
                { "index": 0, "codec_type": "video", "codec_name": "h264" },
                { "index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2, "tags": { "language": "eng", "title": "English 5.1" } },
                { "index": 2, "codec_type": "audio", "codec_name": "ac3", "channels": 6, "tags": { "language": "fra", "title": "French" } },
                { "index": 3, "codec_type": "subtitle", "codec_name": "subrip" }
            ]
        });
        let probe = parse_probe_json(&value);
        assert!((probe.duration.unwrap() - 5400.123).abs() < 1e-6);
        assert_eq!(probe.video_codec.as_deref(), Some("h264"));
        assert_eq!(probe.audio.len(), 2);
        assert_eq!(probe.audio[0].language.as_deref(), Some("eng"));
        assert_eq!(probe.audio[1].channels, Some(6));

        assert_eq!(pick_default_audio(&probe, "fr"), Some(2));
        assert_eq!(pick_default_audio(&probe, "en"), Some(1));
        assert_eq!(pick_default_audio(&probe, "de"), Some(1));
        assert_eq!(pick_default_audio(&probe, ""), Some(1));

        let tracks = audio_tracks_from_probe(&probe, Some(2));
        assert!(!tracks[0].selected);
        assert!(tracks[1].selected);
        assert_eq!(tracks[1].title.as_deref(), Some("French"));
    }

    #[test]
    fn probe_json_tolerates_missing_fields() {
        let probe = parse_probe_json(&json!({ "streams": [] }));
        assert!(probe.duration.is_none());
        assert!(probe.video_codec.is_none());
        assert!(probe.audio.is_empty());
        assert_eq!(pick_default_audio(&probe, "en"), None);
        assert!(audio_tracks_from_probe(&probe, None).is_empty());
    }

    #[test]
    fn playlist_detection_requires_segments() {
        let dir = std::env::temp_dir().join(format!("laflix-wp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let playlist = dir.join("index.m3u8");
        std::fs::write(&playlist, "#EXTM3U\n#EXT-X-VERSION:3\n").unwrap();
        assert!(!playlist_has_media(&playlist));
        std::fs::write(&playlist, "#EXTM3U\n#EXTINF:4.0,\nseg_00000.ts\n").unwrap();
        assert!(playlist_has_media(&playlist));
        assert!(!playlist_has_media(&dir.join("missing.m3u8")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stream_speed_factor_only_engages_above_native_max() {
        assert_eq!(stream_speed_for(0.5), 1.0);
        assert_eq!(stream_speed_for(16.0), 1.0);
        assert_eq!(stream_speed_for(16.01), 16.01);
        assert_eq!(stream_speed_for(25.0), 25.0);
        assert_eq!(stream_speed_for(MAX_STREAM_SPEED), 50.0);

        let cmd: WebPlayerCommand =
            serde_json::from_value(json!({"action":"setSpeed","speed":50.0,"positionSeconds":12.5})).unwrap();
        match cmd {
            WebPlayerCommand::SetSpeed { speed, position_seconds } => {
                assert_eq!(speed, 50.0);
                assert_eq!(position_seconds, Some(12.5));
            }
            other => panic!("unexpected command: {other:?}"),
        }
        let cmd: WebPlayerCommand = serde_json::from_value(json!({"action":"setSpeed","speed":8.0})).unwrap();
        match cmd {
            WebPlayerCommand::SetSpeed { speed, position_seconds } => {
                assert_eq!(speed, 8.0);
                assert_eq!(position_seconds, None);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }
}
