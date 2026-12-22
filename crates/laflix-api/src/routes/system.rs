use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use laflix_core::Result;
use serde::Serialize;

use crate::error::{ApiError, ApiResult};
use crate::{AppState, API_VERSION, APP_NAME, VERSION};

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/bootstrap", get(bootstrap))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub mpv_available: bool,
    pub mpv_path: Option<String>,
    pub mpv_version: Option<String>,
    pub torrent_available: bool,
    /// Always false: LAFLIX compiles librqbit with uploads disabled and never seeds.
    pub upload_enabled: bool,
    /// FFmpeg/FFprobe available for in-window playback of transcoded media.
    pub ffmpeg_available: bool,
    pub ffmpeg_path: Option<String>,
    pub ffmpeg_version: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathsInfo {
    pub data_dir: String,
    pub cache_dir: String,
    pub download_dir: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapResponse {
    pub app_name: &'static str,
    pub version: &'static str,
    pub api_version: &'static str,
    pub status: laflix_core::SystemStatus,
    pub engine: EngineInfo,
    pub paths: PathsInfo,
    pub started_at: chrono::DateTime<Utc>,
}

async fn bootstrap(State(state): State<AppState>) -> ApiResult<Json<BootstrapResponse>> {
    Ok(Json(BootstrapResponse {
        app_name: APP_NAME,
        version: VERSION,
        api_version: API_VERSION,
        status: state.system_status(),
        engine: EngineInfo {
            mpv_available: state.player.engine_available(),
            mpv_path: state.player.engine_path(),
            mpv_version: state.player.engine_version(),
            torrent_available: state.torrent_available(),
            upload_enabled: false,
            ffmpeg_available: state.webplayer.ffmpeg_available(),
            ffmpeg_path: state.webplayer.ffmpeg_path(),
            ffmpeg_version: state.webplayer.ffmpeg_version(),
        },
        paths: PathsInfo {
            data_dir: state.paths.data_dir.to_string_lossy().to_string(),
            cache_dir: state.paths.cache_dir.to_string_lossy().to_string(),
            download_dir: state.paths.download_dir.to_string_lossy().to_string(),
        },
        started_at: state.started_at,
    }))
}

/// Shared helper for handlers that just need to map `Result` into `ApiError`.
#[allow(dead_code)]
pub(crate) fn map<T>(result: Result<T>) -> ApiResult<T> {
    result.map_err(ApiError::from)
}
