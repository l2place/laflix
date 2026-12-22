use std::collections::{HashMap, HashSet};

use axum::extract::{Path, Query, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use laflix_core::{
    CatalogDef, CatalogPage, CatalogRef, DiscoverFilters, HomeConfig, MediaSummary, MetaDetail,
    SearchHistoryEntry, SearchResponse, SectionLayout,
};
use serde::{Deserialize, Serialize};

use crate::error::{ApiError, ApiResult};
use crate::routes::{enrich_media_list, enrich_meta};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/catalogs", get(list_catalogs))
        .route("/api/catalog/{media_type}/{catalog_id}", get(catalog_page))
        .route("/api/discover", get(discover))
        .route("/api/meta/{media_type}/{id}", get(meta_detail))
        .route("/api/home", get(home))
        .route("/api/home/config", get(get_home_config).put(put_home_config))
        .route("/api/search", get(search))
        .route("/api/search/suggestions", get(search_suggestions))
        .route("/api/search/history", get(search_history).delete(clear_search_history))
        .route("/api/search/history/{query}", delete(delete_search_history))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogListQuery {
    #[serde(rename = "type")]
    media_type: Option<String>,
}

async fn list_catalogs(
    State(state): State<AppState>,
    Query(query): Query<CatalogListQuery>,
) -> ApiResult<Json<Vec<CatalogDef>>> {
    let catalogs = match query.media_type.as_deref() {
        Some(t) if !t.trim().is_empty() => state.metadata.catalogs_for(t.trim()),
        _ => state.metadata.catalogs(),
    };
    Ok(Json(catalogs))
}

async fn catalog_page(
    State(state): State<AppState>,
    Path((media_type, catalog_id)): Path<(String, String)>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<CatalogPage>> {
    let addon_id = raw.get("addonId").cloned().filter(|v| !v.trim().is_empty());
    let skip: u32 = raw
        .get("skip")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0)
        .min(100_000);
    let extra: Vec<(String, String)> = raw
        .iter()
        .filter(|(k, v)| k.as_str() != "addonId" && k.as_str() != "skip" && !v.trim().is_empty())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let reference = CatalogRef {
        addon_id,
        media_type,
        id: catalog_id,
    };
    let mut page = state
        .metadata
        .catalog(&reference, &extra, skip)
        .await
        .map_err(ApiError::from)?;
    enrich_media_list(&state, &mut page.items).await;
    Ok(Json(page))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiscoverQuery {
    #[serde(rename = "type")]
    media_type: String,
    catalog_id: Option<String>,
    addon_id: Option<String>,
    skip: Option<u32>,
    genres: Option<String>,
    year: Option<String>,
    min_rating: Option<f32>,
    #[allow(dead_code)]
    query: Option<String>,
}

fn split_csv(value: &Option<String>) -> Vec<String> {
    value
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

async fn discover(
    State(state): State<AppState>,
    Query(q): Query<DiscoverQuery>,
) -> ApiResult<Json<CatalogPage>> {
    if q.media_type.trim().is_empty() {
        return Err(ApiError(laflix_core::LaflixError::InvalidInput("type is required".into())));
    }
    let mut genres = split_csv(&q.genres);
    // Anime is not a native Stremio type on most metadata add-ons; map it to
    // series catalogs with an Animation genre filter.
    let effective_type = if q.media_type.eq_ignore_ascii_case("anime") {
        if !genres.iter().any(|g| g.eq_ignore_ascii_case("animation") || g.eq_ignore_ascii_case("anime")) {
            genres.push("Animation".into());
        }
        "series".to_string()
    } else {
        q.media_type.trim().to_string()
    };
    let filters = DiscoverFilters {
        genres,
        year: q.year.filter(|y| !y.trim().is_empty()),
        min_rating: q.min_rating,
        language: None,
    };
    let reference = CatalogRef {
        addon_id: q.addon_id.filter(|v| !v.trim().is_empty()),
        media_type: effective_type,
        id: q.catalog_id.unwrap_or_else(|| "top".to_string()),
    };
    let mut page = state
        .metadata
        .discover(&reference, &filters, q.skip.unwrap_or(0).min(100_000))
        .await
        .map_err(ApiError::from)?;
    enrich_media_list(&state, &mut page.items).await;
    Ok(Json(page))
}

async fn meta_detail(
    State(state): State<AppState>,
    Path((media_type, id)): Path<(String, String)>,
) -> ApiResult<Json<MetaDetail>> {
    let mut detail = state.metadata.meta(&media_type, &id).await.map_err(ApiError::from)?;
    enrich_meta(&state, &mut detail).await;
    Ok(Json(detail))
}

// --------------------------------------------------------------------- home

fn parse_layout(raw: &str) -> SectionLayout {
    match raw {
        "wide" => SectionLayout::Wide,
        "continue" => SectionLayout::Continue,
        _ => SectionLayout::Poster,
    }
}

fn history_to_summary(entry: &laflix_core::WatchHistoryEntry) -> MediaSummary {
    let mut s = MediaSummary::new(&entry.media_id, laflix_core::MediaType::parse(&entry.media_type), &entry.title);
    s.poster = entry.poster.clone();
    s.watched = entry.completed;
    s
}

async fn home(State(state): State<AppState>) -> ApiResult<Json<laflix_core::HomeResponse>> {
    let config = state.db.get_home_config().await.map_err(ApiError::from)?;
    let mut warnings: Vec<String> = Vec::new();
    let maps = state.db.enrichment_maps().await.map_err(ApiError::from)?;

    // ---- hero: first few titles from each configured hero catalog ----------
    let mut hero_refs = config.hero.clone();
    if hero_refs.is_empty() {
        if let Some(first) = state.metadata.catalogs().into_iter().next() {
            hero_refs.push(CatalogRef {
                addon_id: Some(first.addon_id),
                media_type: first.media_type,
                id: first.id,
            });
        }
    }
    let maps = std::sync::Arc::new(maps);
    let hero_futures = hero_refs.iter().map(|r| {
        let metadata = state.metadata.clone();
        let reference = r.clone();
        async move {
            let outcome = metadata.catalog(&reference, &[], 0).await;
            (reference, outcome)
        }
    });
    let mut hero: Vec<MediaSummary> = Vec::new();
    let mut hero_ids: HashSet<String> = HashSet::new();
    for (reference, outcome) in futures::future::join_all(hero_futures).await {
        match outcome {
            Ok(page) => {
                // Prefer titles with backdrop art for the hero.
                let mut candidates: Vec<MediaSummary> = page
                    .items
                    .into_iter()
                    .filter(|m| m.background.is_some() || m.poster.is_some())
                    .collect();
                candidates.sort_by_key(|m| if m.background.is_some() { 0 } else { 1 });
                for item in candidates.into_iter().take(4) {
                    let key = format!("{}:{}", item.media_type.as_str(), item.id);
                    if hero_ids.insert(key) {
                        hero.push(item);
                    }
                    if hero.len() >= 6 {
                        break;
                    }
                }
            }
            Err(err) => warnings.push(format!(
                "Hero catalog {}/{}: {}",
                reference.media_type, reference.id, err
            )),
        }
    }
    hero.truncate(6);
    for item in &mut hero {
        laflix_database::Database::apply_enrichment(&maps, item);
    }

    // ---- rows ---------------------------------------------------------------
    enum RowOutcome {
        Done(Option<laflix_core::CatalogSection>),
        Warn(String),
    }

    let row_futures = config.rows.iter().filter(|r| r.enabled).map(|row| {
        let db = state.db.clone();
        let metadata = state.metadata.clone();
        let row = row.clone();
        let maps = std::sync::Arc::clone(&maps);
        async move {
            let layout = parse_layout(&row.layout);
            match &row.source {
                laflix_core::HomeRowSource::ContinueWatching => {
                    let progress = match db.list_continue_watching(20).await {
                        Ok(p) => p,
                        Err(err) => return RowOutcome::Warn(format!("{}: {err}", row.title)),
                    };
                    let items: Vec<MediaSummary> = progress
                        .iter()
                        .map(|p| {
                            let mut s = laflix_database::progress_as_summary(p);
                            laflix_database::Database::apply_enrichment(&maps, &mut s);
                            s
                        })
                        .collect();
                    if items.is_empty() {
                        RowOutcome::Done(None)
                    } else {
                        RowOutcome::Done(Some(laflix_core::CatalogSection {
                            id: "continue".into(),
                            title: row.title.clone(),
                            layout: SectionLayout::Continue,
                            items,
                            catalog: None,
                            total: None,
                        }))
                    }
                }
                laflix_core::HomeRowSource::Watchlist => {
                    let mut items = db.list_watchlist().await.unwrap_or_default();
                    items.truncate(20);
                    if items.is_empty() {
                        RowOutcome::Done(None)
                    } else {
                        RowOutcome::Done(Some(laflix_core::CatalogSection {
                            id: row.key.clone(),
                            title: row.title.clone(),
                            layout,
                            items,
                            catalog: None,
                            total: None,
                        }))
                    }
                }
                laflix_core::HomeRowSource::RecentlyWatched => {
                    let history = db.list_history(40).await.unwrap_or_default();
                    let mut seen: HashSet<(String, String)> = HashSet::new();
                    let mut items: Vec<MediaSummary> = Vec::new();
                    for entry in &history {
                        if seen.insert((entry.media_id.clone(), entry.media_type.clone())) {
                            let mut s = history_to_summary(entry);
                            laflix_database::Database::apply_enrichment(&maps, &mut s);
                            items.push(s);
                        }
                        if items.len() >= 20 {
                            break;
                        }
                    }
                    if items.is_empty() {
                        RowOutcome::Done(None)
                    } else {
                        RowOutcome::Done(Some(laflix_core::CatalogSection {
                            id: row.key.clone(),
                            title: row.title.clone(),
                            layout,
                            items,
                            catalog: None,
                            total: None,
                        }))
                    }
                }
                laflix_core::HomeRowSource::Catalog(reference) => {
                    match metadata.catalog(reference, &[], 0).await {
                        Ok(mut page) => {
                            let mut items = std::mem::take(&mut page.items);
                            for item in &mut items {
                                laflix_database::Database::apply_enrichment(&maps, item);
                            }
                            // Home rows show slideshows, not endless grids: cap the
                            // payload so the webview keeps hundreds of cards out of
                            // the DOM and scrolling stays smooth.
                            items.truncate(24);
                            if items.is_empty() {
                                RowOutcome::Done(None)
                            } else {
                                let section = laflix_core::CatalogSection {
                                    id: row.key.clone(),
                                    title: row.title.clone(),
                                    layout,
                                    items,
                                    catalog: Some(laflix_core::CatalogRefDto {
                                        addon_id: page.addon_id,
                                        media_type: page.media_type.as_str().to_string(),
                                        id: page.catalog_id,
                                        name: page.name,
                                        genre: None,
                                    }),
                                    total: None,
                                };
                                RowOutcome::Done(Some(section))
                            }
                        }
                        Err(err) => RowOutcome::Warn(format!("{}: {err}", row.title)),
                    }
                }
                laflix_core::HomeRowSource::Genre {
                    addon_id,
                    media_type,
                    catalog_id,
                    genre,
                } => {
                    let reference = CatalogRef {
                        addon_id: addon_id.clone(),
                        media_type: media_type.clone(),
                        id: catalog_id.clone(),
                    };
                    let extra = vec![("genre".to_string(), genre.clone())];
                    match metadata.catalog(&reference, &extra, 0).await {
                        Ok(mut page) => {
                            let mut items = std::mem::take(&mut page.items);
                            for item in &mut items {
                                laflix_database::Database::apply_enrichment(&maps, item);
                            }
                            items.truncate(24);
                            if items.is_empty() {
                                RowOutcome::Done(None)
                            } else {
                                let section = laflix_core::CatalogSection {
                                    id: row.key.clone(),
                                    title: row.title.clone(),
                                    layout,
                                    items,
                                    catalog: Some(laflix_core::CatalogRefDto {
                                        addon_id: page.addon_id,
                                        media_type: page.media_type.as_str().to_string(),
                                        id: page.catalog_id,
                                        name: page.name,
                                        genre: Some(genre.clone()),
                                    }),
                                    total: None,
                                };
                                RowOutcome::Done(Some(section))
                            }
                        }
                        Err(err) => RowOutcome::Warn(format!("{}: {err}", row.title)),
                    }
                }
            }
        }
    });

    let outcomes = futures::future::join_all(row_futures).await;
    let mut sections = Vec::new();
    for outcome in outcomes {
        match outcome {
            RowOutcome::Done(Some(section)) => sections.push(section),
            RowOutcome::Done(None) => {}
            RowOutcome::Warn(w) => warnings.push(w),
        }
    }

    Ok(Json(laflix_core::HomeResponse {
        hero,
        sections,
        status: state.system_status(),
        warnings,
    }))
}

async fn get_home_config(State(state): State<AppState>) -> ApiResult<Json<HomeConfig>> {
    Ok(Json(state.db.get_home_config().await.map_err(ApiError::from)?))
}

async fn put_home_config(
    State(state): State<AppState>,
    Json(config): Json<HomeConfig>,
) -> ApiResult<Json<HomeConfig>> {
    if config.rows.len() > 40 {
        return Err(ApiError(laflix_core::LaflixError::Validation(
            "home config supports at most 40 rows".into(),
        )));
    }
    if config.hero.len() > 12 {
        return Err(ApiError(laflix_core::LaflixError::Validation(
            "home config supports at most 12 hero catalogs".into(),
        )));
    }
    for row in &config.rows {
        if row.key.trim().is_empty() || row.title.trim().is_empty() {
            return Err(ApiError(laflix_core::LaflixError::Validation(
                "every row needs a key and a title".into(),
            )));
        }
        if !matches!(row.layout.as_str(), "poster" | "wide" | "continue") {
            return Err(ApiError(laflix_core::LaflixError::Validation(format!(
                "row '{}' has unknown layout '{}'",
                row.key, row.layout
            ))));
        }
    }
    state.db.save_home_config(&config).await.map_err(ApiError::from)?;
    Ok(Json(config))
}

// ------------------------------------------------------------------- search

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchQuery {
    q: String,
    types: Option<String>,
    genres: Option<String>,
    year: Option<String>,
    min_rating: Option<f32>,
}

fn search_suggestions_from(state: &AppState, q: &str, history: &[SearchHistoryEntry]) -> Vec<String> {
    let needle = q.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for entry in history {
        if entry.query.to_lowercase().contains(&needle) && seen.insert(entry.query.to_lowercase()) {
            out.push(entry.query.clone());
        }
        if out.len() >= 6 {
            break;
        }
    }
    // Catalog genres that match the prefix give honest, useful completions.
    let mut genres: Vec<String> = Vec::new();
    for catalog in state.metadata.catalogs() {
        for genre in catalog.genres {
            if genre.to_lowercase().starts_with(&needle) && seen.insert(genre.to_lowercase()) {
                genres.push(genre);
            }
        }
    }
    genres.sort();
    for genre in genres.into_iter().take(4) {
        if out.len() >= 8 {
            break;
        }
        out.push(genre);
    }
    out
}

async fn search(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<SearchResponse>> {
    let q = query.q.trim().to_string();
    if q.is_empty() {
        return Ok(Json(SearchResponse {
            query: String::new(),
            results: Vec::new(),
            sections: Vec::new(),
            suggestions: Vec::new(),
            total: 0,
            warnings: Vec::new(),
        }));
    }
    if q.chars().count() > 200 {
        return Err(ApiError(laflix_core::LaflixError::Validation(
            "search query is too long (max 200 characters)".into(),
        )));
    }

    let requested_types = split_csv(&query.types);
    let mut genres = split_csv(&query.genres);
    let mut types: Vec<String> = Vec::new();
    for t in &requested_types {
        match t.to_ascii_lowercase().as_str() {
            "anime" => {
                if !types.iter().any(|x| x == "series") {
                    types.push("series".to_string());
                }
                if !genres.iter().any(|g| g.eq_ignore_ascii_case("animation") || g.eq_ignore_ascii_case("anime")) {
                    genres.push("Animation".into());
                }
            }
            "movie" => types.push("movie".into()),
            "series" => types.push("series".into()),
            "channel" => types.push("channel".into()),
            "tv" => types.push("tv".into()),
            "other" => types.push("other".into()),
            _ => {}
        }
    }
    types.sort();
    types.dedup();

    let filters = DiscoverFilters {
        genres,
        year: query.year.filter(|y| !y.trim().is_empty()),
        min_rating: query.min_rating,
        language: None,
    };

    let mut response = state
        .metadata
        .search(&q, &types, &filters)
        .await
        .map_err(ApiError::from)?;
    enrich_media_list(&state, &mut response.results).await;
    for section in &mut response.sections {
        enrich_media_list(&state, &mut section.items).await;
    }

    let history = state.db.list_search_history(50).await.unwrap_or_default();
    response.suggestions = search_suggestions_from(&state, &q, &history);
    response.query = q.clone();

    let save_history = state
        .db
        .get_settings()
        .await
        .map(|s| s.privacy.save_search_history)
        .unwrap_or(true);
    if save_history {
        if let Err(err) = state.db.add_search_history(&q).await {
            tracing::debug!(%err, "could not record search history");
        }
    }
    Ok(Json(response))
}

#[derive(Debug, Deserialize)]
struct SuggestionsQuery {
    q: Option<String>,
}

#[derive(Debug, Serialize)]
struct SuggestionsResponse {
    suggestions: Vec<String>,
}

async fn search_suggestions(
    State(state): State<AppState>,
    Query(query): Query<SuggestionsQuery>,
) -> ApiResult<Json<SuggestionsResponse>> {
    let q = query.q.unwrap_or_default();
    let history = state.db.list_search_history(50).await.unwrap_or_default();
    Ok(Json(SuggestionsResponse {
        suggestions: search_suggestions_from(&state, &q, &history),
    }))
}

async fn search_history(State(state): State<AppState>) -> ApiResult<Json<Vec<SearchHistoryEntry>>> {
    Ok(Json(state.db.list_search_history(50).await.map_err(ApiError::from)?))
}

async fn clear_search_history(State(state): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let cleared = state.db.clear_search_history().await.map_err(ApiError::from)?;
    Ok(Json(serde_json::json!({ "cleared": cleared })))
}

async fn delete_search_history(
    State(state): State<AppState>,
    Path(query): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let removed = state.db.delete_search_history(&query).await.map_err(ApiError::from)?;
    Ok(Json(serde_json::json!({ "removed": removed })))
}

// Ensure unused helper types (e.g. test-only re-exports) do not warn.
#[allow(dead_code)]
fn _keep(_: Option<SectionLayout>) {}
