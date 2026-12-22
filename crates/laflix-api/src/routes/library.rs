use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use laflix_core::{
    Collection, CollectionItemRequest, CreateCollectionRequest, LaflixError, LibraryResponse,
    MediaRefRequest, MediaType, MediaSummary, PlaybackProgress, ProgressUpdateRequest, Result,
    UpdateCollectionRequest, WatchHistoryEntry,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::routes::{enrich_media_list, enrich_meta};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/library", get(library_list))
        .route("/api/library/watched", post(mark_watched))
        .route("/api/watchlist", post(add_watchlist))
        .route("/api/watchlist/{media_type}/{id}", delete(remove_watchlist))
        .route("/api/favorites", post(add_favorite))
        .route("/api/favorites/{media_type}/{id}", delete(remove_favorite))
        .route("/api/progress", get(list_progress).put(put_progress))
        .route("/api/progress/{media_type}/{id}", get(get_progress).delete(delete_progress))
        .route("/api/history", get(list_history).post(add_history).delete(clear_history))
        .route("/api/history/{id}", delete(delete_history))
        .route("/api/collections", get(list_collections).post(create_collection))
        .route(
            "/api/collections/{id}",
            axum::routing::patch(update_collection).delete(delete_collection),
        )
        .route("/api/collections/{id}/items", post(add_collection_item))
        .route(
            "/api/collections/{id}/items/{media_type}/{media_id}",
            delete(remove_collection_item),
        )
}

fn validate_media_ref(item: &MediaRefRequest) -> Result<()> {
    validate_media_ids(&item.media_id, &item.media_type)?;
    if let Some(name) = &item.name {
        if name.chars().count() > 300 {
            return Err(LaflixError::Validation("title is too long".into()));
        }
    }
    Ok(())
}

fn validate_media_ids(media_id: &str, media_type: &str) -> Result<()> {
    let id = media_id.trim();
    if id.is_empty() || id.chars().count() > 200 {
        return Err(LaflixError::Validation("media id must be 1-200 characters".into()));
    }
    let t = media_type.trim();
    if t.is_empty() || t.chars().count() > 32 || !t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(LaflixError::Validation("invalid media type".into()));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LibraryQuery {
    #[serde(default = "default_tab")]
    tab: String,
    sort: Option<String>,
    q: Option<String>,
}

fn default_tab() -> String {
    "watchlist".into()
}

fn progress_to_summary(p: &PlaybackProgress) -> MediaSummary {
    laflix_database::progress_as_summary(p)
}

async fn library_list(
    State(state): State<AppState>,
    Query(query): Query<LibraryQuery>,
) -> ApiResult<Json<LibraryResponse>> {
    let tab = query.tab.trim();
    let mut items: Vec<MediaSummary> = match tab {
        "watchlist" => state.db.list_watchlist().await.map_err(ApiError::from)?,
        "favorites" => state.db.list_favorites().await.map_err(ApiError::from)?,
        "watching" => {
            let rows = state.db.list_progress_all(500).await.map_err(ApiError::from)?;
            rows.iter().filter(|p| !p.completed).map(progress_to_summary).collect()
        }
        "completed" => {
            let rows = state.db.list_completed(500).await.map_err(ApiError::from)?;
            rows.iter().map(progress_to_summary).collect()
        }
        "recentlyWatched" => {
            let history = state.db.list_history(200).await.map_err(ApiError::from)?;
            let mut seen = std::collections::HashSet::new();
            let mut out = Vec::new();
            for entry in &history {
                if seen.insert((entry.media_id.clone(), entry.media_type.clone())) {
                    let mut s = MediaSummary::new(&entry.media_id, MediaType::parse(&entry.media_type), &entry.title);
                    s.poster = entry.poster.clone();
                    s.watched = entry.completed;
                    out.push(s);
                }
            }
            out
        }
        "collections" => Vec::new(),
        other => {
            return Err(ApiError(LaflixError::InvalidInput(format!(
                "unknown library tab '{other}'"
            ))))
        }
    };

    // Enrichment gives accurate flags (e.g. a removed watchlist item leaves the
    // favorites tab correctly flagged as not-in-watchlist).
    enrich_media_list(&state, &mut items).await;

    if let Some(q) = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        let needle = q.to_lowercase();
        items.retain(|m| m.name.to_lowercase().contains(&needle));
    }
    match query.sort.as_deref() {
        Some("title") => items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        Some("year") => items.sort_by(|a, b| {
            b.year
                .as_deref()
                .unwrap_or("")
                .cmp(a.year.as_deref().unwrap_or(""))
        }),
        Some("rating") => items.sort_by(|a, b| {
            b.imdb_rating
                .unwrap_or(0.0)
                .partial_cmp(&a.imdb_rating.unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        _ => {}
    }
    let total = items.len();
    Ok(Json(LibraryResponse { items, total }))
}

async fn add_watchlist(
    State(state): State<AppState>,
    Json(body): Json<MediaRefRequest>,
) -> ApiResult<Json<Value>> {
    validate_media_ref(&body).map_err(ApiError::from)?;
    state.db.add_to_watchlist(&body).await.map_err(ApiError::from)?;
    Ok(Json(json!({ "added": true })))
}

async fn remove_watchlist(
    State(state): State<AppState>,
    Path((media_type, id)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let removed = state
        .db
        .remove_from_watchlist(&id, &media_type)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(json!({ "removed": removed })))
}

async fn add_favorite(
    State(state): State<AppState>,
    Json(body): Json<MediaRefRequest>,
) -> ApiResult<Json<Value>> {
    validate_media_ref(&body).map_err(ApiError::from)?;
    state.db.add_to_favorites(&body).await.map_err(ApiError::from)?;
    Ok(Json(json!({ "added": true })))
}

async fn remove_favorite(
    State(state): State<AppState>,
    Path((media_type, id)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let removed = state
        .db
        .remove_from_favorites(&id, &media_type)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(json!({ "removed": removed })))
}

async fn mark_watched(
    State(state): State<AppState>,
    Json(body): Json<MediaRefRequest>,
) -> ApiResult<Json<Value>> {
    validate_media_ref(&body).map_err(ApiError::from)?;
    let existing = state
        .db
        .get_progress(&body.media_id, &body.media_type)
        .await
        .map_err(ApiError::from)?;
    let req = ProgressUpdateRequest {
        media_id: body.media_id.clone(),
        media_type: body.media_type.clone(),
        title: body.name.clone().or_else(|| existing.as_ref().map(|p| p.title.clone())),
        poster: body.poster.clone().or_else(|| existing.as_ref().and_then(|p| p.poster.clone())),
        year: body.year.clone().or_else(|| existing.as_ref().and_then(|p| p.year.clone())),
        addon_id: body.addon_id.clone().or_else(|| existing.as_ref().and_then(|p| p.addon_id.clone())),
        episode_id: existing.as_ref().and_then(|p| p.episode_id.clone()),
        season: existing.as_ref().and_then(|p| p.season),
        episode: existing.as_ref().and_then(|p| p.episode),
        episode_title: existing.as_ref().and_then(|p| p.episode_title.clone()),
        position_seconds: existing
            .as_ref()
            .map(|p| {
                if p.duration_seconds > 0.0 {
                    p.duration_seconds
                } else {
                    p.position_seconds.max(1.0)
                }
            })
            .unwrap_or(1.0),
        duration_seconds: existing.as_ref().map(|p| p.duration_seconds).unwrap_or(0.0),
        completed: Some(true),
    };
    state.db.upsert_progress(&req).await.map_err(ApiError::from)?;
    Ok(Json(json!({ "watched": true })))
}

async fn list_progress(State(state): State<AppState>) -> ApiResult<Json<Vec<PlaybackProgress>>> {
    Ok(Json(state.db.list_continue_watching(50).await.map_err(ApiError::from)?))
}

async fn get_progress(
    State(state): State<AppState>,
    Path((media_type, id)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let progress = state.db.get_progress(&id, &media_type).await.map_err(ApiError::from)?;
    Ok(Json(json!({ "progress": progress })))
}

async fn put_progress(
    State(state): State<AppState>,
    Json(mut body): Json<ProgressUpdateRequest>,
) -> ApiResult<Json<PlaybackProgress>> {
    validate_media_ids(&body.media_id, &body.media_type).map_err(ApiError::from)?;
    if !body.position_seconds.is_finite() || body.position_seconds < 0.0 {
        return Err(ApiError(LaflixError::InvalidInput(
            "positionSeconds must be a finite non-negative number".into(),
        )));
    }
    if !body.duration_seconds.is_finite() || body.duration_seconds < 0.0 {
        return Err(ApiError(LaflixError::InvalidInput(
            "durationSeconds must be a finite non-negative number".into(),
        )));
    }
    if body.completed.is_none() {
        let threshold = state
            .db
            .get_settings()
            .await
            .map(|s| s.playback.completed_threshold)
            .unwrap_or(92);
        if body.duration_seconds > 0.0 {
            let pct = body.position_seconds / body.duration_seconds * 100.0;
            body.completed = Some(pct >= threshold as f64);
        }
    }
    let saved = state.db.upsert_progress(&body).await.map_err(ApiError::from)?;
    Ok(Json(saved))
}

async fn delete_progress(
    State(state): State<AppState>,
    Path((media_type, id)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let removed = state.db.delete_progress(&id, &media_type).await.map_err(ApiError::from)?;
    Ok(Json(json!({ "removed": removed })))
}

#[derive(Debug, Deserialize)]
struct HistoryQuery {
    limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryAddRequest {
    media_id: String,
    #[serde(rename = "type")]
    media_type: String,
    title: String,
    #[serde(default)]
    poster: Option<String>,
    #[serde(default)]
    episode_id: Option<String>,
    #[serde(default)]
    season: Option<u32>,
    #[serde(default)]
    episode: Option<u32>,
    #[serde(default)]
    episode_title: Option<String>,
    #[serde(default)]
    duration_seconds: Option<f64>,
    #[serde(default)]
    completed: bool,
}

async fn add_history(State(state): State<AppState>, Json(body): Json<HistoryAddRequest>) -> ApiResult<Json<Value>> {
    validate_media_ids(&body.media_id, &body.media_type).map_err(ApiError::from)?;
    let title: String = body.title.trim().chars().take(300).collect();
    if title.is_empty() {
        return Err(ApiError(LaflixError::Validation("history title is required".into())));
    }
    if let Some(d) = body.duration_seconds {
        if !d.is_finite() || d < 0.0 {
            return Err(ApiError(LaflixError::InvalidInput(
                "durationSeconds must be a finite non-negative number".into(),
            )));
        }
    }
    let id = state
        .db
        .add_history(&laflix_database::HistoryInput {
            media_id: body.media_id,
            media_type: body.media_type,
            title,
            poster: body.poster,
            episode_id: body.episode_id,
            season: body.season,
            episode: body.episode,
            episode_title: body.episode_title,
            duration_seconds: body.duration_seconds,
            completed: body.completed,
        })
        .await
        .map_err(ApiError::from)?;
    Ok(Json(json!({ "added": true, "id": id })))
}

async fn list_history(
    State(state): State<AppState>,
    Query(query): Query<HistoryQuery>,
) -> ApiResult<Json<Vec<WatchHistoryEntry>>> {
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    Ok(Json(state.db.list_history(limit).await.map_err(ApiError::from)?))
}

async fn clear_history(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let cleared = state.db.clear_history().await.map_err(ApiError::from)?;
    Ok(Json(json!({ "cleared": cleared })))
}

async fn delete_history(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let removed = state.db.remove_history_entry(id).await.map_err(ApiError::from)?;
    Ok(Json(json!({ "removed": removed })))
}

// ---------------------------------------------------------------- collections

async fn list_collections(State(state): State<AppState>) -> ApiResult<Json<Vec<Collection>>> {
    Ok(Json(state.db.list_collections().await.map_err(ApiError::from)?))
}

async fn create_collection(
    State(state): State<AppState>,
    Json(body): Json<CreateCollectionRequest>,
) -> ApiResult<Json<Collection>> {
    let col = state.db.create_collection(&body).await.map_err(ApiError::from)?;
    Ok(Json(col))
}

async fn update_collection(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateCollectionRequest>,
) -> ApiResult<Json<Collection>> {
    let col = state.db.update_collection(&id, &body).await.map_err(ApiError::from)?;
    Ok(Json(col))
}

async fn delete_collection(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let deleted = state.db.delete_collection(&id).await.map_err(ApiError::from)?;
    Ok(Json(json!({ "deleted": deleted })))
}

async fn add_collection_item(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<CollectionItemRequest>,
) -> ApiResult<Json<Collection>> {
    validate_media_ids(&body.media_id, &body.media_type).map_err(ApiError::from)?;
    state.db.add_to_collection(&id, &body).await.map_err(ApiError::from)?;
    let col = state
        .db
        .get_collection(&id)
        .await
        .map_err(ApiError::from)?
        .ok_or_else(|| ApiError(LaflixError::NotFound(format!("collection {id}"))))?;
    let mut col = col;
    enrich_media_list(&state, &mut col.items).await;
    Ok(Json(col))
}

async fn remove_collection_item(
    State(state): State<AppState>,
    Path((id, media_type, media_id)): Path<(String, String, String)>,
) -> ApiResult<Json<Collection>> {
    state
        .db
        .remove_from_collection(&id, &media_id, &media_type)
        .await
        .map_err(ApiError::from)?;
    let mut col = state
        .db
        .get_collection(&id)
        .await
        .map_err(ApiError::from)?
        .ok_or_else(|| ApiError(LaflixError::NotFound(format!("collection {id}"))))?;
    enrich_media_list(&state, &mut col.items).await;
    Ok(Json(col))
}

#[allow(dead_code)]
async fn _unused(state: &AppState, detail: &mut laflix_core::MetaDetail) {
    enrich_meta(state, detail).await;
}
