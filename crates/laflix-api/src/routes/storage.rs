use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use laflix_core::{BackupPayload, LaflixError, Settings, StorageReport};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::routes::settings::validate_settings;
use crate::secrets::{encrypt_provider, export_provider};
use laflix_providers::validate_provider_record;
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
    let mut payload = state.db.export_backup().await.map_err(ApiError::from)?;
    // Provider configs are sealed with this device's key in SQLite; the
    // portable export carries decrypted header values so another device can
    // re-seal them with its own key on import.
    let records = state.db.list_providers().await.map_err(ApiError::from)?;
    payload.providers = records
        .iter()
        .map(|record| export_provider(&state.secret_key, record))
        .collect();
    Ok(Json(payload))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportResponse {
    watchlist: u32,
    favorites: u32,
    progress: u32,
    collections: u32,
    watch_history: u32,
    search_history: u32,
    addons: u32,
    providers: u32,
    settings_applied: bool,
}

async fn import_backup(
    State(state): State<AppState>,
    Json(payload): Json<BackupPayload>,
) -> ApiResult<Json<ImportResponse>> {
    if payload.version == 0 || payload.version > 2 {
        return Err(ApiError(LaflixError::Validation(format!(
            "unsupported backup version {} (this build reads versions 1-2)",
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

    // Validate providers up front as well, so a malformed entry cannot leave a
    // half-imported data file behind.
    let mut providers_to_import: Vec<laflix_core::ProviderRecord> = Vec::with_capacity(payload.providers.len());
    for provider in &payload.providers {
        let mut record = provider.clone();
        record.id = record.id.trim().to_string();
        if record.id.is_empty() {
            return Err(ApiError(LaflixError::Validation(
                "backup contains a provider without an id".into(),
            )));
        }
        if record.id.chars().count() > 128 {
            return Err(ApiError(LaflixError::Validation(
                "backup contains a provider with an oversized id".into(),
            )));
        }
        record.name = record.name.trim().to_string();
        let name = record.name.as_str();
        if name.is_empty() || name.chars().count() > 80 {
            return Err(ApiError(LaflixError::Validation(
                "backup contains a provider with an invalid name".into(),
            )));
        }
        if !(-100..=100).contains(&record.priority) {
            return Err(ApiError(LaflixError::Validation(
                "backup contains a provider with an out-of-range priority".into(),
            )));
        }
        if !record.config.is_object() {
            return Err(ApiError(LaflixError::Validation(
                "backup contains a provider whose config is not an object".into(),
            )));
        }
        // Headers in a portable file always carry plaintext `value`; never let
        // a foreign `valueSealed` blob through (it would be undecryptable here).
        if let Some(headers) = record.config.get("headers").and_then(Value::as_array) {
            if headers
                .iter()
                .any(|h| h.as_object().is_some_and(|obj| obj.contains_key("valueSealed")))
            {
                return Err(ApiError(LaflixError::Validation(
                    "backup provider headers must use plaintext value, not valueSealed".into(),
                )));
            }
        }
        validate_provider_record(&record).map_err(ApiError::from)?;
        if record.created_at.timestamp() == 0 {
            record.created_at = chrono::Utc::now();
        }
        providers_to_import.push(record);
    }

    let summary = state.db.import_backup(&payload).await.map_err(ApiError::from)?;
    if summary.addons > 0 {
        state.addons.reload().await.map_err(ApiError::from)?;
    }
    let mut providers_imported = 0u32;
    for record in &providers_to_import {
        let stored = encrypt_provider(&state.secret_key, record).map_err(ApiError::from)?;
        state.db.upsert_provider(&stored).await.map_err(ApiError::from)?;
        providers_imported += 1;
    }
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
        watch_history: summary.watch_history,
        search_history: summary.search_history,
        addons: summary.addons,
        providers: providers_imported,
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
