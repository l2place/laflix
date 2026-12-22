use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use laflix_core::{BackupPayload, LaflixError, Settings, StorageReport};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::routes::settings::validate_settings;
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/storage", get(storage_report))
        .route("/api/storage/cache/clear", post(clear_cache))
        .route("/api/backup", get(export_backup).post(import_backup))
        .route("/api/privacy/clear-activity", post(clear_activity))
        .route("/api/privacy/reset", post(reset_local_data))
}

async fn storage_report(State(state): State<AppState>) -> ApiResult<Json<StorageReport>> {
    let report = state
        .db
        .storage_report(&state.paths)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(report))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClearCacheResponse {
    cleared_entries: u64,
    storage: StorageReport,
}

async fn clear_cache(State(state): State<AppState>) -> ApiResult<Json<ClearCacheResponse>> {
    let cleared_entries = state.db.cache_clear().await.map_err(ApiError::from)?;
    let storage = state
        .db
        .storage_report(&state.paths)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(ClearCacheResponse {
        cleared_entries,
        storage,
    }))
}

async fn export_backup(State(state): State<AppState>) -> ApiResult<Json<BackupPayload>> {
    let payload = state.db.export_backup().await.map_err(ApiError::from)?;
    Ok(Json(payload))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportResponse {
    watchlist: u32,
    favorites: u32,
    progress: u32,
    collections: u32,
    settings_applied: bool,
}

async fn import_backup(
    State(state): State<AppState>,
    Json(payload): Json<BackupPayload>,
) -> ApiResult<Json<ImportResponse>> {
    if payload.version == 0 || payload.version > 1 {
        return Err(ApiError(LaflixError::Validation(format!(
            "unsupported backup version {} (this build reads version 1)",
            payload.version
        ))));
    }
    // Validate settings before mutating anything so a bad file fails cleanly.
    let parsed_settings: Option<Settings> = match &payload.settings {
        Some(value) if !value.is_null() => {
            let parsed: Settings = serde_json::from_value(value.clone()).map_err(|e| {
                ApiError(LaflixError::Validation(format!(
                    "backup contains invalid settings: {e}"
                )))
            })?;
            Some(validate_settings(parsed).map_err(ApiError::from)?)
        }
        _ => None,
    };

    let summary = state.db.import_backup(&payload).await.map_err(ApiError::from)?;
    let mut settings_applied = false;
    if let Some(settings) = parsed_settings {
        state.db.save_settings(&settings).await.map_err(ApiError::from)?;
        settings_applied = true;
        if let Some(torrent) = &state.torrent {
            let _ = torrent
                .set_download_limit(settings.streaming.torrent_max_download_kbps)
                .await;
        }
    }
    Ok(Json(ImportResponse {
        watchlist: summary.watchlist,
        favorites: summary.favorites,
        progress: summary.progress,
        collections: summary.collections,
        settings_applied,
    }))
}

async fn clear_activity(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    state
        .db
        .clear_viewing_activity()
        .await
        .map_err(ApiError::from)?;
    Ok(Json(json!({ "cleared": true })))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetRequest {
    #[serde(default)]
    confirm: bool,
    #[serde(default = "default_true")]
    keep_addons: bool,
    #[serde(default = "default_true")]
    keep_providers: bool,
}

fn default_true() -> bool {
    true
}

async fn reset_local_data(
    State(state): State<AppState>,
    Json(body): Json<ResetRequest>,
) -> ApiResult<Json<Value>> {
    if !body.confirm {
        return Err(ApiError(LaflixError::Validation(
            "reset requires confirm: true".into(),
        )));
    }

    if !body.keep_addons {
        for addon in state.addons.list() {
            if let Err(err) = state.addons.remove(&addon.id).await {
                tracing::warn!(addon = %addon.id, %err, "could not remove add-on during reset");
            }
        }
    }

    let mut tx = state.db.pool().begin().await.map_err(map_db)?;
    for table in [
        "watchlist",
        "favorites",
        "playback_progress",
        "watch_history",
        "collections",
        "search_history",
        "cache_metadata",
        "settings",
    ] {
        let sql = format!("DELETE FROM {table}");
        sqlx::query(&sql).execute(&mut *tx).await.map_err(map_db)?;
    }
    if !body.keep_providers {
        sqlx::query("DELETE FROM providers")
            .execute(&mut *tx)
            .await
            .map_err(map_db)?;
    }
    tx.commit().await.map_err(map_db)?;

    if let Some(torrent) = &state.torrent {
        let _ = torrent.set_download_limit(None).await;
    }
    Ok(Json(json!({ "reset": true })))
}

fn map_db(err: sqlx::Error) -> ApiError {
    ApiError(LaflixError::Database(err.to_string()))
}
