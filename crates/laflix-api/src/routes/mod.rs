use axum::Router;

use crate::AppState;

pub mod addons;
pub mod catalog;
pub mod library;
pub mod player;
pub mod providers;
pub mod settings;
pub mod storage;
pub mod streams;
pub mod system;
pub mod webplayer;

/// All authenticated API routes (mounted under `/api`).
pub fn api_routes() -> Router<AppState> {
    Router::new()
        .merge(system::routes())
        .merge(catalog::routes())
        .merge(streams::routes())
        .merge(player::routes())
        .merge(webplayer::routes())
        .merge(library::routes())
        .merge(addons::routes())
        .merge(providers::routes())
        .merge(settings::routes())
        .merge(storage::routes())
}

/// Apply stored watchlist / favorite / progress flags to a list of cards in
/// one database round-trip.
pub(crate) async fn enrich_media_list(state: &AppState, items: &mut [laflix_core::MediaSummary]) {
    if items.is_empty() {
        return;
    }
    match state.db.enrichment_maps().await {
        Ok(maps) => {
            for item in items {
                laflix_database::Database::apply_enrichment(&maps, item);
            }
        }
        Err(err) => tracing::warn!(%err, "enrichment lookup failed"),
    }
}

pub(crate) async fn enrich_meta(state: &AppState, detail: &mut laflix_core::MetaDetail) {
    match state.db.enrichment_maps().await {
        Ok(maps) => {
            laflix_database::Database::apply_enrichment(&maps, &mut detail.media);
            for similar in &mut detail.similar {
                laflix_database::Database::apply_enrichment(&maps, similar);
            }
        }
        Err(err) => tracing::warn!(%err, "enrichment lookup failed"),
    }
}
