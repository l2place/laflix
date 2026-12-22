use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use laflix_core::{PlayRequest, PlayerCommand, PlayerState, TorrentStatus};

use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/player", get(player_state))
        .route("/api/play", post(play))
        .route("/api/player/command", post(player_command))
        .route("/api/torrents", get(torrents))
}

async fn player_state(State(state): State<AppState>) -> Json<PlayerState> {
    Json(state.player.state().await)
}

async fn play(State(state): State<AppState>, Json(request): Json<PlayRequest>) -> ApiResult<Json<PlayerState>> {
    let state_out = state.player.play(request).await.map_err(ApiError::from)?;
    Ok(Json(state_out))
}

async fn player_command(
    State(state): State<AppState>,
    Json(command): Json<PlayerCommand>,
) -> ApiResult<Json<PlayerState>> {
    let state_out = state.player.command(command).await.map_err(ApiError::from)?;
    Ok(Json(state_out))
}

async fn torrents(State(state): State<AppState>) -> Json<Vec<TorrentStatus>> {
    match &state.torrent {
        Some(engine) => Json(engine.list().await),
        None => Json(Vec::new()),
    }
}
