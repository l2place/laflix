//! Playback controller: owns the mpv process, active session, torrent bridge
//! lifecycle, automatic subtitle pickup and progress/history persistence.
//!
//! One session is active at a time. `play` and `stop` are serialized by an
//! operation mutex; status reads and transport commands take the short-lived
//! inner state lock only.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use laflix_addons::AddonManager;
use laflix_core::{
    AppPaths, LaflixError, PlayRequest, PlaybackSessionInfo, PlayerCommand, PlayerState, PlayerStatus,
    ProgressUpdateRequest, Result, SourceType, StreamCandidate, SubtitleRef, TorrentOptions,
    TorrentStreamRequest,
};
use laflix_database::{Database, HistoryInput};
use laflix_player::{MpvEngine, MpvEvent, MpvLoadOptions, MpvSnapshot};
use laflix_security::{
    build_http_client, fetch_limited_bytes, sanitize_filename, validate_url, validate_url_resolved, UrlPolicy,
};
use laflix_subtitles::{convert_to_vtt, detect_format};
use laflix_torrent::TorrentEngine;
use serde_json::{json, Value};
use tokio::sync::{broadcast, Mutex};
use tokio::task::JoinHandle;

struct SessionRuntime {
    info: PlaybackSessionInfo,
    media_id: String,
    media_type: String,
    poster: Option<String>,
    episode_id: Option<String>,
    season: Option<u32>,
    episode: Option<u32>,
    episode_title: Option<String>,
    torrent_id: Option<String>,
    completed_threshold: u32,
    save_history: bool,
    finalized: bool,
}

struct PlayerInner {
    engine: Option<Arc<MpvEngine>>,
    session: Option<SessionRuntime>,
    status: PlayerStatus,
    error: Option<String>,
    generation: u64,
    watcher: Option<JoinHandle<()>>,
}

pub struct PlayerController {
    db: Arc<Database>,
    addons: Arc<AddonManager>,
    torrent: Option<Arc<TorrentEngine>>,
    paths: AppPaths,
    mpv_path: Option<PathBuf>,
    mpv_version: Option<String>,
    secret_key: [u8; 32],
    inner: Mutex<PlayerInner>,
    op_lock: Mutex<()>,
    /// Weak handle to self, bound by `AppState` after wrapping in `Arc`, so the
    /// watcher task can reference the controller without a cycle.
    weak_self: std::sync::OnceLock<std::sync::Weak<PlayerController>>,
}

impl PlayerController {
    pub fn new(
        db: Arc<Database>,
        addons: Arc<AddonManager>,
        torrent: Option<Arc<TorrentEngine>>,
        paths: AppPaths,
        mpv_path: Option<PathBuf>,
        mpv_version: Option<String>,
        secret_key: [u8; 32],
    ) -> Self {
        Self {
            db,
            addons,
            torrent,
            paths,
            mpv_path,
            mpv_version,
            secret_key,
            inner: Mutex::new(PlayerInner {
                engine: None,
                session: None,
                status: PlayerStatus::Idle,
                error: None,
                generation: 0,
                watcher: None,
            }),
            op_lock: Mutex::new(()),
            weak_self: std::sync::OnceLock::new(),
        }
    }

    /// Must be called once after constructing the `Arc<PlayerController>`.
    pub fn bind_self(self: &Arc<Self>) {
        let _ = self.weak_self.set(Arc::downgrade(self));
    }

    pub fn engine_available(&self) -> bool {
        self.mpv_path.is_some()
    }

    pub fn engine_path(&self) -> Option<String> {
        self.mpv_path.as_ref().map(|p| p.to_string_lossy().to_string())
    }

    pub fn engine_version(&self) -> Option<String> {
        self.mpv_version.clone()
    }

    async fn build_state(&self, inner: &PlayerInner) -> PlayerState {
        let available = self.mpv_path.is_some();
        let mut state =
            PlayerState::default_for_engine(available, self.engine_path(), self.mpv_version.clone());
        state.updated_at = Some(Utc::now());

        let Some(session) = inner.session.as_ref() else {
            state.status = PlayerStatus::Idle;
            return state;
        };

        let snap = inner
            .engine
            .as_ref()
            .map(|engine| engine.snapshot())
            .unwrap_or_default();

        state.session = Some(session.info.clone());
        state.status = if snap.ended && matches!(inner.status, PlayerStatus::Playing | PlayerStatus::Paused) {
            PlayerStatus::Ended
        } else {
            inner.status
        };
        state.paused = matches!(inner.status, PlayerStatus::Paused)
            || (inner.status == PlayerStatus::Playing && snap.paused);
        state.position_seconds = if snap.position_seconds.is_finite() { snap.position_seconds.max(0.0) } else { 0.0 };
        state.duration_seconds = if snap.duration_seconds.is_finite() { snap.duration_seconds.max(0.0) } else { 0.0 };
        state.volume = if snap.volume > 0.0 { snap.volume } else { 100.0 };
        state.muted = snap.muted;
        state.speed = if snap.speed > 0.0 { snap.speed } else { 1.0 };
        state.fullscreen = snap.fullscreen;
        state.video_width = snap.video_width;
        state.video_height = snap.video_height;
        state.dropped_frames = snap.dropped_frames;
        state.cache_seconds = snap.cache_seconds;
        state.tracks = snap.tracks;
        state.aspect_ratio = snap.aspect_ratio;
        state.error = inner.error.clone();
        state
    }

    pub async fn state(&self) -> PlayerState {
        let inner = self.inner.lock().await;
        self.build_state(&inner).await
    }

    /// Resolve the playable URL for a candidate and check that the local
    /// engines can actually handle it. Never reports an unsupported source as
    /// playable.
    async fn prepare_target(
        &self,
        source: &StreamCandidate,
        settings: &laflix_core::Settings,
    ) -> Result<(String, Option<String>, Option<SubtitleFile>)> {
        if source.compatibility == laflix_core::PlaybackCompatibility::Unavailable {
            return Err(LaflixError::Unavailable(
                source
                    .compatibility_note
                    .clone()
                    .unwrap_or_else(|| "this source is not playable with the configured engines".into()),
            ));
        }

        let url = source.url.clone().filter(|u| !u.trim().is_empty());
        match source.source_type {
            SourceType::Http | SourceType::Hls | SourceType::Dash => {
                let raw = url.ok_or_else(|| LaflixError::InvalidInput("source has no URL".into()))?;
                let parsed = validate_url(&raw, &UrlPolicy { allow_private_network: true })?;
                if !matches!(parsed.scheme(), "http" | "https") {
                    return Err(LaflixError::BlockedUrl("only http(s) streams can be played".into()));
                }
                Ok((parsed.to_string(), None, None))
            }
            SourceType::Local | SourceType::PersonalMedia => {
                let raw = url.ok_or_else(|| LaflixError::InvalidInput("source has no target".into()))?;
                if raw.starts_with("http://") || raw.starts_with("https://") {
                    let parsed = validate_url(&raw, &UrlPolicy { allow_private_network: true })?;
                    return Ok((parsed.to_string(), None, None));
                }
                let path = PathBuf::from(&raw);
                let meta = tokio::fs::metadata(&path)
                    .await
                    .map_err(|e| LaflixError::Unavailable(format!("media file is not accessible: {e}")))?;
                if !meta.is_file() {
                    return Err(LaflixError::Unavailable("local media target is not a file".into()));
                }
                Ok((raw, None, None))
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
                    .start(
                        TorrentStreamRequest {
                            magnet,
                            info_hash,
                            file_index: None,
                        },
                        TorrentOptions {
                            max_download_kbps: settings.streaming.torrent_max_download_kbps,
                            max_upload_kbps: 0,
                            listen_port: settings.streaming.torrent_listen_port,
                            piece_deadline_ms: settings.streaming.torrent_piece_deadline_ms,
                        },
                    )
                    .await?;
                let stream_url = status
                    .stream_url
                    .clone()
                    .ok_or_else(|| LaflixError::Unavailable("torrent stream URL was not published".into()))?;
                Ok((stream_url, Some(status.id), None))
            }
            SourceType::External => Err(LaflixError::Unsupported(
                "external targets cannot be played inside LAFLIX".into(),
            )),
            SourceType::Unknown => Err(LaflixError::Unsupported("unknown source type".into())),
        }
    }

    /// Fetch, convert and cache one subtitle in the user's preferred language
    /// from the installed subtitle add-ons. Best-effort: returns None on miss.
    async fn prepare_auto_subtitle(
        &self,
        settings: &laflix_core::Settings,
        req: &PlayRequest,
        source: &StreamCandidate,
    ) -> Option<SubtitleFile> {
        let wanted = settings.playback.subtitle_language.trim().to_lowercase();
        if wanted.is_empty() {
            return None;
        }
        let target_id = req.episode_id.clone().unwrap_or_else(|| req.media_id.clone());
        let mut extra: Vec<(String, String)> = Vec::new();
        if let Some(hash) = &source.behavior_hints.video_hash {
            if !hash.is_empty() {
                extra.push(("videoHash".into(), hash.clone()));
            }
        }
        if let Some(size) = source.behavior_hints.video_size {
            extra.push(("videoSize".into(), size.to_string()));
        }
        if let Some(name) = &source.behavior_hints.filename {
            if !name.is_empty() {
                extra.push(("filename".into(), name.clone()));
            }
        }

        let addons = self.addons.list();
        let mut tracks: Vec<(String, String, SubtitleRef)> = Vec::new();
        for addon in addons {
            if !addon.enabled
                || !addon.permissions.network
                || !addon.permissions.permits_resource("subtitles")
                || !addon.manifest.supports_resource("subtitles", &req.media_type, &target_id)
            {
                continue;
            }
            if !addon.manifest.types.is_empty() && !addon.manifest.supports_type(&req.media_type) {
                continue;
            }
            let client = self.addons.client();
            match tokio::time::timeout(
                Duration::from_secs(10),
                client.fetch_subtitles(&addon, &req.media_type, &target_id, &extra),
            )
            .await
            {
                Ok(Ok(list)) => {
                    for track in list {
                        tracks.push((addon.id.clone(), addon.name.clone(), track));
                    }
                }
                Ok(Err(err)) => tracing::debug!(addon = %addon.id, "subtitle fetch failed: {err}"),
                Err(_) => tracing::debug!(addon = %addon.id, "subtitle fetch timed out"),
            }
        }
        if tracks.is_empty() {
            return None;
        }
        // Match "en" against "en", "eng", "en-US"; keep the first good match.
        let matched = tracks.iter().find(|(_, _, t)| {
            let lang = t.lang.to_lowercase();
            let lang = lang.split(['-', '_']).next().unwrap_or(lang.as_str());
            !lang.is_empty() && (lang == wanted || wanted.starts_with(lang) || lang.starts_with(&wanted))
        })?;

        let (_, _, track) = matched;
        let policy = UrlPolicy {
            allow_private_network: settings.addons.allow_local_network_addons,
        };
        let client = match build_http_client(policy, Duration::from_secs(15)) {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!("subtitle http client failed: {err}");
                return None;
            }
        };
        let url = match validate_url_resolved(&track.url, &policy).await {
            Ok(u) => u,
            Err(err) => {
                tracing::warn!(url = %track.url, "subtitle url rejected: {err}");
                return None;
            }
        };
        let (bytes, _) = match fetch_limited_bytes(&client, &url, &policy, 4 * 1024 * 1024).await {
            Ok(b) => b,
            Err(err) => {
                tracing::warn!("subtitle download failed: {err}");
                return None;
            }
        };
        let text = String::from_utf8_lossy(&bytes).to_string();
        let format = detect_format(Some(track.url.as_str()), &text);
        let vtt = match convert_to_vtt(&text, Some(format)) {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!("subtitle conversion failed: {err}");
                return None;
            }
        };
        if tokio::fs::create_dir_all(&self.paths.subtitles_dir).await.is_err() {
            return None;
        }
        let stem = sanitize_filename(&format!("{}-{}", target_id, track.id));
        let path = self.paths.subtitles_dir.join(format!("{stem}.vtt"));
        if let Err(err) = tokio::fs::write(&path, vtt.as_bytes()).await {
            tracing::warn!("subtitle cache write failed: {err}");
            return None;
        }
        let label = track
            .label
            .clone()
            .unwrap_or_else(|| format!("{} ({})", track.lang, req.title));
        Some(SubtitleFile {
            path,
            lang: track.lang.clone(),
            title: label,
        })
    }

    pub async fn play(&self, req: PlayRequest) -> Result<PlayerState> {
        let _op = self.op_lock.lock().await;
        // Stop any previous session first (persists its progress).
        self.stop_internal().await;

        let settings = self.db.get_settings().await?;
        let mpv_binary = self.mpv_path.clone().ok_or_else(|| {
            LaflixError::Unavailable(
                "mpv playback engine not found. Install mpv or set LAFLIX_MPV_PATH, then restart LAFLIX."
                    .into(),
            )
        })?;

        let (target_url, target_torrent_id, _) = self.prepare_target(&req.source, &settings).await?;
        let mut torrent_id = if matches!(req.source.source_type, SourceType::Magnet | SourceType::Torrent) {
            target_torrent_id
        } else {
            None
        };

        let mut start_position = req.start_position_seconds.unwrap_or(0.0);
        if !start_position.is_finite() || start_position < 0.0 || settings.playback.resume_behavior == "never" {
            start_position = 0.0;
        }

        let auto_sub = self.prepare_auto_subtitle(&settings, &req, &req.source).await;
        let sub_lang_for_mpv = if auto_sub.is_some() {
            Some(settings.playback.subtitle_language.trim().to_lowercase())
        } else if !settings.playback.subtitle_language.trim().is_empty() {
            Some(settings.playback.subtitle_language.trim().to_lowercase())
        } else {
            None
        };
        let subtitle_files: Vec<(PathBuf, String, String)> = auto_sub
            .iter()
            .map(|s| (s.path.clone(), s.lang.clone(), s.title.clone()))
            .collect();

        let engine = match MpvEngine::spawn(mpv_binary).await {
            Ok(engine) => engine,
            Err(err) => {
                self.cleanup_torrent(torrent_id.as_deref(), true).await;
                return Err(err);
            }
        };
        let events = engine.subscribe();

        // Forward decrypted HTTP headers configured on a DirectUrl provider to
        // mpv (`http-header-fields`). Add-on streams never carry headers.
        let http_headers = match self.db.get_provider(&req.source.provider_id).await {
            Ok(Some(record)) => crate::secrets::provider_headers(&self.secret_key, &record),
            _ => Vec::new(),
        };

        let load_opts = MpvLoadOptions {
            start_seconds: if start_position > 0.0 { Some(start_position) } else { None },
            http_headers,
            subtitle_files,
            subtitle_scale: Some(settings.playback.subtitle_scale.clamp(50, 300)),
            audio_language: if settings.playback.preferred_audio_language.trim().is_empty() {
                None
            } else {
                Some(settings.playback.preferred_audio_language.trim().to_lowercase())
            },
            subtitle_language: sub_lang_for_mpv,
        };
        if let Err(err) = engine.load(&target_url, load_opts).await {
            engine.shutdown().await;
            self.cleanup_torrent(torrent_id.as_deref(), true).await;
            return Err(err);
        }

        let session_id = uuid::Uuid::new_v4().to_string();
        let info = PlaybackSessionInfo {
            session_id,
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
            quality: req
                .source
                .quality
                .clone()
                .or_else(|| req.source.resolution.clone()),
            behavior_hints: req.source.behavior_hints.clone(),
            engine: "mpv".into(),
            stream_url: Some(target_url.clone()),
            started_at: Utc::now(),
            resumed_from: if start_position > 0.0 { Some(start_position) } else { None },
            next_episode: req.next_episode.clone().map(Box::new),
        };

        let generation = {
            let mut inner = self.inner.lock().await;
            inner.generation = inner.generation.wrapping_add(1);
            let generation = inner.generation;
            inner.engine = Some(engine.clone());
            inner.status = PlayerStatus::Loading;
            inner.error = None;
            inner.session = Some(SessionRuntime {
                info,
                media_id: req.media_id.clone(),
                media_type: req.media_type.clone(),
                poster: req.poster.clone(),
                episode_id: req.episode_id.clone(),
                season: req.season,
                episode: req.episode,
                episode_title: req.episode_title.clone(),
                torrent_id: torrent_id.take(),
                completed_threshold: settings.playback.completed_threshold.clamp(50, 100),
                save_history: settings.privacy.save_watch_history,
                finalized: false,
            });
            generation
        };
        tracing::info!(
            media = %req.media_id,
            session_generation = generation,
            start_position,
            resumed = start_position > 0.0,
            "playback session started"
        );

        // Spawn the watcher after subscribing; broadcast buffers events emitted
        // between load() and now (e.g. FileLoaded).
        let controller = self
            .weak_self
            .get()
            .and_then(|w| w.upgrade())
            .ok_or_else(|| LaflixError::Other("player controller was not bound to an Arc".into()))?;
        let watcher = spawn_watcher(controller, generation, engine, events);
        {
            let mut inner = self.inner.lock().await;
            if inner.generation == generation {
                inner.watcher = Some(watcher);
            } else {
                watcher.abort();
            }
        }

        let inner = self.inner.lock().await;
        Ok(self.build_state(&inner).await)
    }
}

/// Background task driving one playback session: reacts to mpv events, marks
/// EOF/errors, saves progress every 5 s and finalizes progress + history once.
fn spawn_watcher(
    controller: Arc<PlayerController>,
    generation: u64,
    engine: Arc<MpvEngine>,
    mut events: broadcast::Receiver<MpvEvent>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(1));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut last_save = Instant::now();
            let mut finalized = false;

            loop {
                tokio::select! {
                    biased;
                    ev = events.recv() => {
                        match ev {
                            Ok(MpvEvent::FileLoaded) => {
                                let mut inner = controller.inner.lock().await;
                                if inner.generation != generation { break; }
                                if inner.status == PlayerStatus::Loading {
                                    inner.status = if inner.engine.as_ref().map(|e| e.snapshot().paused).unwrap_or(false) {
                                        PlayerStatus::Paused
                                    } else {
                                        PlayerStatus::Playing
                                    };
                                }
                            }
                            Ok(MpvEvent::Error(message)) => {
                                let mut inner = controller.inner.lock().await;
                                if inner.generation != generation { break; }
                                inner.error = Some(message.clone());
                                // An error event may follow end-file(error); finalize persists partial progress.
                                drop(inner);
                                if !finalized {
                                    finalized = true;
                                    controller.finalize_session(generation, false, Some("error")).await;
                                }
                                let mut inner = controller.inner.lock().await;
                                if inner.generation == generation {
                                    inner.status = PlayerStatus::Error;
                                    inner.error = Some(message);
                                }
                            }
                            Ok(MpvEvent::Ended { reason }) => {
                                if reason == "redirect" { continue; }
                                let inner = controller.inner.lock().await;
                                if inner.generation != generation { break; }
                                let is_stop = reason == "stop" || reason == "quit";
                                drop(inner);
                                if !finalized {
                                    finalized = true;
                                    controller.finalize_session(generation, reason == "eof", Some(reason.as_str())).await;
                                }
                                let mut inner = controller.inner.lock().await;
                                if inner.generation == generation && !is_stop {
                                    inner.status = if reason == "error" { PlayerStatus::Error } else { PlayerStatus::Ended };
                                }
                                if reason == "eof" || reason == "error" || is_stop { break; }
                            }
                            Ok(MpvEvent::Exited) => {
                                let inner = controller.inner.lock().await;
                                if inner.generation != generation { break; }
                                let had_session = inner.session.is_some();
                                drop(inner);
                                if !finalized {
                                    controller.finalize_session(generation, false, Some("exited")).await;
                                }
                                let mut inner = controller.inner.lock().await;
                                if inner.generation == generation && had_session {
                                    inner.status = PlayerStatus::Error;
                                    inner.error = Some("mpv exited unexpectedly".into());
                                }
                                break;
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                    _ = ticker.tick() => {
                        {
                            let inner = controller.inner.lock().await;
                            if inner.generation != generation { break; }
                        }
                        let snap = engine.snapshot();
                        if last_save.elapsed() >= Duration::from_secs(5) && snap.position_seconds > 0.0 {
                            last_save = Instant::now();
                            controller.persist_progress(generation, &snap, snap.ended).await;
                        }
                    }
                }
            }
        })
}

impl PlayerController {
    /// Build a progress row for the current session. Returns None when the
    /// generation no longer matches (session replaced or stopped).
    async fn progress_row(&self, generation: u64, snap: &MpvSnapshot, force_completed: bool) -> Option<ProgressUpdateRequest> {
        let inner = self.inner.lock().await;
        if inner.generation != generation {
            return None;
        }
        let session = inner.session.as_ref()?;
        let completed = compute_completed(
            snap.position_seconds,
            snap.duration_seconds,
            session.completed_threshold,
            force_completed,
        );
        Some(ProgressUpdateRequest {
            media_id: session.media_id.clone(),
            media_type: session.media_type.clone(),
            title: Some(session.info.title.clone()),
            poster: session.poster.clone(),
            year: None,
            addon_id: None,
            episode_id: session.episode_id.clone(),
            season: session.season,
            episode: session.episode,
            episode_title: session.episode_title.clone(),
            position_seconds: snap.position_seconds.max(0.0),
            duration_seconds: snap.duration_seconds.max(0.0),
            completed: Some(completed),
        })
    }

    async fn persist_progress(&self, generation: u64, snap: &MpvSnapshot, force_completed: bool) {
        let Some(row) = self.progress_row(generation, snap, force_completed).await else { return };
        if row.completed == Some(false) && row.position_seconds < 1.0 {
            return;
        }
        if let Err(err) = self.db.upsert_progress(&row).await {
            tracing::warn!("progress save failed: {err}");
        }
    }

    /// Persist final progress and append a watch-history entry exactly once per
    /// session. Called from the watcher on EOF/error/exit and from stop().
    async fn finalize_session(&self, generation: u64, ended: bool, reason: Option<&str>) {
        let (context, snap) = {
            let mut inner = self.inner.lock().await;
            if inner.generation != generation {
                return;
            }
            let snap = inner.engine.as_ref().map(|e| e.snapshot()).unwrap_or_default();
            let context = {
                let Some(session) = inner.session.as_mut() else { return };
                if session.finalized {
                    return;
                }
                session.finalized = true;
                FinalContext {
                    media_id: session.media_id.clone(),
                    media_type: session.media_type.clone(),
                    title: session.info.title.clone(),
                    poster: session.poster.clone(),
                    episode_id: session.episode_id.clone(),
                    season: session.season,
                    episode: session.episode,
                    episode_title: session.episode_title.clone(),
                    completed_threshold: session.completed_threshold,
                    save_history: session.save_history,
                }
            };
            if reason == Some("error") {
                inner.status = PlayerStatus::Error;
            }
            (context, snap)
        };
        self.persist_final(&context, &snap, ended, reason).await;
    }

    async fn persist_final(&self, ctx: &FinalContext, snap: &MpvSnapshot, ended: bool, reason: Option<&str>) {
        let position = if snap.position_seconds.is_finite() { snap.position_seconds.max(0.0) } else { 0.0 };
        let duration = if snap.duration_seconds.is_finite() { snap.duration_seconds.max(0.0) } else { 0.0 };
        let completed = compute_completed(
            position,
            duration,
            ctx.completed_threshold,
            ended && reason == Some("eof"),
        );
        // Persist progress unless playback never really started.
        if position >= 1.0 || completed {
            let row = ProgressUpdateRequest {
                media_id: ctx.media_id.clone(),
                media_type: ctx.media_type.clone(),
                title: Some(ctx.title.clone()),
                poster: ctx.poster.clone(),
                year: None,
                addon_id: None,
                episode_id: ctx.episode_id.clone(),
                season: ctx.season,
                episode: ctx.episode,
                episode_title: ctx.episode_title.clone(),
                position_seconds: position,
                duration_seconds: duration,
                completed: Some(completed),
            };
            if let Err(err) = self.db.upsert_progress(&row).await {
                tracing::warn!("final progress save failed: {err}");
            }
        }
        if ctx.save_history && position >= 1.0 {
            let input = HistoryInput {
                media_id: ctx.media_id.clone(),
                media_type: ctx.media_type.clone(),
                title: ctx.title.clone(),
                poster: ctx.poster.clone(),
                episode_id: ctx.episode_id.clone(),
                season: ctx.season,
                episode: ctx.episode,
                episode_title: ctx.episode_title.clone(),
                duration_seconds: if duration > 0.0 { Some(duration) } else { None },
                completed,
            };
            if let Err(err) = self.db.add_history(&input).await {
                tracing::warn!("history write failed: {err}");
            }
        }
    }

    async fn cleanup_torrent(&self, torrent_id: Option<&str>, cleanup: bool) {
        let (Some(engine), Some(id)) = (&self.torrent, torrent_id) else { return };
        if let Err(err) = engine.stop(id, cleanup).await {
            tracing::warn!(torrent = id, "torrent stop failed: {err}");
        }
    }

    /// Serialized by the caller (`op_lock` held).
    async fn stop_internal(&self) {
        let (engine, session, watcher) = {
            let mut inner = self.inner.lock().await;
            inner.generation = inner.generation.wrapping_add(1);
            let watcher = inner.watcher.take();
            let engine = inner.engine.take();
            let session = inner.session.take();
            (engine, session, watcher)
        };
        if let Some(watcher) = watcher {
            watcher.abort();
        }
        let snap = engine.as_ref().map(|e| e.snapshot()).unwrap_or_default();
        let mut torrent_id: Option<String> = None;
        if let Some(session) = session {
            if !session.finalized {
                let ctx = FinalContext {
                    media_id: session.media_id.clone(),
                    media_type: session.media_type.clone(),
                    title: session.info.title.clone(),
                    poster: session.poster.clone(),
                    episode_id: session.episode_id.clone(),
                    season: session.season,
                    episode: session.episode,
                    episode_title: session.episode_title.clone(),
                    completed_threshold: session.completed_threshold,
                    save_history: session.save_history,
                };
                let ended_by_eof = snap.ended;
                self.persist_final(&ctx, &snap, ended_by_eof, if ended_by_eof { Some("eof") } else { Some("stop") })
                    .await;
            }
            torrent_id = session.torrent_id.clone();
        }
        if let Some(engine) = engine {
            let _ = tokio::time::timeout(Duration::from_secs(3), engine.shutdown()).await;
        }
        if let Some(id) = torrent_id {
            let cleanup = self
                .db
                .get_settings()
                .await
                .map(|s| s.streaming.torrent_stop_after_playback)
                .unwrap_or(true);
            self.cleanup_torrent(Some(&id), cleanup).await;
        }
        let mut inner = self.inner.lock().await;
        inner.engine = None;
        inner.status = PlayerStatus::Idle;
        inner.error = None;
        drop(inner);
    }

    async fn command_inner(&self, cmd: PlayerCommand) -> Result<()> {
        let (engine, status) = {
            let inner = self.inner.lock().await;
            (inner.engine.clone(), inner.status)
        };
        let engine = engine.ok_or_else(|| LaflixError::Unavailable("no active playback session".into()))?;

        match cmd {
            PlayerCommand::Play => {
                engine.set_property("pause", json!(false)).await?;
                self.set_status(PlayerStatus::Playing).await;
            }
            PlayerCommand::Pause => {
                engine.set_property("pause", json!(true)).await?;
                self.set_status(PlayerStatus::Paused).await;
            }
            PlayerCommand::TogglePause => {
                let now_paused = engine.snapshot().paused || status == PlayerStatus::Paused;
                engine.set_property("pause", json!(!now_paused)).await?;
                self.set_status(if now_paused { PlayerStatus::Playing } else { PlayerStatus::Paused }).await;
            }
            PlayerCommand::Seek { position_seconds } => {
                if !position_seconds.is_finite() {
                    return Err(LaflixError::InvalidInput("seek position must be finite".into()));
                }
                let snap = engine.snapshot();
                let max = if snap.duration_seconds > 0.0 { snap.duration_seconds } else { f64::MAX };
                let target = position_seconds.clamp(0.0, max);
                engine.command(&[json!("seek"), json!(target), json!("absolute")]).await?;
            }
            PlayerCommand::SeekBy { delta_seconds } => {
                if !delta_seconds.is_finite() {
                    return Err(LaflixError::InvalidInput("seek delta must be finite".into()));
                }
                let snap = engine.snapshot();
                let max = if snap.duration_seconds > 0.0 { snap.duration_seconds } else { f64::MAX };
                let target = (snap.position_seconds + delta_seconds).clamp(0.0, max);
                engine.command(&[json!("seek"), json!(target), json!("absolute")]).await?;
            }
            PlayerCommand::SetVolume { volume } => {
                let v = volume.clamp(0.0, 100.0);
                engine.set_property("volume", json!(v)).await?;
            }
            PlayerCommand::SetMute { muted } => {
                engine.set_property("mute", json!(muted)).await?;
            }
            PlayerCommand::SetSpeed { speed } => {
                if !speed.is_finite() || !(0.25..=4.0).contains(&speed) {
                    return Err(LaflixError::InvalidInput("speed must be between 0.25 and 4.0".into()));
                }
                engine.set_property("speed", json!(speed)).await?;
            }
            PlayerCommand::SetFullscreen { fullscreen } => {
                engine.set_property("fullscreen", json!(fullscreen)).await?;
            }
            PlayerCommand::SetAudioTrack { id } => {
                let value = track_value(&id)?;
                engine.set_property("aid", value).await?;
            }
            PlayerCommand::SetSubtitleTrack { id } => {
                let value = track_value(&id)?;
                engine.set_property("sid", value).await?;
            }
            PlayerCommand::AddSubtitle { url, lang, title } => {
                let parsed = validate_url(&url, &UrlPolicy { allow_private_network: true })?;
                let title = title.unwrap_or_else(|| "External subtitle".into());
                let lang = lang.unwrap_or_default();
                engine
                    .command(&[json!("sub-add"), json!(parsed.to_string()), json!("select"), json!(title), json!(lang)])
                    .await?;
            }
            PlayerCommand::SetAspectRatio { ratio } => {
                let mapped = match ratio.as_str() {
                    "auto" | "-1" | "" => "-1",
                    "fill" | "-2" => "-2",
                    "16:9" | "4:3" | "21:9" | "1.85:1" | "2.39:1" | "1:1" => ratio.as_str(),
                    _ => return Err(LaflixError::InvalidInput(format!("unsupported aspect ratio '{ratio}'"))),
                };
                engine.set_property("video-aspect-override", json!(mapped)).await?;
            }
            PlayerCommand::Stop => {
                // handled by `command` before calling command_inner
            }
        }
        Ok(())
    }

    async fn set_status(&self, status: PlayerStatus) {
        let mut inner = self.inner.lock().await;
        if inner.session.is_some() {
            inner.status = status;
        }
    }

    pub async fn command(&self, cmd: PlayerCommand) -> Result<PlayerState> {
        if matches!(cmd, PlayerCommand::Stop) {
            self.stop().await?;
            return Ok(self.state().await);
        }
        // Serialize transport commands with play/stop, but allow state polling.
        let _op = self.op_lock.lock().await;
        {
            let inner = self.inner.lock().await;
            if inner.session.is_none() {
                return Err(LaflixError::Unavailable("no active playback session".into()));
            }
        }
        if let Err(err) = self.command_inner(cmd).await {
            return Err(err);
        }
        let inner = self.inner.lock().await;
        Ok(self.build_state(&inner).await)
    }

    pub async fn stop(&self) -> Result<()> {
        let _op = self.op_lock.lock().await;
        self.stop_internal().await;
        Ok(())
    }

    /// Called during application shutdown.
    pub async fn shutdown(&self) {
        let _ = self.stop().await;
    }
}

struct SubtitleFile {
    path: PathBuf,
    lang: String,
    title: String,
}

/// Session fields copied out of the state lock before final persistence.
struct FinalContext {
    media_id: String,
    media_type: String,
    title: String,
    poster: Option<String>,
    episode_id: Option<String>,
    season: Option<u32>,
    episode: Option<u32>,
    episode_title: Option<String>,
    completed_threshold: u32,
    save_history: bool,
}

fn track_value(id: &str) -> Result<Value> {
    let id = id.trim();
    if id == "no" || id == "auto" {
        return Ok(Value::String(id.to_string()));
    }
    id.parse::<u32>()
        .map(|n| json!(n))
        .map_err(|_| LaflixError::InvalidInput(format!("invalid track id '{id}'")))
}

fn compute_completed(position: f64, duration: f64, threshold_percent: u32, forced: bool) -> bool {
    if forced {
        return true;
    }
    if duration <= 0.0 {
        return false;
    }
    (position / duration) * 100.0 >= threshold_percent as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_threshold_math() {
        assert!(!compute_completed(0.0, 0.0, 92, false));
        assert!(compute_completed(0.0, 0.0, 92, true));
        assert!(!compute_completed(919.0, 1000.0, 92, false));
        assert!(compute_completed(920.0, 1000.0, 92, false));
        assert!(compute_completed(10.0, 6000.0, 92, true));
    }

    #[test]
    fn track_values_validate() {
        assert_eq!(track_value("no").unwrap(), json!("no"));
        assert_eq!(track_value("auto").unwrap(), json!("auto"));
        assert_eq!(track_value("2").unwrap(), json!(2));
        assert!(track_value("1; quit").is_err());
        assert!(track_value("-1").is_err());
    }
}
