use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use chrono::Utc;
use laflix_core::{LaflixError, ProviderRecord, ProviderUpsert, Result};
use laflix_providers::build_provider;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::secrets::{decrypt_provider, encrypt_provider};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/providers", get(list_providers).post(create_provider))
        .route("/api/providers/{id}", put(update_provider).delete(delete_provider))
}

async fn list_providers(State(state): State<AppState>) -> ApiResult<Json<Vec<ProviderRecord>>> {
    let records = state.db.list_providers().await.map_err(ApiError::from)?;
    // Stored configs have sealed header values; responses always carry the
    // usable (decrypted) config for the authenticated local UI.
    let out = records
        .iter()
        .map(|record| decrypt_provider(&state.secret_key, record))
        .collect();
    Ok(Json(out))
}

fn validate_upsert(body: &ProviderUpsert) -> Result<()> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(LaflixError::Validation("provider name is required".into()));
    }
    if name.chars().count() > 80 {
        return Err(LaflixError::Validation(
            "provider name is too long (max 80 characters)".into(),
        ));
    }
    if !(-100..=100).contains(&body.priority) {
        return Err(LaflixError::Validation(
            "priority must be between -100 and 100".into(),
        ));
    }
    if !body.config.is_object() {
        return Err(LaflixError::Validation(
            "provider config must be a JSON object".into(),
        ));
    }
    Ok(())
}

fn validate_with_engine(record: &ProviderRecord) -> Result<()> {
    // Building the provider runs the same config validation the resolver uses.
    let _ = build_provider(record)?;
    Ok(())
}

async fn create_provider(
    State(state): State<AppState>,
    Json(body): Json<ProviderUpsert>,
) -> ApiResult<Json<ProviderRecord>> {
    validate_upsert(&body).map_err(ApiError::from)?;
    let record = ProviderRecord {
        id: format!("prov_{}", uuid::Uuid::new_v4().simple()),
        kind: body.kind,
        name: body.name.trim().to_string(),
        config: body.config,
        enabled: body.enabled,
        priority: body.priority,
        created_at: Utc::now(),
    };
    validate_with_engine(&record).map_err(ApiError::from)?;

    // Seal credential values before they touch SQLite; keep the plaintext
    // record only in this response.
    let stored = encrypt_provider(&state.secret_key, &record).map_err(ApiError::from)?;
    let created = state
        .db
        .create_provider(&stored)
        .await
        .map_err(ApiError::from)?;
    let _ = created;
    Ok(Json(record))
}

async fn update_provider(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ProviderUpsert>,
) -> ApiResult<Json<ProviderRecord>> {
    validate_upsert(&body).map_err(ApiError::from)?;
    let existing = state
        .db
        .get_provider(&id)
        .await
        .map_err(ApiError::from)?
        .ok_or_else(|| ApiError(LaflixError::NotFound(format!("provider {id}"))))?;
    let record = ProviderRecord {
        id: existing.id,
        kind: body.kind,
        name: body.name.trim().to_string(),
        config: body.config,
        enabled: body.enabled,
        priority: body.priority,
        created_at: existing.created_at,
    };
    validate_with_engine(&record).map_err(ApiError::from)?;

    let stored = encrypt_provider(&state.secret_key, &record).map_err(ApiError::from)?;
    state
        .db
        .upsert_provider(&stored)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(record))
}

async fn delete_provider(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let removed = state.db.delete_provider(&id).await.map_err(ApiError::from)?;
    Ok(Json(json!({ "removed": removed })))
}
