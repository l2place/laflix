use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use laflix_core::PlayRequest;

use crate::error::{ApiError, ApiResult};
use crate::subtitle_sync::{SyncSubtitleRequest, SyncSubtitleResult};
use crate::webplayer::{WebPlayerCommand, WebPlayerSession};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/webplayer/start", post(start))
        .route("/api/webplayer/state", get(state))
        .route("/api/webplayer/command", post(command))
        .route("/api/webplayer/sync-subtitle", post(sync_subtitle))
        .route("/api/webplayer/hls/{session_id}/{epoch}/{file}", get(hls_file))
}

async fn start(State(state): State<AppState>, Json(request): Json<PlayRequest>) -> ApiResult<Json<WebPlayerSession>> {
    let session = state.webplayer.start(&request).await.map_err(ApiError::from)?;
    Ok(Json(session))
}

async fn state(State(state): State<AppState>) -> Json<Option<WebPlayerSession>> {
    Json(state.webplayer.state().await)
}

async fn command(
    State(state): State<AppState>,
    Json(command): Json<WebPlayerCommand>,
) -> ApiResult<Json<Option<WebPlayerSession>>> {
    let session = state.webplayer.command(command).await.map_err(ApiError::from)?;
    Ok(Json(session))
}

async fn sync_subtitle(
    State(state): State<AppState>,
    Json(request): Json<SyncSubtitleRequest>,
) -> ApiResult<Json<SyncSubtitleResult>> {
    let result = state
        .webplayer
        .sync_subtitles(&request)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(result))
}

async fn hls_file(
    State(state): State<AppState>,
    Path((session_id, epoch, file)): Path<(String, String, String)>,
) -> ApiResult<Response> {
    let (bytes, mime) = state
        .webplayer
        .hls_file(&session_id, &epoch, &file)
        .await
        .map_err(ApiError::from)?;
    let cache = if mime.starts_with("application/vnd.apple.mpegurl") {
        "no-store"
    } else {
        "public, max-age=60"
    };
    let mut response = (StatusCode::OK, bytes).into_response();
    let headers = response.headers_mut();
    if let Ok(value) = header::HeaderValue::from_str(mime) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    if let Ok(value) = header::HeaderValue::from_str(cache) {
        headers.insert(header::CACHE_CONTROL, value);
    }
    Ok(response)
}
