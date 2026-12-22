use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use laflix_core::{AddonConfigUpdate, AddonHealth, InstalledAddon, LaflixError, RegistryAddon};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/addons", get(list_addons).post(install_addon))
        .route("/api/addons/health", post(check_all_health))
        .route("/api/addons/registry", get(registry))
        .route("/api/addons/{id}", axum::routing::patch(update_addon).delete(remove_addon))
        .route("/api/addons/{id}/health", post(check_health))
}

async fn list_addons(State(state): State<AppState>) -> Json<Vec<InstalledAddon>> {
    Json(state.addons.list())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallRequest {
    manifest_url: String,
}

async fn install_addon(
    State(state): State<AppState>,
    Json(body): Json<InstallRequest>,
) -> ApiResult<Json<InstalledAddon>> {
    let url = body.manifest_url.trim();
    if url.is_empty() {
        return Err(ApiError(LaflixError::Validation("manifest URL is required".into())));
    }
    if url.chars().count() > 2048 {
        return Err(ApiError(LaflixError::Validation("manifest URL is too long".into())));
    }
    let addon = state.addons.install(url).await.map_err(ApiError::from)?;
    Ok(Json(addon))
}

async fn update_addon(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(patch): Json<AddonConfigUpdate>,
) -> ApiResult<Json<InstalledAddon>> {
    let addon = state.addons.update(&id, patch).await.map_err(ApiError::from)?;
    Ok(Json(addon))
}

async fn remove_addon(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let removed = state.addons.remove(&id).await.map_err(ApiError::from)?;
    Ok(Json(json!({ "removed": removed })))
}

async fn check_health(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<AddonHealth>> {
    let health = state.addons.check_health(&id).await.map_err(ApiError::from)?;
    Ok(Json(health))
}

async fn check_all_health(State(state): State<AppState>) -> ApiResult<Json<Vec<AddonHealth>>> {
    let health = state.addons.check_all_health().await.map_err(ApiError::from)?;
    Ok(Json(health))
}

const REGISTRY_CACHE_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RegistryQuery {
    refresh: Option<String>,
}

/// Reflect the current installed set onto cached registry entries so installs,
/// removals and enable/disable actions show up immediately.
fn apply_installed_flags(entries: &mut [RegistryAddon], installed: &[InstalledAddon]) {
    for entry in entries.iter_mut() {
        let matched = installed.iter().find(|a| {
            a.id == entry.id || a.manifest_url.eq_ignore_ascii_case(&entry.manifest_url)
        });
        entry.installed = matched.is_some();
        entry.installed_enabled = matched.map(|a| a.enabled);
    }
}

async fn registry(
    State(state): State<AppState>,
    Query(query): Query<RegistryQuery>,
) -> ApiResult<Json<Vec<RegistryAddon>>> {
    let force = matches!(query.refresh.as_deref(), Some("1") | Some("true"));
    let installed = state.addons.list();

    if !force {
        let cache = state.registry_cache.lock().await;
        if let Some((fetched_at, entries)) = cache.as_ref() {
            if fetched_at.elapsed() < REGISTRY_CACHE_TTL {
                let mut out = entries.clone();
                apply_installed_flags(&mut out, &installed);
                return Ok(Json(out));
            }
        }
    }

    let future = state.addons.client().registry(&installed);
    let entries = match tokio::time::timeout(Duration::from_secs(75), future).await {
        Ok(Ok(entries)) => entries,
        Ok(Err(err)) => return Err(ApiError(err)),
        Err(_) => {
            return Err(ApiError(LaflixError::Timeout(
                "the add-on registry took too long to respond".into(),
            )))
        }
    };
    {
        let mut cache = state.registry_cache.lock().await;
        *cache = Some((std::time::Instant::now(), entries.clone()));
    }
    Ok(Json(entries))
}
