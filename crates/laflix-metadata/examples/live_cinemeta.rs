//! Live sanity check against the real Cinemeta add-on.
//!
//! Run with: `cargo run -p laflix-metadata --example live_cinemeta`
//!
//! Not part of `cargo test` (needs internet); it installs Cinemeta through the
//! same manager/client/engine path the app uses and prints what comes back.

use std::sync::Arc;
use std::time::Duration;

use laflix_addons::{AddonManager, MemoryAddonStore, StremioClient};
use laflix_core::{CatalogRef, DiscoverFilters};
use laflix_metadata::{MemoryCache, MetadataEngine};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = StremioClient::new(Duration::from_secs(20), false)?;
    let store = Arc::new(MemoryAddonStore::new());
    let manager = Arc::new(AddonManager::load(store, client).await?);

    let addon = manager
        .install("https://v3-cinemeta.strem.io/manifest.json")
        .await?;
    println!(
        "installed: id={} name={} version={} base={}",
        addon.id, addon.name, addon.version, addon.url
    );

    let engine = MetadataEngine::new(
        manager.clone(),
        Arc::new(MemoryCache::new()),
        300,
        Duration::from_secs(20),
    );

    let catalogs = engine.catalogs();
    println!("catalogs: {}", catalogs.len());
    for c in catalogs.iter().take(5) {
        println!(
            "  - [{}/{}] {} ({} extras)",
            c.media_type,
            c.id,
            c.name,
            c.extra_supported.len()
        );
    }

    let page = engine.catalog(&CatalogRef::new("movie", "top"), &[], 0).await?;
    println!(
        "catalog movie/top: {} items, has_more={}, name={}",
        page.items.len(),
        page.has_more,
        page.name
    );
    for item in page.items.iter().take(5) {
        println!(
            "  {} | {} | year={:?} | rating={:?} | {}",
            item.id,
            item.name,
            item.year,
            item.imdb_rating,
            item.poster.as_deref().unwrap_or("-")
        );
    }

    let search = engine
        .search("the matrix", &["movie".to_string()], &DiscoverFilters::default())
        .await?;
    println!(
        "search 'the matrix': {} results, {} sections, {} warnings",
        search.total,
        search.sections.len(),
        search.warnings.len()
    );
    for item in search.results.iter().take(4) {
        println!("  {} | {} | {:?}", item.id, item.name, item.year);
    }
    for w in &search.warnings {
        println!("  warning: {w}");
    }

    let detail = engine.meta("movie", "tt0133093").await?;
    println!(
        "meta movie/tt0133093: {} (year={:?}) rating={:?} runtime={:?} cast={} videos={} trailers={} sources={:?}",
        detail.media.name,
        detail.media.year,
        detail.media.imdb_rating,
        detail.media.runtime,
        detail.cast.len(),
        detail.videos.len(),
        detail.trailer_youtube_ids.len(),
        detail.sources
    );
    println!(
        "  poster={} background={}",
        detail.media.poster.as_deref().unwrap_or("-"),
        detail.media.background.as_deref().unwrap_or("-")
    );

    let series = engine.meta("series", "tt0944947").await?;
    println!(
        "meta series/tt0944947: {} videos={} first={:?} sources={:?}",
        series.media.name,
        series.videos.len(),
        series.videos.first().map(|v| (v.season, v.episode, v.title.clone())),
        series.sources
    );

    let year_catalog = engine
        .discover(
            &CatalogRef::new("movie", "year"),
            &DiscoverFilters {
                year: Some("2024".to_string()),
                ..Default::default()
            },
            0,
        )
        .await?;
    println!(
        "discover movie/year 2024: {} items, first={:?}",
        year_catalog.items.len(),
        year_catalog.items.first().map(|i| (i.id.clone(), i.name.clone(), i.year.clone()))
    );

    // Health check against the live manifest.
    let health = manager.check_health(&addon.id).await?;
    println!(
        "health: healthy={} status={:?} manifest_version={:?} update_available={} latency_ms={:?}",
        health.healthy, health.status, health.manifest_version, health.update_available, health.latency_ms
    );

    Ok(())
}
