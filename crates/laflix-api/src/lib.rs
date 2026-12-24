//! Local HTTP API for LAFLIX.
//!
//! The API binds to loopback only and authenticates every request with a
//! per-run bearer token. It exposes the Rust core (add-ons, metadata engine,
//! stream resolver, torrent engine, player and SQLite library) to the React
//! frontend and to the Tauri shell.

pub mod adapters;
pub mod error;
pub mod player;
pub mod routes;
pub mod secrets;
pub mod subtitle_sync;
pub mod webplayer;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderValue, Method, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use chrono::{DateTime, Utc};
use laflix_addons::AddonManager;
use laflix_core::{AppPaths, LaflixError, Result, SystemStatus};
use laflix_database::Database;
use laflix_metadata::MetadataEngine;
use laflix_player::{discover_mpv, mpv_version};
use laflix_security::constant_time_eq;
use laflix_torrent::TorrentEngine;
use serde_json::json;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;

use crate::adapters::DbMetadataCache;
use crate::player::PlayerController;
use crate::webplayer::WebPlayer;

pub const APP_NAME: &str = "LAFLIX";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const API_VERSION: &str = "1";
/// Official Torrentio add-on manifest used by the installer's optional
/// post-install step (https://torrentio.org).
pub const TORRENTIO_MANIFEST_URL: &str = "https://torrentio.strem.fun/manifest.json";
/// Marker written by the Windows installer when the user opts in to
/// automatic Torrentio installation. Contains the manifest URL to install.
pub const INSTALL_TORRENTIO_FLAG: &str = "install-torrentio.flag";

/// Shared state for every route handler.
#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Database>,
    pub paths: AppPaths,
    pub addons: Arc<AddonManager>,
    pub metadata: Arc<MetadataEngine>,
    pub torrent: Option<Arc<TorrentEngine>>,
    pub player: Arc<PlayerController>,
    /// In-window (embedded) playback engine backed by FFmpeg HLS / direct video.
    pub webplayer: Arc<WebPlayer>,
    pub token: Arc<String>,
    /// AES-256-GCM key from `<data_dir>/secret.key`, used to seal provider
    /// credentials (HTTP headers) at rest in SQLite.
    pub secret_key: [u8; 32],
    pub started_at: DateTime<Utc>,
    pub addon_timeout_secs: u64,
    /// Short-lived cache for the live add-on registry (manifest verification is
    /// network-heavy). Refreshed on demand with `?refresh=1`.
    pub registry_cache: Arc<tokio::sync::Mutex<Option<(std::time::Instant, Vec<laflix_core::RegistryAddon>)>>>,
}

impl AppState {
    /// Open the database, load persisted add-ons and settings, start the
    /// torrent engine (best-effort) and locate mpv.
    pub async fn initialize(paths: AppPaths, token: String) -> Result<Self> {
        paths
            .ensure()
            .map_err(|e| LaflixError::Io(format!("cannot create app directories: {e}")))?;

        let secret_key = laflix_security::load_or_create_key(&paths.secret_key_path)?;
        let db = Arc::new(Database::connect(&paths.db_path).await?);
        let settings = db.get_settings().await?;
        let addon_timeout_secs = settings.streaming.addon_timeout_seconds.clamp(5, 120);

        let addons = adapters::build_addon_manager(
            db.clone(),
            addon_timeout_secs,
            settings.addons.allow_local_network_addons,
        )
        .await?;

        // Optional installer step: the Windows setup can write a marker so the
        // first launch automatically installs the Torrentio add-on. The marker
        // body is the manifest URL (falls back to the official one if empty).
        let torrentio_flag = paths.data_dir.join(INSTALL_TORRENTIO_FLAG);
        if torrentio_flag.is_file() {
            let manifest_url = match tokio::fs::read_to_string(&torrentio_flag).await {
                Ok(text) => {
                    let cleaned = text.trim().trim_start_matches('\u{feff}').trim().to_string();
                    if cleaned.is_empty() {
                        TORRENTIO_MANIFEST_URL.to_string()
                    } else {
                        cleaned
                    }
                }
                Err(_) => TORRENTIO_MANIFEST_URL.to_string(),
            };
            let _ = tokio::fs::remove_file(&torrentio_flag).await;
            let addons_for_torrentio = addons.clone();
            tokio::spawn(async move {
                match addons_for_torrentio.install(&manifest_url).await {
                    Ok(addon) => tracing::info!(
                        addon = %addon.id,
                        url = %manifest_url,
                        "auto-installed the add-on requested by the installer"
                    ),
                    Err(LaflixError::Conflict(_)) => tracing::info!(
                        url = %manifest_url,
                        "installer-requested add-on is already installed"
                    ),
                    Err(err) => tracing::warn!(
                        %err,
                        url = %manifest_url,
                        "could not auto-install the installer-requested add-on"
                    ),
                }
            });
        }

        let metadata = Arc::new(MetadataEngine::new(
            addons.clone(),
            Arc::new(DbMetadataCache::new(db.clone())),
            6 * 60 * 60,
            Duration::from_secs(addon_timeout_secs.clamp(5, 60)),
        ));

        let download_dir = if settings.streaming.torrent_download_dir.trim().is_empty() {
            paths.download_dir.clone()
        } else {
            PathBufExt::from_str_lossy(&settings.streaming.torrent_download_dir)
        };
        let torrent = match TorrentEngine::new(download_dir.clone()).await {
            Ok(engine) => Some(Arc::new(engine)),
            Err(err) => {
                tracing::warn!(%err, "torrent engine unavailable; magnet streams will be disabled");
                None
            }
        };

        let mpv_path = discover_mpv();
        let mpv_ver = mpv_path.as_ref().and_then(|p| mpv_version(p));
        if let Some(path) = &mpv_path {
            tracing::info!(mpv = %path.display(), version = mpv_ver.as_deref().unwrap_or("unknown"), "mpv located");
        } else {
            tracing::warn!("mpv was not found; playback endpoints will report engine unavailable");
        }

        let player = Arc::new(PlayerController::new(
            db.clone(),
            addons.clone(),
            torrent.clone(),
            paths.clone(),
            mpv_path,
            mpv_ver,
            secret_key,
        ));
        player.bind_self();

        let webplayer_ffmpeg = webplayer::discover_ffmpeg_tools().await;
        match &webplayer_ffmpeg {
            Some(tools) => tracing::info!(
                ffmpeg = %tools.ffmpeg.display(),
                version = tools.version.as_deref().unwrap_or("unknown"),
                "ffmpeg located for embedded playback"
            ),
            None => tracing::warn!(
                "ffmpeg was not found; embedded playback will only support direct MP4/WebM URLs"
            ),
        }
        let webplayer = Arc::new(WebPlayer::new(
            db.clone(),
            torrent.clone(),
            paths.clone(),
            webplayer_ffmpeg,
        ));

        // Background health checks (bounded, only when auto-check is enabled).
        if settings.addons.auto_check_updates {
            let addons_bg = addons.clone();
            let interval = Duration::from_secs((settings.addons.health_check_interval_minutes.max(5) as u64) * 60);
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(interval).await;
                    if addons_bg.list().iter().any(|a| a.enabled) {
                        if let Err(err) = addons_bg.check_all_health().await {
                            tracing::debug!(%err, "background add-on health check failed");
                        }
                    }
                }
            });
        }

        Ok(Self {
            db,
            paths,
            addons,
            metadata,
            torrent,
            player,
            webplayer,
            token: Arc::new(token),
            secret_key,
            started_at: Utc::now(),
            addon_timeout_secs,
            registry_cache: Arc::new(tokio::sync::Mutex::new(None)),
        })
    }

    pub fn system_status(&self) -> SystemStatus {
        let addons = self.addons.list();
        let enabled: Vec<_> = addons.iter().filter(|a| a.enabled && a.permissions.network).collect();
        let catalog_capable = enabled
            .iter()
            .filter(|a| a.status != laflix_core::AddonStatus::Unreachable && a.manifest.has_resource("catalog"))
            .count();
        let stream_capable = enabled
            .iter()
            .filter(|a| a.status != laflix_core::AddonStatus::Unreachable && a.manifest.has_resource("stream"))
            .count();
        SystemStatus {
            addons_installed: addons.len(),
            addons_enabled: enabled.len(),
            catalog_capable_addons: catalog_capable,
            stream_capable_addons: stream_capable,
            mpv_available: self.player.engine_available(),
            mpv_path: self.player.engine_path(),
            torrent_engine_available: self.torrent.is_some(),
            default_download_dir: self
                .paths
                .download_dir
                .to_string_lossy()
                .to_string(),
        }
    }

    pub fn torrent_available(&self) -> bool {
        self.torrent.as_ref().map(|t| t.is_available()).unwrap_or(false)
    }
}

/// Tiny helper to keep the path conversion readable.
struct PathBufExt;
impl PathBufExt {
    fn from_str_lossy(value: &str) -> std::path::PathBuf {
        std::path::PathBuf::from(value.trim())
    }
}

async fn require_auth(State(state): State<AppState>, request: Request<axum::body::Body>, next: Next) -> Response {
    let provided = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|v| v.trim().to_string());
    let authorized = provided
        .as_deref()
        .map(|token| constant_time_eq(token, &state.token))
        .unwrap_or(false);
    if !authorized {
        let body = json!({
            "error": {
                "code": "unauthorized",
                "message": "A valid bearer token is required. The token is issued per run by the LAFLIX backend.",
                "status": 401,
            }
        });
        return (StatusCode::UNAUTHORIZED, axum::Json(body)).into_response();
    }
    next.run(request).await
}

fn cors_layer() -> CorsLayer {
    let origins = [
        "http://127.0.0.1:5173",
        "http://localhost:5173",
        "http://127.0.0.1:4173",
        "http://localhost:4173",
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
    ];
    let allowed: Vec<HeaderValue> = origins.iter().filter_map(|o| HeaderValue::from_str(o).ok()).collect();
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            axum::http::header::AUTHORIZATION,
            axum::http::header::CONTENT_TYPE,
            axum::http::header::ACCEPT,
        ])
        .max_age(Duration::from_secs(3600))
}

/// Build the complete API router.
pub fn build_router(state: AppState) -> Router {
    let protected = routes::api_routes()
        .layer(middleware::from_fn_with_state(state.clone(), require_auth));

    let health = Router::new().route(
        "/api/health",
        get(|| async { axum::Json(json!({ "status": "ok", "name": APP_NAME, "version": VERSION })) }),
    );

    Router::new()
        .merge(health)
        .merge(protected)
        .with_state(state)
        .layer(RequestBodyLimitLayer::new(8 * 1024 * 1024))
        .layer(TraceLayer::new_for_http())
        .layer(cors_layer())
}

/// Serve the API on an already-bound listener until `shutdown` resolves.
pub async fn serve(
    state: AppState,
    listener: tokio::net::TcpListener,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<()> {
    let router = build_router(state);
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown)
        .await
        .map_err(|e| LaflixError::Io(format!("server error: {e}")))
}

/// Bind the API to a loopback port (`0` picks a free port).
pub async fn bind(port: u16) -> Result<(tokio::net::TcpListener, u16)> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| LaflixError::Io(format!("cannot bind 127.0.0.1:{port}: {e}")))?;
    let local = listener
        .local_addr()
        .map_err(|e| LaflixError::Io(format!("cannot read bound port: {e}")))?;
    Ok((listener, local.port()))
}
