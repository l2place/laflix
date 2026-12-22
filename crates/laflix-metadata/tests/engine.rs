//! Integration tests for laflix-metadata against local axum mock Stremio add-ons.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::extract::State;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Router;
use laflix_addons::{AddonConfigUpdate, AddonManager, AddonPermissions, MemoryAddonStore, StremioClient};
use laflix_core::{
    AddonPermissions as CorePermissions, CatalogRef, DiscoverFilters, LaflixError, MediaType,
    SectionLayout,
};
use laflix_metadata::{MemoryCache, MetadataCache, MetadataEngine, NoopCache};
use serde_json::{json, Value};

// ---------------------------------------------------------------------------
// Mock server
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Route {
    status: u16,
    body: String,
    delay_ms: u64,
}

#[derive(Default)]
struct MockState {
    routes: Mutex<HashMap<String, Route>>,
    hits: Mutex<HashMap<String, usize>>,
}

impl MockState {
    fn route(&self, path: &str, body: impl Into<String>) {
        self.routes.lock().unwrap().insert(
            path.to_string(),
            Route {
                status: 200,
                body: body.into(),
                delay_ms: 0,
            },
        );
    }

    fn status(&self, path: &str, status: u16, body: impl Into<String>) {
        self.routes.lock().unwrap().insert(
            path.to_string(),
            Route {
                status,
                body: body.into(),
                delay_ms: 0,
            },
        );
    }

    fn delayed(&self, path: &str, delay_ms: u64, body: impl Into<String>) {
        self.routes.lock().unwrap().insert(
            path.to_string(),
            Route {
                status: 200,
                body: body.into(),
                delay_ms,
            },
        );
    }

    fn hits(&self, path: &str) -> usize {
        self.hits.lock().unwrap().get(path).copied().unwrap_or(0)
    }

    fn total_hits(&self) -> usize {
        self.hits.lock().unwrap().values().sum()
    }

    fn reset_hits(&self) {
        self.hits.lock().unwrap().clear();
    }
}

async fn handle_mock(State(state): State<Arc<MockState>>, uri: Uri) -> Response {
    let path = uri.path().to_string();
    let route = state.routes.lock().unwrap().get(&path).cloned();
    *state.hits.lock().unwrap().entry(path).or_insert(0) += 1;
    let Some(route) = route else {
        return (
            StatusCode::NOT_FOUND,
            [("content-type", "application/json")],
            r#"{"error":"mock route not found"}"#,
        )
            .into_response();
    };
    if route.delay_ms > 0 {
        tokio::time::sleep(Duration::from_millis(route.delay_ms)).await;
    }
    let status = StatusCode::from_u16(route.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, [("content-type", "application/json")], route.body).into_response()
}

async fn spawn_mock() -> (String, Arc<MockState>) {
    let state = Arc::new(MockState::default());
    let app = Router::new()
        .fallback(handle_mock)
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://127.0.0.1:{}", addr.port()), state)
}

fn addons_client(timeout_ms: u64) -> StremioClient {
    StremioClient::new(Duration::from_millis(timeout_ms), true).unwrap()
}

// ---------------------------------------------------------------------------
// Fixtures: Alpha, Beta (healthy), Gamma (always 500)
// ---------------------------------------------------------------------------

fn alpha_manifest() -> String {
    json!({
        "id": "org.test.alpha",
        "version": "1.0.0",
        "name": "Alpha Mock",
        "description": "Alpha add-on",
        "resources": ["catalog", {"name": "meta", "types": ["movie", "series"], "idPrefixes": ["tt"]}],
        "types": ["movie", "series"],
        "idPrefixes": ["tt"],
        "catalogs": [
            {
                "type": "movie", "id": "top", "name": "Popular",
                "genres": ["Action", "Drama", "Sci-Fi"],
                "extra": [
                    {"name": "genre", "options": ["Action", "Drama", "Sci-Fi"]},
                    {"name": "search"},
                    {"name": "skip"}
                ]
            },
            {
                "type": "series", "id": "top", "name": "Popular Series",
                "extra": [
                    {"name": "genre", "options": ["Action", "Drama"]},
                    {"name": "search"},
                    {"name": "skip"}
                ]
            },
            {
                "type": "movie", "id": "year", "name": "New by Year",
                "genres": ["2024", "2023", "2022"],
                "extra": [
                    {"name": "genre", "options": ["2024", "2023", "2022"]},
                    {"name": "skip"}
                ]
            }
        ]
    })
    .to_string()
}

fn beta_manifest() -> String {
    json!({
        "id": "org.test.beta",
        "version": "2.0.0",
        "name": "Beta Mock",
        "resources": ["catalog", {"name": "meta", "types": ["movie", "series"], "idPrefixes": ["tt"]}],
        "types": ["movie", "series"],
        "idPrefixes": ["tt"],
        "catalogs": [
            {
                "type": "movie", "id": "top", "name": "Popular",
                "extra": [{"name": "search"}, {"name": "skip"}]
            },
            {
                "type": "series", "id": "beta-series", "name": "Beta Series",
                "extra": [{"name": "search"}]
            }
        ]
    })
    .to_string()
}

fn gamma_manifest() -> String {
    json!({
        "id": "org.test.gamma",
        "version": "1.0.0",
        "name": "Gamma Broken",
        "resources": ["catalog", {"name": "meta", "types": ["movie", "series"], "idPrefixes": ["tt"]}],
        "types": ["movie", "series"],
        "idPrefixes": ["tt"],
        "catalogs": [
            {
                "type": "movie", "id": "top", "name": "Popular",
                "extra": [{"name": "search"}, {"name": "genre"}, {"name": "skip"}]
            }
        ]
    })
    .to_string()
}

fn setup_routes(state: &MockState) {
    // ---- manifests ----
    state.route("/alpha/manifest.json", alpha_manifest());
    state.route("/beta/manifest.json", beta_manifest());
    state.route("/gamma/manifest.json", gamma_manifest());

    // ---- Alpha catalogs ----
    state.route(
        "/alpha/catalog/movie/top.json",
        json!({
            "metas": [
                {
                    "id": "tt0133093", "type": "movie", "name": "The Matrix",
                    "poster": "https://images.metahub.space/poster/small/tt0133093/img",
                    "background": "https://images.metahub.space/background/medium/tt0133093/img",
                    "releaseInfo": "1999", "imdbRating": "8.7",
                    "genres": ["Action", "Sci-Fi"], "description": "A hacker learns the truth."
                },
                {
                    "id": "tt0234215", "type": "movie", "name": "The Matrix Reloaded",
                    "poster": "https://images.metahub.space/poster/small/tt0234215/img",
                    "releaseInfo": "2003", "imdbRating": "7.2", "genres": ["Action", "Sci-Fi"]
                }
            ]
        })
        .to_string(),
    );
    state.route(
        "/alpha/catalog/movie/top/skip=100.json",
        json!({"metas": [{
            "id": "tt1000100", "type": "movie", "name": "Page Two",
            "releaseInfo": "2001", "imdbRating": "6.5", "genres": ["Drama"]
        }]})
        .to_string(),
    );
    state.route(
        "/alpha/catalog/movie/top/genre=Action.json",
        json!({
            "metas": [
                {"id": "tt0133093", "type": "movie", "name": "The Matrix", "releaseInfo": "1999", "imdbRating": "8.7", "genres": ["Action", "Sci-Fi"]},
                {"id": "tt_lo", "type": "movie", "name": "Low Rated Action", "releaseInfo": "2010", "imdbRating": "5.0", "genres": ["Action"]},
                {"id": "tt_comedy", "type": "movie", "name": "Not Action", "releaseInfo": "2005", "imdbRating": "8.0", "genres": ["Comedy"]}
            ]
        })
        .to_string(),
    );
    state.route(
        "/alpha/catalog/movie/top/genre=Action&skip=100.json",
        json!({"metas": [{"id": "tt_action_page2", "type": "movie", "name": "Action Page Two", "releaseInfo": "2012", "imdbRating": "7.1", "genres": ["Action"]}]})
            .to_string(),
    );
    state.route(
        "/alpha/catalog/movie/year/genre=2024.json",
        json!({
            "metas": [
                {"id": "tt2024001", "type": "movie", "name": "Fresh 2024", "releaseInfo": "2024", "imdbRating": "7.5", "genres": ["Drama"]},
                {"id": "tt2023001", "type": "movie", "name": "Old 2023", "releaseInfo": "2023", "imdbRating": "7.5", "genres": ["Drama"]}
            ]
        })
        .to_string(),
    );
    state.route(
        "/alpha/catalog/movie/top/search=matrix.json",
        json!({
            "metas": [
                {
                    "id": "tt0133093", "type": "movie", "name": "The Matrix",
                    "poster": "https://images.metahub.space/poster/small/tt0133093/img",
                    "background": "https://images.metahub.space/background/medium/tt0133093/img",
                    "releaseInfo": "1999", "imdbRating": "8.7",
                    "genres": ["Action", "Sci-Fi"], "description": "A hacker learns the truth."
                },
                {
                    "id": "tt0234215", "type": "movie", "name": "The Matrix Reloaded",
                    "poster": "https://images.metahub.space/poster/small/tt0234215/img",
                    "releaseInfo": "2003", "imdbRating": "7.2", "genres": ["Action", "Sci-Fi"]
                }
            ]
        })
        .to_string(),
    );
    state.route(
        "/alpha/catalog/movie/top/search=the%20matrix.json",
        json!({"metas": [{"id": "tt0133093", "type": "movie", "name": "The Matrix", "releaseInfo": "1999", "imdbRating": "8.7"}]})
            .to_string(),
    );
    state.route(
        "/alpha/catalog/series/top/search=matrix.json",
        json!({"metas": [{
            "id": "tt0944947", "type": "series", "name": "Matrix: The Series",
            "poster": "https://images.metahub.space/poster/small/tt0944947/img",
            "releaseInfo": "2011", "imdbRating": "9.0", "genres": ["Drama", "Fantasy"]
        }]})
        .to_string(),
    );
    state.route(
        "/alpha/catalog/series/top/search=matrix&genre=Animation.json",
        json!({"metas": [{
            "id": "tt_anime1", "type": "series", "name": "Anime Matrix",
            "releaseInfo": "2020", "imdbRating": "8.1", "genres": ["Animation", "Action"]
        }]})
        .to_string(),
    );

    // ---- Alpha meta ----
    state.route(
        "/alpha/meta/movie/tt0133093.json",
        json!({
            "meta": {
                "id": "tt0133093", "type": "movie", "name": "The Matrix",
                "poster": "https://images.metahub.space/poster/small/tt0133093/img",
                "background": "https://images.metahub.space/background/medium/tt0133093/img",
                "logo": "https://images.metahub.space/logo/medium/tt0133093/img",
                "description": "A computer hacker learns the truth.",
                "imdbRating": "8.7", "runtime": "136 min", "releaseInfo": "1999",
                "genres": ["Action", "Sci-Fi"],
                "cast": ["Alpha Cast"], "director": ["Lana Wachowski", "Lilly Wachowski"],
                "trailerStreams": [{"title": "T", "ytId": "alphaYT"}],
                "trailers": [{"source": "alphaTrailer", "type": "Trailer"}]
            }
        })
        .to_string(),
    );
    state.status("/alpha/meta/movie/tt0000002.json", 500, "{}");
    state.status("/alpha/meta/movie/tt0000003.json", 500, "{}");
    state.route(
        "/alpha/meta/series/tt0944947.json",
        json!({
            "meta": {
                "id": "tt0944947", "type": "series", "name": "Game of Thrones",
                "poster": "https://images.metahub.space/poster/small/tt0944947/img",
                "releaseInfo": "2011–2019", "imdbRating": "9.2",
                "cast": ["Emilia Clarke"], "country": "United States",
                "genres": ["Drama", "Fantasy"],
                "videos": [
                    {"id": "tt0944947:1:1", "name": "Winter Is Coming", "season": 1, "number": 1, "firstAired": "2011-04-17", "rating": "8.9"},
                    {"id": "tt0944947:1:2", "name": "The Kingsroad", "season": 1, "number": 2, "firstAired": "2011-04-24", "rating": "8.4"}
                ]
            }
        })
        .to_string(),
    );

    // ---- Beta catalogs ----
    state.route(
        "/beta/catalog/movie/top.json",
        json!({
            "metas": [
                {"id": "tt0304141", "type": "movie", "name": "Beta Exclusive", "releaseInfo": "2021", "imdbRating": "6.0", "genres": ["Action"]},
                {"id": "tt_beta_drama", "type": "movie", "name": "Beta Drama", "releaseInfo": "2020", "imdbRating": "7.0", "genres": ["Drama"]}
            ]
        })
        .to_string(),
    );
    state.route(
        "/beta/catalog/movie/top/search=matrix.json",
        json!({
            "metas": [
                {
                    "id": "tt0133093", "type": "movie", "name": "The Matrix (Beta)",
                    "poster": "https://images.metahub.space/poster/small/tt0133093/img"
                },
                {"id": "tt0304141", "type": "movie", "name": "Beta Exclusive", "releaseInfo": "2021", "imdbRating": "6.0", "genres": ["Action"]}
            ]
        })
        .to_string(),
    );
    state.route(
        "/beta/catalog/movie/top/search=the%20matrix.json",
        json!({"metas": []}).to_string(),
    );
    state.route(
        "/beta/catalog/series/beta-series/search=matrix.json",
        json!({"metas": []}).to_string(),
    );

    // ---- Beta meta ----
    state.route(
        "/beta/meta/movie/tt0133093.json",
        json!({
            "meta": {
                "id": "tt0133093", "type": "movie", "name": "The Matrix",
                "description": "Beta description should not overwrite Alpha.",
                "imdbRating": "8.7", "releaseInfo": "1999",
                "genres": ["Sci-Fi", "Thriller"],
                "cast": ["Beta Cast", "Shared Cast"],
                "director": ["Beta Director"],
                "website": "https://matrix.example",
                "trailerStreams": [{"title": "B", "ytId": "betaYT"}]
            }
        })
        .to_string(),
    );
    state.route(
        "/beta/meta/movie/tt0000002.json",
        json!({
            "meta": {
                "id": "tt0000002", "type": "movie", "name": "Only Beta Has This",
                "imdbRating": "7.7", "releaseInfo": "2020", "cast": ["Beta Only"]
            }
        })
        .to_string(),
    );
    state.status("/beta/meta/movie/tt0000003.json", 500, "{}");
    state.route(
        "/beta/meta/movie/tt0304141.json",
        json!({"meta": {"id": "tt0304141", "type": "movie", "name": "Beta Exclusive", "releaseInfo": "2021", "imdbRating": "6.0"}})
            .to_string(),
    );

    // ---- Gamma: every data endpoint fails ----
    for path in [
        "/gamma/catalog/movie/top.json",
        "/gamma/catalog/movie/top/search=matrix.json",
        "/gamma/meta/movie/tt0133093.json",
        "/gamma/meta/movie/tt0000002.json",
        "/gamma/meta/movie/tt0000003.json",
    ] {
        state.status(path, 500, r#"{"error":"boom"}"#);
    }
}

struct Fixture {
    state: Arc<MockState>,
    manager: Arc<AddonManager>,
}

async fn setup_fixture(client: StremioClient) -> Fixture {
    let (base, state) = spawn_mock().await;
    setup_routes(&state);
    let store = Arc::new(MemoryAddonStore::new());
    let manager = Arc::new(AddonManager::load(store, client).await.unwrap());
    for name in ["alpha", "beta", "gamma"] {
        manager.install(&format!("{base}/{name}")).await.unwrap();
    }
    Fixture { state, manager }
}

fn engine_with(
    fixture: &Fixture,
    cache: Arc<dyn MetadataCache>,
    ttl: u64,
    timeout_ms: u64,
) -> MetadataEngine {
    MetadataEngine::new(
        fixture.manager.clone(),
        cache,
        ttl,
        Duration::from_millis(timeout_ms),
    )
}

fn engine(fixture: &Fixture) -> MetadataEngine {
    engine_with(fixture, Arc::new(MemoryCache::new()), 60, 2000)
}

// ---------------------------------------------------------------------------
// catalogs() / catalogs_for()
// ---------------------------------------------------------------------------

#[tokio::test]
async fn catalogs_lists_enabled_operational_addons_and_hides_disabled_or_revoked() {
    let fx = setup_fixture(addons_client(2000)).await;
    let engine = engine(&fx);

    let catalogs = engine.catalogs();
    // Alpha 3 + Beta 2 + Gamma 1, sorted by add-on name then manifest order.
    assert_eq!(catalogs.len(), 6);
    assert_eq!(
        catalogs.iter().map(|c| (c.addon_id.as_str(), c.media_type.as_str(), c.id.as_str())).collect::<Vec<_>>(),
        vec![
            ("org.test.alpha", "movie", "top"),
            ("org.test.alpha", "series", "top"),
            ("org.test.alpha", "movie", "year"),
            ("org.test.beta", "movie", "top"),
            ("org.test.beta", "series", "beta-series"),
            ("org.test.gamma", "movie", "top"),
        ]
    );
    let alpha_top = &catalogs[0];
    assert_eq!(alpha_top.addon_name, "Alpha Mock");
    assert_eq!(alpha_top.name, "Popular");
    assert_eq!(alpha_top.extra_supported, vec!["genre", "search", "skip"]);
    assert_eq!(alpha_top.genres, vec!["Action", "Drama", "Sci-Fi"]);
    // Beta's top catalog declares no genres or genre extra.
    assert_eq!(catalogs[3].name, "Popular");
    assert_eq!(catalogs[3].extra_supported, vec!["search", "skip"]);
    assert!(catalogs[3].genres.is_empty());

    let series = engine.catalogs_for("series");
    assert_eq!(series.len(), 2);
    assert!(series.iter().all(|c| c.media_type == "series"));
    assert_eq!(series[0].addon_id, "org.test.alpha");
    assert_eq!(series[1].addon_id, "org.test.beta");
    assert!(engine.catalogs_for("anime").is_empty());
    // Year catalog genres come from genre extra options.
    let year = engine.catalogs_for("movie").into_iter().find(|c| c.id == "year").unwrap();
    assert_eq!(year.genres, vec!["2024", "2023", "2022"]);

    // Disable Beta → its catalogs disappear.
    fx.manager.set_enabled("org.test.beta", false).await.unwrap();
    let catalogs = engine.catalogs();
    assert_eq!(catalogs.len(), 4);
    assert!(catalogs.iter().all(|c| c.addon_id != "org.test.beta"));

    // Revoke Alpha's catalog permission (network stays on) → Alpha catalogs disappear.
    fx.manager
        .update(
            "org.test.alpha",
            AddonConfigUpdate {
                enabled: None,
                permissions: Some(AddonPermissions {
                    network: true,
                    allowed_resources: vec!["meta".into()],
                }),
                config: None,
            },
        )
        .await
        .unwrap();
    let catalogs = engine.catalogs();
    assert_eq!(catalogs.len(), 1);
    assert_eq!(catalogs[0].addon_id, "org.test.gamma");
}

// ---------------------------------------------------------------------------
// catalog(): resolution, pagination, caching
// ---------------------------------------------------------------------------

#[tokio::test]
async fn catalog_resolves_default_addon_paginates_and_serves_from_cache() {
    let fx = setup_fixture(addons_client(2000)).await;
    let engine = engine(&fx);

    // addon_id None → first enabled add-on by name (Alpha) that has movie/top.
    let page = engine.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(page.addon_id, "org.test.alpha");
    assert_eq!(page.catalog_id, "top");
    assert_eq!(page.media_type, MediaType::Movie);
    assert_eq!(page.name, "Popular");
    assert_eq!(page.skip, 0);
    assert!(page.has_more);
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].id, "tt0133093");
    assert_eq!(page.items[0].addon_id.as_deref(), Some("org.test.alpha"));
    assert_eq!(page.items[0].catalog_id.as_deref(), Some("top"));
    assert!(page.items[0].poster.as_deref().unwrap().contains("/poster/medium/"));
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);
    assert_eq!(fx.state.hits("/beta/catalog/movie/top.json"), 0);

    // Second call is served from the cache: no new upstream hit.
    let cached = engine.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(cached, page);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);

    // Explicit addon_id targets Beta.
    let explicit = CatalogRef {
        addon_id: Some("org.test.beta".into()),
        media_type: "movie".into(),
        id: "top".into(),
    };
    let beta = engine.catalog(&explicit, &[], 0).await.unwrap();
    assert_eq!(beta.addon_id, "org.test.beta");
    assert_eq!(beta.name, "Popular");
    assert_eq!(beta.items.len(), 2);
    assert_eq!(beta.items[0].id, "tt0304141");
    assert_eq!(fx.state.hits("/beta/catalog/movie/top.json"), 1);
    engine.catalog(&explicit, &[], 0).await.unwrap();
    assert_eq!(fx.state.hits("/beta/catalog/movie/top.json"), 1);

    // skip > 0 adds/replaces the `skip` extra for catalogs that support it.
    let page2 = engine
        .catalog(&CatalogRef::new("movie", "top"), &[], 100)
        .await
        .unwrap();
    assert_eq!(page2.skip, 100);
    assert_eq!(page2.items.len(), 1);
    assert_eq!(page2.items[0].id, "tt1000100");
    assert!(page2.has_more);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/skip=100.json"), 1);
    let page2_cached = engine
        .catalog(&CatalogRef::new("movie", "top"), &[], 100)
        .await
        .unwrap();
    assert_eq!(page2_cached, page2);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/skip=100.json"), 1);

    // A caller-supplied skip extra is also replaced by the explicit skip argument.
    let replaced = engine
        .catalog(
            &CatalogRef::new("movie", "top"),
            &[("skip".into(), "1".into())],
            100,
        )
        .await
        .unwrap();
    assert_eq!(replaced.skip, 100);
    // Same effective request → same cache entry despite the replaced extra.
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/skip=100.json"), 1);

    // Search extra reaches the encoded URL and is cached under its own key.
    let search = engine
        .catalog(
            &CatalogRef::new("movie", "top"),
            &[("search".into(), "matrix".into())],
            0,
        )
        .await
        .unwrap();
    assert_eq!(search.items.len(), 2);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/search=matrix.json"), 1);
    engine
        .catalog(
            &CatalogRef::new("movie", "top"),
            &[("search".into(), "matrix".into())],
            0,
        )
        .await
        .unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/search=matrix.json"), 1);

    // Cache is shared across engine instances using the same cache backend.
    let cache: Arc<dyn MetadataCache> = Arc::new(MemoryCache::new());
    let engine_a = engine_with(&fx, cache.clone(), 60, 2000);
    let engine_b = engine_with(&fx, cache.clone(), 60, 2000);
    fx.state.reset_hits();
    engine_a.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);
    engine_b.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);
    // Different skip is a different cache entry.
    engine_b.catalog(&CatalogRef::new("movie", "top"), &[], 100).await.unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/skip=100.json"), 1);
}

#[tokio::test]
async fn catalog_resolution_errors_permissions_and_unreachable_addons() {
    let fx = setup_fixture(addons_client(2000)).await;
    let engine = engine(&fx);

    // Unknown explicit add-on.
    let unknown = CatalogRef {
        addon_id: Some("nope".into()),
        media_type: "movie".into(),
        id: "top".into(),
    };
    let err = engine.catalog(&unknown, &[], 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::NotFound(_)), "{err:?}");

    // Explicit add-on without the requested catalog.
    let missing = CatalogRef {
        addon_id: Some("org.test.alpha".into()),
        media_type: "movie".into(),
        id: "nope".into(),
    };
    let err = engine.catalog(&missing, &[], 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::NotFound(_)), "{err:?}");

    // Default resolution with no provider for the catalog.
    let err = engine.catalog(&CatalogRef::new("movie", "nope"), &[], 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::NotFound(_)), "{err:?}");
    assert!(err.to_string().contains("movie/nope"));

    // Empty/whitespace catalog ref.
    let err = engine.catalog(&CatalogRef::new(" ", "top"), &[], 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::InvalidInput(_)), "{err:?}");

    // Disable Alpha: explicit Alpha catalog → PermissionDenied; default movie/top
    // now resolves to Beta (the next enabled add-on by name with that catalog).
    fx.manager.set_enabled("org.test.alpha", false).await.unwrap();
    let alpha_ref = CatalogRef {
        addon_id: Some("org.test.alpha".into()),
        media_type: "movie".into(),
        id: "top".into(),
    };
    let err = engine.catalog(&alpha_ref, &[], 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::PermissionDenied(_)), "{err:?}");
    let page = engine.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(page.addon_id, "org.test.beta");
    fx.manager.set_enabled("org.test.alpha", true).await.unwrap();

    // Revoked catalog resource permission → PermissionDenied, even though enabled.
    fx.manager
        .update(
            "org.test.alpha",
            AddonConfigUpdate {
                enabled: None,
                permissions: Some(AddonPermissions {
                    network: true,
                    allowed_resources: vec!["meta".into()],
                }),
                config: None,
            },
        )
        .await
        .unwrap();
    let err = engine.catalog(&alpha_ref, &[], 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::PermissionDenied(_)), "{err:?}");
    // Restore full permissions.
    fx.manager
        .update(
            "org.test.alpha",
            AddonConfigUpdate {
                enabled: None,
                permissions: Some(AddonPermissions::default()),
                config: None,
            },
        )
        .await
        .unwrap();

    // Mark Alpha unreachable via a failed health check → Unavailable, and default
    // resolution skips it in favour of Beta.
    fx.state.status("/alpha/manifest.json", 500, "{}");
    let health = fx.manager.check_health("org.test.alpha").await.unwrap();
    assert!(!health.healthy);
    let err = engine.catalog(&alpha_ref, &[], 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::Unavailable(_)), "{err:?}");
    let page = engine.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(page.addon_id, "org.test.beta");
    assert!(engine.catalogs().iter().all(|c| c.addon_id != "org.test.alpha"));
    // Restore Alpha health.
    fx.state.route("/alpha/manifest.json", alpha_manifest());
    assert!(fx.manager.check_health("org.test.alpha").await.unwrap().healthy);
    let page = engine.catalog(&alpha_ref, &[], 0).await.unwrap();
    assert_eq!(page.addon_id, "org.test.alpha");

    // Gamma's catalog endpoint returns 500 → Upstream.
    let gamma_ref = CatalogRef {
        addon_id: Some("org.test.gamma".into()),
        media_type: "movie".into(),
        id: "top".into(),
    };
    let err = engine.catalog(&gamma_ref, &[], 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_)), "{err:?}");
    assert!(err.to_string().contains("500"));
}

// ---------------------------------------------------------------------------
// meta()
// ---------------------------------------------------------------------------

#[tokio::test]
async fn meta_merges_fallbacks_records_sources_and_caches() {
    let fx = setup_fixture(addons_client(2000)).await;
    let engine = engine(&fx);

    let detail = engine.meta("movie", "tt0133093").await.unwrap();
    assert_eq!(detail.media.id, "tt0133093");
    assert_eq!(detail.media.media_type, MediaType::Movie);
    assert_eq!(detail.media.name, "The Matrix");
    assert_eq!(detail.media.addon_id.as_deref(), Some("org.test.alpha"));
    assert!(detail.media.catalog_id.is_none());
    assert!(detail.media.poster.as_deref().unwrap().contains("/poster/medium/"));
    assert!(detail.media.background.as_deref().unwrap().contains("/background/large/"));
    assert_eq!(detail.media.imdb_rating, Some(8.7));
    assert_eq!(detail.media.runtime.as_deref(), Some("136 min"));
    // Primary description wins over Beta's.
    assert_eq!(detail.media.description.as_deref(), Some("A computer hacker learns the truth."));
    // Fields missing from Alpha are filled from Beta.
    assert_eq!(detail.website.as_deref(), Some("https://matrix.example"));
    assert_eq!(detail.cast, vec!["Alpha Cast", "Beta Cast", "Shared Cast"]);
    assert!(detail.director.contains(&"Lana Wachowski".to_string()));
    assert!(detail.director.contains(&"Beta Director".to_string()));
    assert!(detail.media.genres.contains(&"Action".to_string()));
    assert!(detail.media.genres.contains(&"Sci-Fi".to_string()));
    assert!(detail.media.genres.contains(&"Thriller".to_string()));
    assert!(detail.trailer_youtube_ids.contains(&"alphaYT".to_string()));
    assert!(detail.trailer_youtube_ids.contains(&"alphaTrailer".to_string()));
    assert!(detail.trailer_youtube_ids.contains(&"betaYT".to_string()));
    // Gamma errored, so only the two successful add-ons are sources, primary first.
    assert_eq!(detail.sources, vec!["org.test.alpha", "org.test.beta"]);
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0133093.json"), 1);
    assert_eq!(fx.state.hits("/beta/meta/movie/tt0133093.json"), 1);
    assert_eq!(fx.state.hits("/gamma/meta/movie/tt0133093.json"), 1);

    // Cached: second call issues no upstream requests and returns the same detail.
    let cached = engine.meta("movie", "tt0133093").await.unwrap();
    assert_eq!(cached, detail);
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0133093.json"), 1);
    assert_eq!(fx.state.hits("/beta/meta/movie/tt0133093.json"), 1);
    assert_eq!(fx.state.hits("/gamma/meta/movie/tt0133093.json"), 1);
}

#[tokio::test]
async fn meta_falls_back_and_reports_not_found_or_upstream() {
    let fx = setup_fixture(addons_client(2000)).await;
    let engine = engine(&fx);

    // Alpha + Gamma fail (500), Beta succeeds.
    let detail = engine.meta("movie", "tt0000002").await.unwrap();
    assert_eq!(detail.media.name, "Only Beta Has This");
    assert_eq!(detail.media.addon_id.as_deref(), Some("org.test.beta"));
    assert_eq!(detail.media.imdb_rating, Some(7.7));
    assert_eq!(detail.cast, vec!["Beta Only"]);
    assert_eq!(detail.sources, vec!["org.test.beta"]);

    // Beta-only title: Alpha 404, Beta success.
    let detail = engine.meta("movie", "tt0304141").await.unwrap();
    assert_eq!(detail.media.name, "Beta Exclusive");
    assert_eq!(detail.sources, vec!["org.test.beta"]);

    // Series meta only from Alpha (Beta has no series route for this id).
    let series = engine.meta("series", "tt0944947").await.unwrap();
    assert_eq!(series.media.media_type, MediaType::Series);
    assert_eq!(series.media.name, "Game of Thrones");
    assert_eq!(series.media.year.as_deref(), Some("2011"));
    assert_eq!(series.videos.len(), 2);
    assert_eq!(series.videos[0].rating, Some(8.9));
    assert_eq!(series.sources, vec!["org.test.alpha"]);
    assert_eq!(series.media.addon_id.as_deref(), Some("org.test.alpha"));

    // Every add-on fails → Upstream with the combined per-add-on messages.
    let err = engine.meta("movie", "tt0000003").await.unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_)), "{err:?}");
    let msg = err.to_string();
    assert!(msg.contains("Alpha Mock"), "{msg}");
    assert!(msg.contains("Beta Mock"), "{msg}");
    assert!(msg.contains("Gamma Broken"), "{msg}");
    assert!(msg.contains("no add-on returned metadata for movie/tt0000003"), "{msg}");
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0000003.json"), 1);
    assert_eq!(fx.state.hits("/beta/meta/movie/tt0000003.json"), 1);
    assert_eq!(fx.state.hits("/gamma/meta/movie/tt0000003.json"), 1);

    // No add-on supports the id (outside the meta resource idPrefixes) → NotFound
    // without touching the network.
    fx.state.reset_hits();
    let err = engine.meta("movie", "zz999").await.unwrap_err();
    assert!(matches!(err, LaflixError::NotFound(_)), "{err:?}");
    assert_eq!(fx.state.total_hits(), 0);

    // Invalid input.
    assert!(matches!(engine.meta("", "tt1").await, Err(LaflixError::InvalidInput(_))));
    assert!(matches!(engine.meta("movie", "  ").await, Err(LaflixError::InvalidInput(_))));

    // Disabled Alpha is skipped: tt0000002 still resolves through Beta.
    fx.manager.set_enabled("org.test.alpha", false).await.unwrap();
    fx.state.reset_hits();
    let fresh = engine_with(&fx, Arc::new(NoopCache), 60, 2000);
    let detail = fresh.meta("movie", "tt0000002").await.unwrap();
    assert_eq!(detail.sources, vec!["org.test.beta"]);
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0000002.json"), 0);
    assert_eq!(fx.state.hits("/beta/meta/movie/tt0000002.json"), 1);

    // Only the disabled Alpha knew this series; the remaining add-ons answer
    // 404 for it, which surfaces as NotFound (never fabricated metadata, never
    // an empty success).
    let err = fresh.meta("series", "tt0944947").await.unwrap_err();
    assert!(matches!(err, LaflixError::NotFound(_)), "{err:?}");
}

// ---------------------------------------------------------------------------
// Cache edge cases
// ---------------------------------------------------------------------------

struct FailingCache;

#[async_trait]
impl MetadataCache for FailingCache {
    async fn get(&self, _key: &str) -> laflix_core::Result<Option<Value>> {
        Err(LaflixError::Database("cache offline".into()))
    }

    async fn put(&self, _key: &str, _value: &Value, _ttl_secs: i64) -> laflix_core::Result<()> {
        Err(LaflixError::Database("cache offline".into()))
    }
}

struct GarbageCache;

#[async_trait]
impl MetadataCache for GarbageCache {
    async fn get(&self, _key: &str) -> laflix_core::Result<Option<Value>> {
        Ok(Some(json!({"not": "a catalog page or meta detail"})))
    }

    async fn put(&self, _key: &str, _value: &Value, _ttl_secs: i64) -> laflix_core::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn noop_cache_always_fetches_and_cache_failures_never_break_requests() {
    let fx = setup_fixture(addons_client(2000)).await;

    // NoopCache → every call hits the network.
    let noop = engine_with(&fx, Arc::new(NoopCache), 60, 2000);
    noop.meta("movie", "tt0133093").await.unwrap();
    noop.meta("movie", "tt0133093").await.unwrap();
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0133093.json"), 2);
    noop.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    noop.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 2);

    // TTL 0 disables cache reads and writes even with a MemoryCache.
    let cache: Arc<dyn MetadataCache> = Arc::new(MemoryCache::new());
    let zero_ttl = engine_with(&fx, cache.clone(), 0, 2000);
    fx.state.reset_hits();
    zero_ttl.meta("movie", "tt0133093").await.unwrap();
    zero_ttl.meta("movie", "tt0133093").await.unwrap();
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0133093.json"), 2);
    // Nothing was stored under the meta key.
    assert_eq!(cache.get("meta:movie:tt0133093").await.unwrap(), None);

    // Failing cache: errors are swallowed and data is still returned.
    let failing = engine_with(&fx, Arc::new(FailingCache), 60, 2000);
    let detail = failing.meta("movie", "tt0133093").await.unwrap();
    assert_eq!(detail.media.name, "The Matrix");
    let page = failing.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(page.items.len(), 2);

    // Corrupt cached values are ignored and overwritten by a fresh result.
    let garbage = engine_with(&fx, Arc::new(GarbageCache), 60, 2000);
    fx.state.reset_hits();
    let detail = garbage.meta("movie", "tt0133093").await.unwrap();
    assert_eq!(detail.media.name, "The Matrix");
    assert_eq!(detail.sources, vec!["org.test.alpha", "org.test.beta"]);
    let page = garbage.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(page.addon_id, "org.test.alpha");
    assert_eq!(page.items.len(), 2);
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0133093.json"), 1);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);

    // Corrupt value in MemoryCache directly: engine refetches and replaces it.
    let mem = Arc::new(MemoryCache::new());
    mem.put("meta:movie:tt0133093", &json!({"garbage": true}), 60).await.unwrap();
    mem.put("catalog:org.test.alpha:movie:top:[]:0", &json!(["not a page"]), 60).await.unwrap();
    let repair = engine_with(&fx, mem.clone(), 60, 2000);
    fx.state.reset_hits();
    let detail = repair.meta("movie", "tt0133093").await.unwrap();
    assert_eq!(detail.media.name, "The Matrix");
    let page = repair.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(page.items.len(), 2);
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0133093.json"), 1);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);
    // Cache now holds valid entries and the next call is a hit.
    repair.meta("movie", "tt0133093").await.unwrap();
    repair.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0133093.json"), 1);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);
}

#[tokio::test]
async fn memory_cache_backed_engine_entries_expire_after_ttl() {
    let fx = setup_fixture(addons_client(2000)).await;
    let cache: Arc<dyn MetadataCache> = Arc::new(MemoryCache::new());
    let short = engine_with(&fx, cache, 1, 2000);

    short.meta("movie", "tt0133093").await.unwrap();
    short.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0133093.json"), 1);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);

    tokio::time::sleep(Duration::from_millis(1150)).await;
    short.meta("movie", "tt0133093").await.unwrap();
    short.catalog(&CatalogRef::new("movie", "top"), &[], 0).await.unwrap();
    assert_eq!(fx.state.hits("/alpha/meta/movie/tt0133093.json"), 2);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 2);
}

// ---------------------------------------------------------------------------
// search()
// ---------------------------------------------------------------------------

#[tokio::test]
async fn search_merges_dedupes_builds_sections_and_collects_warnings() {
    let fx = setup_fixture(addons_client(2000)).await;
    let engine = engine(&fx);

    let resp = engine.search("matrix", &[], &DiscoverFilters::default()).await.unwrap();
    assert_eq!(resp.query, "matrix");
    assert_eq!(resp.total, 4);
    assert_eq!(resp.results.len(), 4);
    assert_eq!(resp.suggestions, Vec::<String>::new());
    // Gamma failed → one warning naming the add-on and the catalog.
    assert_eq!(resp.warnings.len(), 1, "{:?}", resp.warnings);
    assert!(resp.warnings[0].contains("Gamma Broken"));
    assert!(resp.warnings[0].contains("Popular"));
    assert!(resp.warnings[0].contains("500"));

    // Sections in add-on order then requested-type order (movie, series);
    // empty catalogs (Beta series search) are omitted.
    let section_keys: Vec<(String, String, String)> = resp
        .sections
        .iter()
        .map(|s| {
            let c = s.catalog.as_ref().unwrap();
            (c.addon_id.clone(), c.media_type.clone(), c.id.clone())
        })
        .collect();
    assert_eq!(
        section_keys,
        vec![
            ("org.test.alpha".into(), "movie".into(), "top".into()),
            ("org.test.alpha".into(), "series".into(), "top".into()),
            ("org.test.beta".into(), "movie".into(), "top".into()),
        ]
    );
    let alpha_movie = &resp.sections[0];
    assert_eq!(alpha_movie.layout, SectionLayout::Poster);
    assert_eq!(alpha_movie.id, "org.test.alpha:movie:top");
    assert!(alpha_movie.title.contains("Popular"));
    assert!(alpha_movie.title.contains("Alpha Mock"));
    assert_eq!(alpha_movie.total, Some(2));
    assert_eq!(alpha_movie.items.len(), 2);
    assert_eq!(alpha_movie.catalog.as_ref().unwrap().name, "Popular");
    let beta_movie = &resp.sections[2];
    assert_eq!(beta_movie.id, "org.test.beta:movie:top");
    assert_eq!(beta_movie.items.len(), 2);

    // Merged results preserve first-seen order; duplicate (id, type) keeps the
    // more complete record (Alpha's "The Matrix" over Beta's sparse one).
    let order: Vec<(&str, MediaType)> = resp
        .results
        .iter()
        .map(|r| (r.id.as_str(), r.media_type))
        .collect();
    assert_eq!(
        order,
        vec![
            ("tt0133093", MediaType::Movie),
            ("tt0234215", MediaType::Movie),
            ("tt0944947", MediaType::Series),
            ("tt0304141", MediaType::Movie),
        ]
    );
    let matrix = &resp.results[0];
    assert_eq!(matrix.name, "The Matrix");
    assert_eq!(matrix.addon_id.as_deref(), Some("org.test.alpha"));
    assert!(matrix.poster.is_some());
    assert!(matrix.background.is_some());
    assert!(matrix.description.is_some());
    assert_eq!(matrix.imdb_rating, Some(8.7));

    // Filter-on-server-sections: each section and the merged list get filtered.
    let filters = DiscoverFilters {
        genres: vec!["Action".into()],
        year: Some("1999".into()),
        min_rating: Some(8.0),
        language: None,
    };
    let filtered = engine.search("matrix", &[], &filters).await.unwrap();
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.results.len(), 1);
    assert_eq!(filtered.results[0].id, "tt0133093");
    assert_eq!(filtered.sections.len(), 1);
    assert_eq!(filtered.sections[0].catalog.as_ref().unwrap().addon_id, "org.test.alpha");
    assert_eq!(filtered.sections[0].items.len(), 1);
    assert_eq!(filtered.sections[0].total, Some(1));

    // Genre filter only, movie type only.
    let movie_action = engine
        .search(
            "matrix",
            &["movie".into()],
            &DiscoverFilters {
                genres: vec!["action".into()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(movie_action.total, 3);
    assert_eq!(
        movie_action.results.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        vec!["tt0133093", "tt0234215", "tt0304141"]
    );
    assert_eq!(movie_action.sections.len(), 2);
    assert!(movie_action
        .sections
        .iter()
        .all(|s| s.catalog.as_ref().unwrap().media_type == "movie"));

    // Rating-only filter removes low-rated entries.
    let high_only = engine
        .search(
            "matrix",
            &["movie".into()],
            &DiscoverFilters {
                min_rating: Some(8.0),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        high_only.results.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        vec!["tt0133093"]
    );
}

#[tokio::test]
async fn search_types_trimming_anime_and_empty_query() {
    let fx = setup_fixture(addons_client(2000)).await;
    let engine = engine(&fx);

    // Empty / whitespace query returns an empty response and makes no requests.
    fx.state.reset_hits();
    for q in ["", "   ", "\t\n"] {
        let resp = engine.search(q, &[], &DiscoverFilters::default()).await.unwrap();
        assert_eq!(resp.query, "");
        assert!(resp.results.is_empty());
        assert!(resp.sections.is_empty());
        assert_eq!(resp.total, 0);
        assert!(resp.warnings.is_empty());
        assert!(resp.suggestions.is_empty());
    }
    assert_eq!(fx.state.total_hits(), 0);

    // Query is trimmed and URL-encoded (spaces as %20).
    let resp = engine.search("  the matrix  ", &["movie".into()], &DiscoverFilters::default()).await.unwrap();
    assert_eq!(resp.query, "the matrix");
    assert_eq!(resp.results.len(), 1);
    assert_eq!(resp.results[0].id, "tt0133093");
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/search=the%20matrix.json"), 1);
    assert_eq!(fx.state.hits("/beta/catalog/movie/top/search=the%20matrix.json"), 1);

    // Duplicate / blank types collapse to one query per type.
    fx.state.reset_hits();
    engine
        .search(
            "matrix",
            &["movie".into(), "movie".into(), "  ".into(), "MOVIE".into()],
            &DiscoverFilters::default(),
        )
        .await
        .unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/search=matrix.json"), 1);
    assert_eq!(fx.state.hits("/beta/catalog/movie/top/search=matrix.json"), 1);
    assert_eq!(fx.state.hits("/alpha/catalog/series/top/search=matrix.json"), 0);

    // `anime` queries series catalogs; catalogs supporting `genre` get Animation.
    fx.state.reset_hits();
    let anime = engine
        .search("matrix", &["anime".into()], &DiscoverFilters::default())
        .await
        .unwrap();
    assert_eq!(anime.total, 1);
    assert_eq!(anime.results[0].id, "tt_anime1");
    assert_eq!(anime.results[0].media_type, MediaType::Series);
    assert_eq!(anime.sections.len(), 1);
    assert_eq!(anime.sections[0].catalog.as_ref().unwrap().media_type, "series");
    assert_eq!(
        fx.state.hits("/alpha/catalog/series/top/search=matrix&genre=Animation.json"),
        1
    );
    // Beta's catalog has no genre extra, so no genre param is sent; its empty
    // result produces no section and no warning.
    assert_eq!(fx.state.hits("/beta/catalog/series/beta-series/search=matrix.json"), 1);
    assert!(anime.warnings.is_empty(), "{:?}", anime.warnings);

    // Unknown type finds no search-capable catalog → empty Ok response.
    let none = engine.search("matrix", &["podcast".into()], &DiscoverFilters::default()).await.unwrap();
    assert_eq!(none.total, 0);
    assert!(none.results.is_empty());
    assert!(none.warnings.is_empty());
}

// ---------------------------------------------------------------------------
// discover()
// ---------------------------------------------------------------------------

#[tokio::test]
async fn discover_forwards_genre_year_extras_and_filters_locally() {
    let fx = setup_fixture(addons_client(2000)).await;
    let engine = engine(&fx);
    let top = CatalogRef::new("movie", "top");

    // Genre filter is forwarded as `genre=Action`; the raw page contains a
    // Comedy record that the local filter removes.
    let action = engine
        .discover(
            &top,
            &DiscoverFilters {
                genres: vec!["Action".into()],
                ..Default::default()
            },
            0,
        )
        .await
        .unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/genre=Action.json"), 1);
    assert_eq!(action.addon_id, "org.test.alpha");
    assert_eq!(action.name, "Popular");
    assert_eq!(action.items.len(), 2);
    assert!(action.items.iter().all(|i| i.id != "tt_comedy"));
    assert!(action.has_more, "raw page was non-empty");

    // Same catalog request (cache hit) with an added min_rating filter is filtered
    // locally without another network hit.
    let high = engine
        .discover(
            &top,
            &DiscoverFilters {
                genres: vec!["Action".into()],
                min_rating: Some(7.0),
                ..Default::default()
            },
            0,
        )
        .await
        .unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/genre=Action.json"), 1);
    assert_eq!(high.items.len(), 1);
    assert_eq!(high.items[0].id, "tt0133093");

    // Genres take precedence over year when both are given.
    let both = engine
        .discover(
            &top,
            &DiscoverFilters {
                genres: vec!["Action".into()],
                year: Some("1999".into()),
                ..Default::default()
            },
            0,
        )
        .await
        .unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/genre=Action.json"), 1);
    assert_eq!(both.items.len(), 1);
    assert_eq!(both.items[0].id, "tt0133093");

    // Pagination: skip is forwarded after the genre extra.
    let page2 = engine
        .discover(
            &top,
            &DiscoverFilters {
                genres: vec!["Action".into()],
                ..Default::default()
            },
            100,
        )
        .await
        .unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top/genre=Action&skip=100.json"), 1);
    assert_eq!(page2.skip, 100);
    assert_eq!(page2.items.len(), 1);
    assert_eq!(page2.items[0].id, "tt_action_page2");

    // Year filter on a non-year catalog is applied locally only.
    let from_2003 = engine
        .discover(
            &top,
            &DiscoverFilters {
                year: Some("2003".into()),
                ..Default::default()
            },
            0,
        )
        .await
        .unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);
    assert_eq!(from_2003.items.len(), 1);
    assert_eq!(from_2003.items[0].id, "tt0234215");

    // Min rating only: no extra params, local filter on the cached page.
    let rated = engine
        .discover(
            &top,
            &DiscoverFilters {
                min_rating: Some(7.5),
                ..Default::default()
            },
            0,
        )
        .await
        .unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/top.json"), 1);
    assert_eq!(rated.items.len(), 1);
    assert_eq!(rated.items[0].id, "tt0133093");

    // Year-shaped catalog (id `year`) receives the year as the `genre` extra.
    let year_ref = CatalogRef::new("movie", "year");
    let y2024 = engine
        .discover(
            &year_ref,
            &DiscoverFilters {
                year: Some("2024".into()),
                ..Default::default()
            },
            0,
        )
        .await
        .unwrap();
    assert_eq!(fx.state.hits("/alpha/catalog/movie/year/genre=2024.json"), 1);
    assert_eq!(fx.state.hits("/alpha/catalog/movie/year.json"), 0, "year must be sent as genre");
    assert_eq!(y2024.name, "New by Year");
    assert_eq!(y2024.items.len(), 1);
    assert_eq!(y2024.items[0].id, "tt2024001");
    assert!(y2024.has_more, "has_more reflects the non-empty raw page");
}

#[tokio::test]
async fn discover_respects_disabled_and_revoked_addons() {
    let fx = setup_fixture(addons_client(2000)).await;
    let engine = engine(&fx);
    let top = CatalogRef::new("movie", "top");

    // Disable Alpha: default movie/top resolves to Beta, which has no genre
    // extra, so the Action filter is applied locally on Beta's plain page.
    fx.manager.set_enabled("org.test.alpha", false).await.unwrap();
    let beta_page = engine
        .discover(
            &top,
            &DiscoverFilters {
                genres: vec!["Action".into()],
                ..Default::default()
            },
            0,
        )
        .await
        .unwrap();
    assert_eq!(beta_page.addon_id, "org.test.beta");
    assert_eq!(fx.state.hits("/beta/catalog/movie/top.json"), 1);
    assert_eq!(fx.state.hits("/beta/catalog/movie/top/genre=Action.json"), 0);
    assert_eq!(beta_page.items.len(), 1);
    assert_eq!(beta_page.items[0].id, "tt0304141");

    // Explicit reference to the disabled add-on is refused.
    let alpha_ref = CatalogRef {
        addon_id: Some("org.test.alpha".into()),
        media_type: "movie".into(),
        id: "top".into(),
    };
    let err = engine.discover(&alpha_ref, &DiscoverFilters::default(), 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::PermissionDenied(_)), "{err:?}");

    // Disabled add-on's stale cached page is not served either.
    fx.manager.set_enabled("org.test.alpha", true).await.unwrap();
    let ok = engine.discover(&alpha_ref, &DiscoverFilters::default(), 0).await.unwrap();
    assert_eq!(ok.addon_id, "org.test.alpha");
    fx.manager.set_enabled("org.test.alpha", false).await.unwrap();
    let err = engine.discover(&alpha_ref, &DiscoverFilters::default(), 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::PermissionDenied(_)), "{err:?}");
}

// ---------------------------------------------------------------------------
// Timeouts
// ---------------------------------------------------------------------------

#[tokio::test]
async fn timeouts_bound_catalog_meta_and_search_without_losing_other_addons() {
    let (base, state) = spawn_mock().await;
    setup_routes(&state);
    state.route(
        "/slow/manifest.json",
        json!({
            "id": "org.test.slow", "version": "1.0.0", "name": "Slow Mock",
            "resources": ["catalog", {"name": "meta", "types": ["movie"], "idPrefixes": ["tt"]}],
            "types": ["movie"], "idPrefixes": ["tt"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Slow Top", "extra": [{"name": "search"}]}]
        })
        .to_string(),
    );
    state.delayed(
        "/slow/catalog/movie/top.json",
        600,
        json!({"metas": [{"id": "tt_slow", "type": "movie", "name": "Too Slow"}]}).to_string(),
    );
    state.delayed(
        "/slow/catalog/movie/top/search=matrix.json",
        600,
        json!({"metas": []}).to_string(),
    );
    state.delayed(
        "/slow/meta/movie/tt_slow.json",
        600,
        json!({"meta": {"id": "tt_slow", "type": "movie", "name": "Too Slow"}}).to_string(),
    );

    let store = Arc::new(MemoryAddonStore::new());
    // Client timeout is generous; the engine's per-addon timeout is tight.
    let manager = Arc::new(AddonManager::load(store, addons_client(5000)).await.unwrap());
    manager.install(&format!("{base}/alpha")).await.unwrap();
    manager.install(&format!("{base}/slow")).await.unwrap();
    let engine = MetadataEngine::new(
        manager.clone(),
        Arc::new(MemoryCache::new()),
        60,
        Duration::from_millis(120),
    );

    // Catalog: the slow add-on times out → Timeout error.
    let slow_ref = CatalogRef {
        addon_id: Some("org.test.slow".into()),
        media_type: "movie".into(),
        id: "top".into(),
    };
    let err = engine.catalog(&slow_ref, &[], 0).await.unwrap_err();
    assert!(matches!(err, LaflixError::Timeout(_)), "{err:?}");
    assert!(err.to_string().contains("timed out"), "{err}");

    // Meta: only candidate times out → all-failed Upstream mentioning the timeout.
    let err = engine.meta("movie", "tt_slow").await.unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_)), "{err:?}");
    assert!(err.to_string().contains("timed out"), "{err}");
    assert!(err.to_string().contains("Slow Mock"), "{err}");

    // Search: Alpha still succeeds while the slow add-on times out → warning.
    let resp = engine.search("matrix", &["movie".into()], &DiscoverFilters::default()).await.unwrap();
    assert_eq!(resp.total, 2);
    assert_eq!(resp.sections.len(), 1);
    assert_eq!(resp.warnings.len(), 1, "{:?}", resp.warnings);
    assert!(resp.warnings[0].contains("Slow Mock"));
    assert!(resp.warnings[0].contains("timed out"));
    assert_eq!(state.hits("/slow/catalog/movie/top/search=matrix.json"), 1);
}

// ---------------------------------------------------------------------------
// Contract type sanity
// ---------------------------------------------------------------------------

#[test]
fn addon_permissions_reexport_matches_core() {
    // Both paths name the same type; keep a compile-time check that the
    // metadata tests and downstream crates can use either import.
    let _: CorePermissions = AddonPermissions::default();
    assert_eq!(laflix_addons::CURATED_REGISTRY_URLS.len(), 3);
}
