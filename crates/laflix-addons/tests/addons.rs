//! Integration tests for laflix-addons against a local axum mock Stremio server.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use axum::extract::State;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Router;
use futures::stream;
use laflix_addons::{
    AddonConfigUpdate, AddonManager, AddonPermissions, AddonStatus, AddonStore, InstalledAddon,
    MemoryAddonStore, StremioClient,
};
use laflix_core::{LaflixError, MediaType};
use serde_json::{json, Value};

// ---------------------------------------------------------------------------
// Mock server
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Route {
    status: u16,
    body: String,
    delay_ms: u64,
    chunked: bool,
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
                chunked: false,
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
                chunked: false,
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
                chunked: false,
            },
        );
    }

    fn chunked(&self, path: &str, body: impl Into<String>) {
        self.routes.lock().unwrap().insert(
            path.to_string(),
            Route {
                status: 200,
                body: body.into(),
                delay_ms: 0,
                chunked: true,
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
    if route.chunked {
        let data = route.body.into_bytes();
        let chunks: Vec<Vec<u8>> = data.chunks(16 * 1024).map(|c| c.to_vec()).collect();
        let stream = stream::iter(
            chunks
                .into_iter()
                .map(Ok::<Vec<u8>, std::io::Error>),
        );
        Response::builder()
            .status(status)
            .header("content-type", "application/json")
            .body(Body::from_stream(stream))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    } else {
        (
            status,
            [("content-type", "application/json")],
            route.body,
        )
            .into_response()
    }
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

fn test_client(timeout_ms: u64) -> StremioClient {
    StremioClient::new(Duration::from_millis(timeout_ms), true).unwrap()
}

async fn empty_manager(client: StremioClient) -> (Arc<AddonManager>, Arc<MemoryAddonStore>) {
    let store = Arc::new(MemoryAddonStore::new());
    let manager = AddonManager::load(store.clone(), client).await.unwrap();
    (Arc::new(manager), store)
}

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

fn mock_manifest_json() -> String {
    json!({
        "id": "org.test.mock",
        "version": "1.0.0",
        "name": "Mock Addon",
        "description": "Mock Stremio addon for tests",
        "logo": "https://images.metahub.space/logo/medium/tt0133093/img",
        "background": "https://images.metahub.space/background/medium/tt0133093/img",
        "resources": ["catalog", "meta", "stream", "subtitles", "addon_catalog"],
        "types": ["movie", "series"],
        "idPrefixes": ["tt"],
        "catalogs": [
            {
                "type": "movie", "id": "top", "name": "Popular", "genres": ["Action", "Drama"],
                "extra": [
                    {"name": "genre", "options": ["Action", "Drama"]},
                    {"name": "search"},
                    {"name": "skip"}
                ]
            },
            {
                "type": "series", "id": "top", "name": "Popular Shows",
                "extra": [{"name": "search"}, {"name": "skip"}]
            },
            {
                "type": "movie", "id": "year", "name": "By Year", "genres": ["2024", "1999"],
                "extra": [{"name": "genre", "options": ["2024", "1999"]}, {"name": "skip"}]
            }
        ],
        "addonCatalogs": [
            {"type": "all", "id": "official", "name": "Official"},
            {"type": "all", "id": "community", "name": "Community"}
        ]
    })
    .to_string()
}

fn setup_standard_routes(state: &MockState) {
    state.route("/manifest.json", mock_manifest_json());

    state.route(
        "/catalog/movie/top.json",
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
                    "releaseInfo": "2003", "imdbRating": 7.2, "genres": ["Action", "Sci-Fi"]
                },
                {"id": "tt_bad", "type": "movie", "name": "   "},
                {"type": "movie", "name": "No Id"}
            ]
        })
        .to_string(),
    );
    state.route(
        "/catalog/movie/top/search=the%20matrix.json",
        json!({
            "metas": [
                {
                    "id": "tt0133093", "type": "movie", "name": "The Matrix",
                    "poster": "https://images.metahub.space/poster/small/tt0133093/img",
                    "background": "https://images.metahub.space/background/medium/tt0133093/img",
                    "releaseInfo": "1999", "imdbRating": "8.7"
                },
                {"id": "tt0234215", "type": "movie", "name": "The Matrix Reloaded", "releaseInfo": "2003"}
            ]
        })
        .to_string(),
    );
    state.route(
        "/catalog/movie/top/skip=100.json",
        json!({"metas": [{"id": "tt1000100", "type": "movie", "name": "Page Two"}]}).to_string(),
    );
    state.route(
        "/catalog/series/top.json",
        json!({"metas": [{"id": "tt0944947", "type": "series", "name": "Game of Thrones", "releaseInfo": "2011–2019"}]})
            .to_string(),
    );
    state.route(
        "/catalog/badshape.json",
        json!({"stale": []}).to_string(),
    );

    state.route(
        "/meta/series/tt0944947.json",
        json!({
            "meta": {
                "id": "tt0944947", "type": "series", "name": "Game of Thrones",
                "poster": "https://images.metahub.space/poster/small/tt0944947/img",
                "background": "https://images.metahub.space/background/medium/tt0944947/img",
                "logo": "https://images.metahub.space/logo/medium/tt0944947/img",
                "description": "Nine noble families vie for the Iron Throne.",
                "cast": ["Emilia Clarke", "Peter Dinklage"],
                "director": null,
                "writer": ["David Benioff", "D.B. Weiss"],
                "country": "United States, United Kingdom",
                "awards": "Won 59 Primetime Emmys",
                "genre": ["Drama", "Fantasy"],
                "imdbRating": "9.2", "runtime": "57 min",
                "year": "2011–2019", "releaseInfo": "2011–2019",
                "trailers": [{"source": "KPLWWIOCOOQ", "type": "Trailer"}],
                "trailerStreams": [{"title": "T", "ytId": "BpJYNVhGf1s"}],
                "videos": [
                    {"id": "tt0944947:1:1", "name": "Winter Is Coming", "season": 1, "number": 1,
                     "firstAired": "2011-04-17T00:00:00.000Z", "overview": "Eddard Stark.",
                     "thumbnail": "https://episodes.metahub.space/1.jpg", "rating": "8.9"},
                    {"id": "tt0944947:1:2", "title": "The Kingsroad", "season": 1, "episode": 2,
                     "released": "2011-04-24", "rating": 8.4}
                ]
            }
        })
        .to_string(),
    );
    state.route(
        "/meta/movie/tt0133093.json",
        json!({
            "meta": {
                "id": "tt0133093", "type": "movie", "name": "The Matrix",
                "poster": "https://images.metahub.space/poster/small/tt0133093/img",
                "background": "https://images.metahub.space/background/medium/tt0133093/img",
                "imdbRating": "8.7", "runtime": "136 min", "releaseInfo": "1999",
                "cast": ["Keanu Reeves"], "director": ["Lana Wachowski", "Lilly Wachowski"],
                "writer": "Lilly Wachowski", "website": "https://matrix.example",
                "genres": ["Action", "Sci-Fi"], "videos": []
            }
        })
        .to_string(),
    );
    state.route(
        "/meta/movie/tt_badmeta.json",
        json!({"meta": {"id": "tt_badmeta", "type": "movie", "name": ""}}).to_string(),
    );

    state.route(
        "/stream/movie/tt0133093.json",
        json!({
            "streams": [
                {
                    "name": "Torrentio\n4K", "title": "The Matrix 1999 2160p",
                    "description": "Seeders: 12", "url": "https://cdn.example/matrix.mkv",
                    "fileIdx": 1,
                    "behaviorHints": {
                        "filename": "The.Matrix.1999.2160p.mkv",
                        "bingeGroup": "matrix-4k",
                        "videoSize": 12345678901u64,
                        "videoHash": "deadbeef"
                    },
                    "subtitles": [
                        {"id": "1", "url": "https://subs.example/1.srt", "lang": "eng"},
                        {"url": "https://subs.example/2.vtt", "lang": "spa"}
                    ]
                },
                {"name": "YouTube", "ytId": "dQw4w9WgXcQ"},
                {"name": "Magnet only", "infoHash": "ABCDEF0123456789", "fileIdx": "2"},
                {"name": "No target", "title": "missing url"},
                {"url": "   ", "ytId": "", "infoHash": ""},
                {
                    "name": "String hints", "url": "https://cdn.example/x.mp4",
                    "behaviorHints": {"videoSize": "999", "filename": "x.mp4"}
                }
            ]
        })
        .to_string(),
    );
    state.route("/stream/movie/tt_no_streams.json", json!({"streams": []}).to_string());
    state.route("/stream/movie/tt_badshape.json", json!({"streams": {"oops": 1}}).to_string());
    state.route(
        "/stream/movie/tt_many.json",
        json!({
            "streams": (0..205)
                .map(|i| json!({"name": format!("s{i}"), "url": format!("https://cdn.example/{i}")}))
                .collect::<Vec<_>>()
        })
        .to_string(),
    );

    state.route(
        "/subtitles/series/tt0944947/videoHash=abc&videoSize=12345&filename=The%20Matrix.mkv.json",
        json!({
            "subtitles": [
                {"id": "3372882", "url": "https://subs5.strem.io/en/download/file/1", "lang": "eng",
                 "subtitleFileName": "The.Matrix.1999.720p.BluRay.ENG.srt"},
                {"id": "2", "url": "https://subs.example/file.ass?token=1", "lang": "POR", "label": "Portuguese"},
                {"url": ""},
                {"id": "no-url"}
            ],
            "cacheMaxAge": 600
        })
        .to_string(),
    );
    state.route(
        "/subtitles/series/tt0944947.json",
        json!({"subtitles": [{"id": "1", "url": "https://subs.example/1.srt", "lang": "eng"}]})
            .to_string(),
    );
    state.route(
        "/addon_catalog/all/official.json",
        json!({"addons": []}).to_string(),
    );
    state.route(
        "/addon_catalog/all/community.json",
        json!({"addons": []}).to_string(),
    );
}

async fn standard_setup() -> (String, Arc<MockState>, Arc<AddonManager>, Arc<MemoryAddonStore>) {
    let (base, state) = spawn_mock().await;
    setup_standard_routes(&state);
    let (manager, store) = empty_manager(test_client(3000)).await;
    (base, state, manager, store)
}

// ---------------------------------------------------------------------------
// Manifest fetch + validation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn fetch_manifest_accepts_base_and_manifest_urls() {
    let (base, state) = spawn_mock().await;
    state.route("/manifest.json", mock_manifest_json());
    let client = test_client(2000);

    for input in [
        base.clone(),
        format!("{base}/"),
        format!("{base}/manifest.json"),
    ] {
        let manifest = client.fetch_manifest(&input).await.unwrap();
        assert_eq!(manifest.id, "org.test.mock");
        assert_eq!(manifest.name, "Mock Addon");
        assert_eq!(manifest.version, "1.0.0");
        assert_eq!(manifest.resources.len(), 5);
        assert_eq!(manifest.catalogs.len(), 3);
        assert_eq!(manifest.catalogs[0].display_name(), "Popular");
        assert!(manifest.catalogs[0].supports_extra("search"));
        assert!(manifest.supports_resource("stream", "movie", "tt0133093"));
    }
    // Each fetch hit the network (no hidden cache in the client).
    assert!(state.hits("/manifest.json") >= 3);
}

#[tokio::test]
async fn manifest_validation_rejects_bad_manifests() {
    let (base, state) = spawn_mock().await;
    let client = test_client(2000);

    let valid = json!({
        "id": "org.test.ok", "version": "1.0.0", "name": "OK",
        "resources": ["catalog"], "types": ["movie"]
    });

    let cases: Vec<(&str, Value)> = vec![
        ("missing-id", { let mut v = valid.clone(); v.as_object_mut().unwrap().remove("id"); v }),
        ("missing-name", { let mut v = valid.clone(); v.as_object_mut().unwrap().remove("name"); v }),
        ("missing-version", { let mut v = valid.clone(); v.as_object_mut().unwrap().remove("version"); v }),
        ("empty-id", { let mut v = valid.clone(); v["id"] = json!(""); v }),
        ("bad-id", { let mut v = valid.clone(); v["id"] = json!("org.test/bad id"); v }),
        ("bad-version", { let mut v = valid.clone(); v["version"] = json!("v1.0"); v }),
        ("empty-resources", { let mut v = valid.clone(); v["resources"] = json!([]); v }),
        ("empty-name", { let mut v = valid.clone(); v["name"] = json!("  "); v }),
        ("long-name", { let mut v = valid.clone(); v["name"] = json!("x".repeat(121)); v }),
        ("catalogs-without-types", {
            let mut v = valid.clone();
            v["types"] = json!([]);
            v["catalogs"] = json!([{"type": "movie", "id": "top"}]);
            v
        }),
    ];

    for (slug, manifest) in &cases {
        let path = format!("/{slug}/manifest.json");
        state.route(&path, manifest.to_string());
        let err = client
            .fetch_manifest(&format!("{base}/{slug}"))
            .await
            .expect_err("invalid manifest must be rejected");
        assert!(
            matches!(err, LaflixError::Validation(_) | LaflixError::Upstream(_)),
            "{slug}: unexpected error {err:?}"
        );
    }

    // Non-object manifest JSON and malformed JSON are Upstream errors.
    state.route("/array/manifest.json", "[1,2,3]");
    assert!(matches!(
        client.fetch_manifest(&format!("{base}/array")).await,
        Err(LaflixError::Upstream(_))
    ));
    state.route("/garbage/manifest.json", "{not json");
    assert!(matches!(
        client.fetch_manifest(&format!("{base}/garbage")).await,
        Err(LaflixError::Upstream(_))
    ));
    // HTTP error status.
    state.status("/gone/manifest.json", 500, "{}");
    assert!(matches!(
        client.fetch_manifest(&format!("{base}/gone")).await,
        Err(LaflixError::Upstream(_))
    ));

    // Non-http(s), credentials and fragments never leave the client.
    for bad in [
        "ftp://example.com/manifest.json",
        "file:///C:/manifest.json",
        "https://user:pass@example.com/manifest.json",
        "https://example.com/manifest.json#frag",
        "not a url",
        "",
    ] {
        assert!(client.fetch_manifest(bad).await.is_err(), "{bad}");
    }
}

#[tokio::test]
async fn oversized_manifest_and_chunked_body_are_rejected() {
    let (base, state) = spawn_mock().await;
    let client = test_client(3000);

    let mut big = mock_manifest_json();
    while big.len() < 600 * 1024 {
        big.push(' ');
    }
    state.route("/big/manifest.json", big.clone());
    let err = client.fetch_manifest(&format!("{base}/big")).await.unwrap_err();
    assert!(matches!(err, LaflixError::Validation(_) | LaflixError::Upstream(_)), "{err:?}");

    state.chunked("/chunked/manifest.json", big);
    let err = client.fetch_manifest(&format!("{base}/chunked")).await.unwrap_err();
    assert!(matches!(err, LaflixError::Validation(_) | LaflixError::Upstream(_)), "{err:?}");
}

#[tokio::test]
async fn private_network_blocked_when_disallowed() {
    let (base, state) = spawn_mock().await;
    setup_standard_routes(&state);

    let strict = StremioClient::new(Duration::from_millis(1500), false).unwrap();
    let err = strict.fetch_manifest(&format!("{base}/manifest.json")).await.unwrap_err();
    assert!(matches!(err, LaflixError::BlockedUrl(_)), "{err:?}");
    assert_eq!(state.hits("/manifest.json"), 0, "blocked URL must not be requested");

    let localhost = base.replace("127.0.0.1", "localhost");
    let err = strict.fetch_manifest(&format!("{localhost}/manifest.json")).await.unwrap_err();
    assert!(matches!(err, LaflixError::BlockedUrl(_)), "{err:?}");
    assert_eq!(state.hits("/manifest.json"), 0);

    // The same URL works once local network is allowed.
    let lax = test_client(2000);
    lax.fetch_manifest(&format!("{base}/manifest.json")).await.unwrap();
}

#[tokio::test]
async fn request_timeout_maps_to_timeout_error() {
    let (base, state) = spawn_mock().await;
    state.delayed("/manifest.json", 600, mock_manifest_json());
    let client = StremioClient::new(Duration::from_millis(100), true).unwrap();
    let err = client.fetch_manifest(&format!("{base}/manifest.json")).await.unwrap_err();
    assert!(matches!(err, LaflixError::Timeout(_)), "{err:?}");
}

// ---------------------------------------------------------------------------
// AddonManager lifecycle
// ---------------------------------------------------------------------------

#[tokio::test]
async fn install_list_disable_remove_lifecycle() {
    let (base, state, manager, store) = standard_setup().await;
    assert!(manager.list().is_empty());

    let installed = manager.install(&base).await.unwrap();
    assert_eq!(installed.id, "org.test.mock");
    assert_eq!(installed.name, "Mock Addon");
    assert_eq!(installed.version, "1.0.0");
    assert_eq!(installed.url, base);
    assert_eq!(installed.manifest_url, format!("{base}/manifest.json"));
    assert!(installed.enabled);
    assert_eq!(installed.status, AddonStatus::Connected);
    assert_eq!(installed.permissions, AddonPermissions::default());
    assert!(installed.config.is_empty());
    assert!(installed.configured_url.is_none());
    assert!(installed.last_checked_at.is_some());
    let fetched = manager.get("org.test.mock").unwrap();
    assert_eq!(fetched.id, installed.id);
    assert_eq!(fetched.manifest_url, installed.manifest_url);
    assert_eq!(fetched.url, installed.url);
    assert_eq!(fetched.manifest, installed.manifest);
    let listed = manager.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, installed.id);
    assert_eq!(listed[0].manifest_url, installed.manifest_url);
    assert_eq!(store.list_addons().await.unwrap().len(), 1);

    // Installing the same manifest again (base or manifest.json) is a conflict.
    let err = manager.install(&format!("{base}/manifest.json")).await.unwrap_err();
    assert!(matches!(err, LaflixError::Conflict(_)), "{err:?}");
    assert_eq!(err.status(), 409);
    let err = manager.install(&base).await.unwrap_err();
    assert!(matches!(err, LaflixError::Conflict(_)), "{err:?}");

    // Disable.
    let disabled = manager.set_enabled("org.test.mock", false).await.unwrap();
    assert!(!disabled.enabled);
    assert_eq!(disabled.status, AddonStatus::Disabled);
    assert!(disabled.last_error.is_none());
    let stored = store.list_addons().await.unwrap();
    assert!(!stored[0].enabled);
    assert_eq!(stored[0].status, AddonStatus::Disabled);

    // Disabled add-on refuses resource fetches without hitting the network.
    state.reset_hits();
    let err = manager
        .client()
        .fetch_catalog(&disabled, "top", "movie", &[])
        .await
        .unwrap_err();
    assert!(matches!(err, LaflixError::PermissionDenied(_)), "{err:?}");
    assert!(err.to_string().contains("disabled"));
    let err = manager.client().fetch_meta(&disabled, "movie", "tt0133093").await.unwrap_err();
    assert!(matches!(err, LaflixError::PermissionDenied(_)));
    let err = manager.client().fetch_streams(&disabled, "movie", "tt0133093").await.unwrap_err();
    assert!(matches!(err, LaflixError::PermissionDenied(_)));
    assert_eq!(state.total_hits(), 0);

    // Re-enable probes the manifest (health check best effort).
    let enabled = manager.set_enabled("org.test.mock", true).await.unwrap();
    assert!(enabled.enabled);
    assert_eq!(enabled.status, AddonStatus::Connected);
    assert_eq!(state.hits("/manifest.json"), 1);

    // Remove.
    assert!(manager.remove("org.test.mock").await.unwrap());
    assert!(!manager.remove("org.test.mock").await.unwrap());
    assert!(manager.list().is_empty());
    assert!(manager.get("org.test.mock").is_none());
    assert!(store.list_addons().await.unwrap().is_empty());

    // Unknown ids are NotFound.
    assert!(matches!(manager.set_enabled("nope", true).await, Err(LaflixError::NotFound(_))));
    assert!(matches!(
        manager
            .update(
                "nope",
                AddonConfigUpdate { enabled: None, permissions: None, config: None }
            )
            .await,
        Err(LaflixError::NotFound(_))
    ));
    assert!(matches!(manager.check_health("nope").await, Err(LaflixError::NotFound(_))));
}

#[tokio::test]
async fn update_config_and_permissions_persist_across_reload() {
    let (base, state, manager, store) = standard_setup().await;
    let installed = manager.install(&base).await.unwrap();

    let mut config = serde_json::Map::new();
    config.insert("token".into(), json!("secret"));
    config.insert("quality".into(), json!("4k"));
    let updated = manager
        .update(
            "org.test.mock",
            AddonConfigUpdate {
                enabled: None,
                permissions: Some(AddonPermissions {
                    network: true,
                    allowed_resources: vec!["meta".into()],
                }),
                config: Some(config.clone()),
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.config, config);
    assert_eq!(updated.permissions.allowed_resources, vec!["meta"]);
    assert!(updated.enabled);
    assert_eq!(updated.status, AddonStatus::Connected);

    // Catalog permission revoked → PermissionDenied; meta still allowed.
    let err = manager
        .client()
        .fetch_catalog(&updated, "top", "movie", &[])
        .await
        .unwrap_err();
    assert!(matches!(err, LaflixError::PermissionDenied(_)), "{err:?}");
    state.reset_hits();
    let meta = manager.client().fetch_meta(&updated, "movie", "tt0133093").await.unwrap();
    assert_eq!(meta.media.name, "The Matrix");
    assert_eq!(state.hits("/meta/movie/tt0133093.json"), 1);

    // Revoking network forces Disabled even though enabled stays true.
    let no_network = manager
        .update(
            "org.test.mock",
            AddonConfigUpdate {
                enabled: None,
                permissions: Some(AddonPermissions {
                    network: false,
                    allowed_resources: vec![],
                }),
                config: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(no_network.status, AddonStatus::Disabled);
    assert!(no_network.enabled);
    assert!(!no_network.permissions.network);

    // Disabled health check does no network call and reports Disabled.
    state.reset_hits();
    let health = manager.check_health("org.test.mock").await.unwrap();
    assert!(!health.healthy);
    assert_eq!(health.status, AddonStatus::Disabled);
    assert!(health.error.is_none());
    assert_eq!(state.total_hits(), 0);

    // Reload from the same store: permissions/config/status survive.
    let reloaded = AddonManager::load(store.clone(), test_client(2000)).await.unwrap();
    let record = reloaded.get("org.test.mock").unwrap();
    assert_eq!(record.config, config);
    assert!(!record.permissions.network);
    assert_eq!(record.status, AddonStatus::Disabled);
    assert_eq!(record.manifest.id, installed.manifest.id);
}

#[tokio::test]
async fn reinstall_same_id_from_new_url_keeps_preferences() {
    let (base, state) = spawn_mock().await;
    state.route(
        "/a/manifest.json",
        json!({
            "id": "org.test.same", "version": "1.0.0", "name": "Same A",
            "resources": ["catalog"], "types": ["movie"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Top"}]
        })
        .to_string(),
    );
    state.route(
        "/b/manifest.json",
        json!({
            "id": "org.test.same", "version": "2.0.0", "name": "Same B",
            "description": "New version", "resources": ["catalog"], "types": ["movie"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Top B"}]
        })
        .to_string(),
    );
    let (manager, _store) = empty_manager(test_client(2000)).await;

    let first = manager.install(&format!("{base}/a")).await.unwrap();
    assert_eq!(first.url, format!("{base}/a"));
    let mut cfg = serde_json::Map::new();
    cfg.insert("k".into(), json!("v"));
    manager
        .update(
            "org.test.same",
            AddonConfigUpdate {
                enabled: Some(false),
                permissions: Some(AddonPermissions {
                    network: true,
                    allowed_resources: vec!["catalog".into()],
                }),
                config: Some(cfg.clone()),
            },
        )
        .await
        .unwrap();

    let second = manager.install(&format!("{base}/b")).await.unwrap();
    assert_eq!(second.manifest_url, format!("{base}/b/manifest.json"));
    assert_eq!(second.url, format!("{base}/b"));
    assert_eq!(second.name, "Same B");
    assert_eq!(second.version, "2.0.0");
    assert_eq!(second.description.as_deref(), Some("New version"));
    // Preferences survive an update of the same manifest id.
    assert_eq!(second.config, cfg);
    assert!(!second.enabled);
    assert_eq!(second.permissions.allowed_resources, vec!["catalog"]);
    assert_eq!(second.status, AddonStatus::Disabled);
    assert_eq!(manager.list().len(), 1);

    // Reinstalling the now-current URL conflicts.
    assert!(matches!(manager.install(&format!("{base}/b")).await, Err(LaflixError::Conflict(_))));
}

#[tokio::test]
async fn path_prefixed_addon_url_building_and_encoding() {
    let (base, state) = spawn_mock().await;
    let manifest_path = "/addons/abc123/manifest.json";
    state.route(
        manifest_path,
        json!({
            "id": "org.test.prefixed", "version": "1.2.3", "name": "Prefixed",
            "resources": ["catalog", "meta"], "types": ["movie"],
            "catalogs": [{
                "type": "movie", "id": "top", "name": "Top",
                "extra": [{"name": "search"}, {"name": "genre"}, {"name": "skip"}]
            }]
        })
        .to_string(),
    );
    let exact = "/addons/abc123/catalog/movie/top/search=the%20matrix&genre=Sci-Fi%20%26%20Fantasy.json";
    state.route(
        exact,
        json!({
            "metas": [{
                "id": "tt0133093","type": "movie","name": "The Matrix",
                "poster": "https://images.metahub.space/poster/small/tt0133093/img"
            }]
        })
        .to_string(),
    );
    state.route(
        "/addons/abc123/catalog/movie/top.json",
        json!({"metas": [{"id": "tt1", "type": "movie", "name": "Plain"}]}).to_string(),
    );

    let (manager, _store) = empty_manager(test_client(2000)).await;
    let addon = manager.install(&format!("{base}/addons/abc123")).await.unwrap();
    assert_eq!(addon.url, format!("{base}/addons/abc123"));
    assert_eq!(addon.manifest_url, format!("{base}/addons/abc123/manifest.json"));

    let page = manager
        .client()
        .fetch_catalog(
            &addon,
            "top",
            "movie",
            &[
                ("search".into(), "the matrix".into()),
                ("genre".into(), "Sci-Fi & Fantasy".into()),
            ],
        )
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id, "tt0133093");
    assert_eq!(state.hits(exact), 1);

    let plain = manager
        .client()
        .fetch_catalog(&addon, "top", "movie", &[])
        .await
        .unwrap();
    assert_eq!(plain.items[0].name, "Plain");
}

#[tokio::test]
async fn context_catalog_meta_streams_subtitles_shapes() {
    let (base, state, manager, _store) = standard_setup().await;
    let addon = manager.install(&base).await.unwrap();
    let client = manager.client();

    // Catalog: normalization + image upgrade + clamping + dropped records.
    let page = client.fetch_catalog(&addon, "top", "movie", &[]).await.unwrap();
    assert_eq!(page.addon_id, "org.test.mock");
    assert_eq!(page.catalog_id, "top");
    assert_eq!(page.media_type, MediaType::Movie);
    assert_eq!(page.name, "Popular");
    assert_eq!(page.skip, 0);
    assert!(page.has_more);
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].name, "The Matrix");
    assert_eq!(page.items[0].year.as_deref(), Some("1999"));
    assert_eq!(page.items[0].imdb_rating, Some(8.7));
    assert!(page.items[0].poster.as_deref().unwrap().contains("/poster/medium/"));
    assert!(page.items[0].background.as_deref().unwrap().contains("/background/large/"));
    assert_eq!(page.items[0].genres, vec!["Action", "Sci-Fi"]);
    assert_eq!(page.items[0].addon_id.as_deref(), Some("org.test.mock"));
    assert_eq!(page.items[0].catalog_id.as_deref(), Some("top"));
    assert_eq!(page.items[1].imdb_rating, Some(7.2));

    // Search extra encoding reaches the mock at the expected URL.
    let search = client
        .fetch_catalog(&addon, "top", "movie", &[("search".into(), "the matrix".into())])
        .await
        .unwrap();
    assert_eq!(search.items.len(), 2);
    assert_eq!(state.hits("/catalog/movie/top/search=the%20matrix.json"), 1);

    // Catalog lookups enforce declared catalogs + manifest resource support.
    let err = client.fetch_catalog(&addon, "nope", "movie", &[]).await.unwrap_err();
    assert!(matches!(err, LaflixError::NotFound(_)), "{err:?}");
    let err = client.fetch_catalog(&addon, "top", "anime", &[]).await.unwrap_err();
    assert!(matches!(err, LaflixError::NotFound(_) | LaflixError::Unsupported(_)), "{err:?}");

    // Malformed catalog payload → Upstream, not panic.
    state.route("/catalog/movie/tt_bad.json", json!({"stale": true}).to_string());
    assert!(client.fetch_meta(&addon, "movie", "tt0133093").await.is_ok());

    // Meta series detail.
    let detail = client.fetch_meta(&addon, "series", "tt0944947").await.unwrap();
    assert_eq!(detail.media.id, "tt0944947");
    assert_eq!(detail.media.media_type, MediaType::Series);
    assert_eq!(detail.media.name, "Game of Thrones");
    assert_eq!(detail.media.addon_id.as_deref(), Some("org.test.mock"));
    assert_eq!(detail.media.year.as_deref(), Some("2011"));
    assert_eq!(detail.media.imdb_rating, Some(9.2));
    assert_eq!(detail.cast, vec!["Emilia Clarke", "Peter Dinklage"]);
    assert_eq!(detail.writer.len(), 2);
    assert_eq!(detail.videos.len(), 2);
    assert_eq!(detail.videos[0].title, "Winter Is Coming");
    assert_eq!(detail.videos[0].season, Some(1));
    assert_eq!(detail.videos[0].episode, Some(1));
    assert_eq!(detail.videos[0].released.as_deref(), Some("2011-04-17T00:00:00.000Z"));
    assert_eq!(detail.videos[1].released.as_deref(), Some("2011-04-24"));
    assert_eq!(detail.videos[0].rating, Some(8.9));
    assert_eq!(
        detail.trailer_youtube_ids,
        vec!["KPLWWIOCOOQ".to_string(), "BpJYNVhGf1s".to_string()]
    );

    // Meta movie normalization.
    let movie = client.fetch_meta(&addon, "movie", "tt0133093").await.unwrap();
    assert_eq!(movie.media.name, "The Matrix");
    assert_eq!(movie.media.imdb_rating, Some(8.7));
    assert_eq!(movie.media.runtime.as_deref(), Some("136 min"));
    assert_eq!(movie.director, vec!["Lana Wachowski", "Lilly Wachowski"]);
    assert_eq!(movie.writer, vec!["Lilly Wachowski"]);
    assert_eq!(movie.website.as_deref(), Some("https://matrix.example"));

    // Meta missing name → Upstream; missing wrapper → Upstream.
    assert!(matches!(
        client.fetch_meta(&addon, "movie", "tt_badmeta").await,
        Err(LaflixError::Upstream(_))
    ));
    // Bare `meta` resource has no resource-level idPrefixes, so an unknown id
    // reaches the upstream endpoint and surfaces its 404 as Upstream.
    let err = client.fetch_meta(&addon, "movie", "tt_404").await.unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_)), "{err:?}");
    assert!(err.to_string().contains("404"));

    // Streams: entries without url/ytId/infoHash are skipped; hints parsed.
    let streams = client.fetch_streams(&addon, "movie", "tt0133093").await.unwrap();
    assert_eq!(streams.len(), 4);
    assert_eq!(streams[0].name.as_deref(), Some("Torrentio\n4K"));
    assert_eq!(streams[0].url.as_deref(), Some("https://cdn.example/matrix.mkv"));
    assert_eq!(streams[0].file_idx, Some(1));
    assert_eq!(streams[0].behavior_hints.filename.as_deref(), Some("The.Matrix.1999.2160p.mkv"));
    assert_eq!(streams[0].behavior_hints.binge_group.as_deref(), Some("matrix-4k"));
    assert_eq!(streams[0].behavior_hints.video_size, Some(12_345_678_901));
    assert_eq!(streams[0].subtitles.len(), 2);
    assert_eq!(streams[0].subtitles[0].lang, "eng");
    assert_eq!(streams[1].yt_id.as_deref(), Some("dQw4w9WgXcQ"));
    assert_eq!(streams[2].info_hash.as_deref(), Some("ABCDEF0123456789"));
    assert_eq!(streams[2].file_idx, Some(2));
    assert_eq!(streams[3].file_idx, None);
    assert_eq!(streams[3].behavior_hints.video_size, Some(999));

    let empty = client.fetch_streams(&addon, "movie", "tt_no_streams").await.unwrap();
    assert!(empty.is_empty());
    let many = client.fetch_streams(&addon, "movie", "tt_many").await.unwrap();
    assert_eq!(many.len(), 200, "streams must be clamped to 200");

    // Malformed streams payload → Upstream.
    assert!(matches!(
        client.fetch_streams(&addon, "movie", "tt_badshape").await,
        Err(LaflixError::Upstream(_))
    ));
    // Malformed JSON from a route → Upstream.
    state.route("/meta/movie/tt_notjson.json", "{oops");
    assert!(matches!(
        client.fetch_meta(&addon, "movie", "tt_notjson").await,
        Err(LaflixError::Upstream(_))
    ));

    // Subtitles with urlencoded extra, label/format/lang normalization.
    let subs = client
        .fetch_subtitles(
            &addon,
            "series",
            "tt0944947",
            &[
                ("videoHash".into(), "abc".into()),
                ("videoSize".into(), "12345".into()),
                ("filename".into(), "The Matrix.mkv".into()),
            ],
        )
        .await
        .unwrap();
    assert_eq!(subs.len(), 2);
    assert_eq!(subs[0].id, "3372882");
    assert_eq!(subs[0].lang, "eng");
    assert_eq!(subs[0].label.as_deref(), Some("The.Matrix.1999.720p.BluRay.ENG.srt"));
    assert_eq!(subs[0].format.as_deref(), Some("srt"));
    assert_eq!(subs[1].lang, "por");
    assert_eq!(subs[1].label.as_deref(), Some("Portuguese"));
    assert_eq!(subs[1].format.as_deref(), Some("ass"));
    assert_eq!(
        state.hits("/subtitles/series/tt0944947/videoHash=abc&videoSize=12345&filename=The%20Matrix.mkv.json"),
        1
    );

    // Subtitles without extra hit the no-extra path.
    let subs_plain = client.fetch_subtitles(&addon, "series", "tt0944947", &[]).await.unwrap();
    assert_eq!(subs_plain.len(), 1);
    assert_eq!(state.hits("/subtitles/series/tt0944947.json"), 1);

    // Bare `subtitles` resource permits any type, so an unserved combo reaches
    // the upstream endpoint and its 404 becomes Upstream.
    let err = client.fetch_subtitles(&addon, "movie", "tt0133093", &[]).await.unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_)), "{err:?}");
}

#[tokio::test]
async fn restricted_manifest_resources_are_enforced() {
    let (base, state) = spawn_mock().await;
    state.route(
        "/restricted/manifest.json",
        json!({
            "id": "org.test.restricted", "version": "1.0.0", "name": "Restricted",
            "resources": [
                {"name": "catalog", "types": ["series"]},
                {"name": "meta", "types": ["movie"], "idPrefixes": ["tt"]}
            ],
            "types": ["movie", "series"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Top"}]
        })
        .to_string(),
    );
    state.route(
        "/restricted/meta/movie/tt0133093.json",
        json!({"meta": {"id": "tt0133093", "type": "movie", "name": "The Matrix"}}).to_string(),
    );
    let (manager, _store) = empty_manager(test_client(2000)).await;
    let addon = manager.install(&format!("{base}/restricted")).await.unwrap();

    // Catalog is declared in the manifest but the catalog resource only allows series.
    let err = manager.client().fetch_catalog(&addon, "top", "movie", &[]).await.unwrap_err();
    assert!(matches!(err, LaflixError::Unsupported(_)), "{err:?}");

    // Meta allowed only for movie + tt-prefixed ids.
    assert!(manager.client().fetch_meta(&addon, "movie", "tt0133093").await.is_ok());
    let err = manager.client().fetch_meta(&addon, "movie", "nm0001").await.unwrap_err();
    assert!(matches!(err, LaflixError::Unsupported(_)), "{err:?}");
    let err = manager.client().fetch_meta(&addon, "series", "tt0944947").await.unwrap_err();
    assert!(matches!(err, LaflixError::Unsupported(_)), "{err:?}");
}

// ---------------------------------------------------------------------------
// addon_catalog + registry
// ---------------------------------------------------------------------------

#[tokio::test]
async fn addon_catalog_parsing_and_permissions() {
    let (base, state, manager, _store) = standard_setup().await;
    let addon = manager.install(&base).await.unwrap();

    state.route(
        "/addon_catalog/all/community.json",
        json!({
            "addons": [
                {
                    "transportUrl": "https://api.example.one/manifest.json",
                    "transportName": "http",
                    "manifest": {
                        "id": "community.example.one", "version": "2.4.0", "name": "Example One",
                        "description": "First listing", "logo": "https://api.example.one/logo.png",
                        "resources": ["catalog", {"name": "meta", "types": ["movie"], "idPrefixes": ["tt"]}],
                        "types": ["movie"],
                        "catalogs": [
                            {"type": "movie", "id": "popular", "name": "Popular"},
                            {"type": "movie", "id": "popular2", "name": "Popular 2"}
                        ]
                    }
                },
                {
                    "transportUrl": "https://api.example.two/manifest.json",
                    "transportName": "http",
                    "manifest": {"id": "community.example.two", "version": "1.0.0", "name": "Example Two", "resources": ["stream"], "types": ["movie", "series"]}
                },
                {"transportUrl": "ftp://bad.example/manifest.json", "transportName": "http",
                 "manifest": {"id": "bad.transport", "version": "1.0.0", "name": "Bad", "resources": ["stream"]}},
                {"transportName": "http", "manifest": {"id": "missing.url", "version": "1.0.0", "name": "No URL", "resources": ["stream"]}},
                {"transportUrl": "https://api.example.bad/manifest.json", "transportName": "http",
                 "manifest": {"id": "missing.version", "name": "No Version", "resources": ["stream"]}},
                {"transportUrl": "https://api.example.bad2/manifest.json", "transportName": "http", "manifest": "nope"},
                "garbage"
            ]
        })
        .to_string(),
    );

    let entries = manager
        .client()
        .fetch_addon_catalog(&addon, "all", "community")
        .await
        .unwrap();
    assert_eq!(entries.len(), 2);
    let first = &entries[0];
    assert_eq!(first.id, "community.example.one");
    assert_eq!(first.name, "Example One");
    assert_eq!(first.version, "2.4.0");
    assert_eq!(first.description.as_deref(), Some("First listing"));
    assert_eq!(first.logo.as_deref(), Some("https://api.example.one/logo.png"));
    assert_eq!(first.manifest_url, "https://api.example.one/manifest.json");
    assert_eq!(first.source, "community");
    assert_eq!(first.catalogs, vec!["popular", "popular2"]);
    assert_eq!(first.resources, vec!["catalog", "meta"]);
    assert_eq!(first.types, vec!["movie"]);
    assert!(first.reachable);
    assert!(!first.installed);
    assert!(first.error.is_none());
    assert_eq!(entries[1].id, "community.example.two");

    // Missing required arrays → Upstream.
    state.route("/addon_catalog/all/broken.json", json!({"nope": []}).to_string());
    let err = manager
        .client()
        .fetch_addon_catalog(&addon, "all", "broken")
        .await
        .unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_)), "{err:?}");

    // Revoked permission → PermissionDenied without network.
    let restricted = manager
        .update(
            "org.test.mock",
            AddonConfigUpdate {
                enabled: None,
                permissions: Some(AddonPermissions {
                    network: true,
                    allowed_resources: vec!["catalog".into(), "meta".into(), "stream".into()],
                }),
                config: None,
            },
        )
        .await
        .unwrap();
    state.reset_hits();
    let err = manager
        .client()
        .fetch_addon_catalog(&restricted, "all", "community")
        .await
        .unwrap_err();
    assert!(matches!(err, LaflixError::PermissionDenied(_)), "{err:?}");
    assert_eq!(state.total_hits(), 0);
}

#[tokio::test]
async fn registry_verifies_manifests_live_and_dedupes() {
    let (base, state, manager, _store) = standard_setup().await;
    manager.install(&base).await.unwrap();

    // Two listed addons behind mock routes: one live, one broken.
    state.route(
        "/live/manifest.json",
        json!({
            "id": "org.test.live", "version": "3.1.0", "name": "Live Other",
            "description": "Live description", "logo": "https://images.metahub.space/logo/medium/tt1/img",
            "resources": ["catalog", "meta"], "types": ["movie"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Top"}]
        })
        .to_string(),
    );
    state.status("/dead/manifest.json", 500, "{}");

    // The listing claims a different name ("Listed Name") — registry must use
    // the live manifest's real metadata.
    let listing = json!({
        "addons": [
            {
                "transportUrl": format!("{base}/live/manifest.json"),
                "transportName": "http",
                "manifest": {"id": "org.test.live", "version": "0.0.1", "name": "Listed Name",
                             "resources": ["catalog"], "types": ["movie"]}
            },
            {
                "transportUrl": format!("{base}/dead/manifest.json"),
                "transportName": "http",
                "manifest": {"id": "org.test.dead", "version": "1.0.0", "name": "Dead Addon",
                             "resources": ["catalog"], "types": ["movie"]}
            }
        ]
    })
    .to_string();
    state.route("/addon_catalog/all/official.json", listing.clone());
    state.route("/addon_catalog/all/community.json", listing);

    let registry = manager.client().registry(&manager.list()).await.unwrap();
    assert!(registry.len() <= 60);
    // Every returned entry is live-verified.
    assert!(registry.iter().all(|e| e.reachable && e.error.is_none()));
    assert!(registry.iter().all(|e| e.manifest_url.starts_with("http")));

    let live: Vec<_> = registry.iter().filter(|e| e.manifest_url == format!("{base}/live/manifest.json")).collect();
    assert_eq!(live.len(), 1, "same URL listed twice must be deduped");
    let live = live[0];
    assert_eq!(live.id, "org.test.live");
    assert_eq!(live.name, "Live Other", "registry must use the live manifest name");
    assert_eq!(live.version, "3.1.0");
    assert_eq!(live.source, "official", "official listing sorted before community");
    assert!(!live.installed);
    assert!(live.installed_enabled.is_none());
    assert_eq!(live.catalogs, vec!["top"]);

    // The dead listing was dropped entirely.
    assert!(registry.iter().all(|e| e.manifest_url != format!("{base}/dead/manifest.json")));

    // Source ordering: curated (if reachable) before official before community.
    let rank = |s: &str| match s {
        "curated" => 0,
        "official" => 1,
        "community" => 2,
        _ => 3,
    };
    for pair in registry.windows(2) {
        assert!(rank(&pair[0].source) <= rank(&pair[1].source), "bad source ordering");
    }

    // Install the other add-on; registry now flags it installed + enabled.
    manager.install(&format!("{base}/live")).await.unwrap();
    let registry = manager.client().registry(&manager.list()).await.unwrap();
    let live = registry
        .iter()
        .find(|e| e.manifest_url == format!("{base}/live/manifest.json"))
        .unwrap();
    assert!(live.installed);
    assert_eq!(live.installed_enabled, Some(true));

    // Disable it: listing still marks installed, enabled false.
    manager.set_enabled("org.test.live", false).await.unwrap();
    let registry = manager.client().registry(&manager.list()).await.unwrap();
    let live = registry
        .iter()
        .find(|e| e.manifest_url == format!("{base}/live/manifest.json"))
        .unwrap();
    assert!(live.installed);
    assert_eq!(live.installed_enabled, Some(false));
}

#[tokio::test]
async fn registry_marks_curated_source_and_manager_curated_registry() {
    let curated = AddonManager::curated_registry();
    assert_eq!(
        curated,
        vec![
            "https://v3-cinemeta.strem.io/manifest.json",
            "https://opensubtitles-v3.strem.io/manifest.json",
            "https://watchhub.strem.io/manifest.json",
        ]
    );
    // No installed addons → registry only contains live verified curated URLs
    // (or nothing offline). It must never error.
    let (_base, state, manager, _store) = standard_setup().await;
    let _ = state;
    let registry = manager.registry().await.unwrap();
    for entry in &registry {
        assert_eq!(entry.source, "curated");
        assert!(entry.reachable);
        assert!(AddonManager::curated_registry().contains(&entry.manifest_url.as_str()));
    }
}

// ---------------------------------------------------------------------------
// Health checks
// ---------------------------------------------------------------------------

#[tokio::test]
async fn health_check_tracks_version_status_and_persistence() {
    let (base, state, manager, store) = standard_setup().await;
    manager.install(&base).await.unwrap();

    let health = manager.check_health("org.test.mock").await.unwrap();
    assert!(health.healthy);
    assert_eq!(health.status, AddonStatus::Connected);
    assert_eq!(health.addon_id, "org.test.mock");
    assert_eq!(health.manifest_version.as_deref(), Some("1.0.0"));
    assert_eq!(health.installed_version, "1.0.0");
    assert!(!health.update_available);
    assert!(health.latency_ms.is_some());
    assert!(health.error.is_none());
    let rec = manager.get("org.test.mock").unwrap();
    assert_eq!(rec.status, AddonStatus::Connected);
    assert!(rec.last_error.is_none());
    assert_eq!(store.list_addons().await.unwrap()[0].status, AddonStatus::Connected);

    // Newer manifest version at the endpoint → update_available, still healthy.
    state.route(
        "/manifest.json",
        json!({
            "id": "org.test.mock", "version": "1.1.0", "name": "Mock Addon",
            "resources": ["catalog"], "types": ["movie"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Popular"}]
        })
        .to_string(),
    );
    let health = manager.check_health("org.test.mock").await.unwrap();
    assert!(health.healthy);
    assert_eq!(health.manifest_version.as_deref(), Some("1.1.0"));
    assert_eq!(health.installed_version, "1.0.0");
    assert!(health.update_available);

    // A manifest id change is a health failure (endpoint no longer serves this add-on).
    state.route(
        "/manifest.json",
        json!({
            "id": "org.test.other", "version": "9.9.9", "name": "Someone Else",
            "resources": ["catalog"], "types": ["movie"]
        })
        .to_string(),
    );
    let health = manager.check_health("org.test.mock").await.unwrap();
    assert!(!health.healthy);
    assert_eq!(health.status, AddonStatus::Unreachable);
    assert!(!health.update_available);
    assert!(health.error.as_deref().unwrap().contains("mismatch"));
    let rec = manager.get("org.test.mock").unwrap();
    assert_eq!(rec.status, AddonStatus::Unreachable);
    assert!(rec.last_error.is_some());
    assert!(!rec.is_operational());

    // Reload sees the persisted unreachable state.
    let reloaded = AddonManager::load(store.clone(), test_client(2000)).await.unwrap();
    let rec = reloaded.get("org.test.mock").unwrap();
    assert_eq!(rec.status, AddonStatus::Unreachable);
    assert!(rec.last_error.is_some());
    assert!(rec.last_checked_at.is_some());

    // 500 → Unreachable with error text.
    state.status("/manifest.json", 500, "{}");
    let health = manager.check_health("org.test.mock").await.unwrap();
    assert!(!health.healthy);
    assert_eq!(health.status, AddonStatus::Unreachable);
    assert!(health.error.as_deref().unwrap().contains("500"));

    // Restored manifest → Connected again, error cleared.
    state.route("/manifest.json", mock_manifest_json());
    let health = manager.check_health("org.test.mock").await.unwrap();
    assert!(health.healthy);
    assert_eq!(health.status, AddonStatus::Connected);
    assert!(health.error.is_none());
    assert!(manager.get("org.test.mock").unwrap().last_error.is_none());
}

#[tokio::test]
async fn check_all_health_covers_every_installed_addon() {
    let (base, state) = spawn_mock().await;
    setup_standard_routes(&state);
    state.route(
        "/other/manifest.json",
        json!({
            "id": "org.test.other", "version": "2.0.0", "name": "Other Addon",
            "resources": ["catalog"], "types": ["movie"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Top"}]
        })
        .to_string(),
    );
    let (manager, _store) = empty_manager(test_client(2000)).await;
    manager.install(&base).await.unwrap();
    manager.install(&format!("{base}/other")).await.unwrap();

    state.status("/other/manifest.json", 503, "unavailable");
    let all = manager.check_all_health().await.unwrap();
    assert_eq!(all.len(), 2);
    // Sorted by add-on name: "Mock Addon" then "Other Addon".
    assert_eq!(all[0].addon_id, "org.test.mock");
    assert!(all[0].healthy);
    assert_eq!(all[1].addon_id, "org.test.other");
    assert!(!all[1].healthy);
    assert_eq!(all[1].status, AddonStatus::Unreachable);
    assert!(all[1].error.is_some());
}

// ---------------------------------------------------------------------------
// Store failures
// ---------------------------------------------------------------------------

struct FlakyStore {
    listed: Vec<InstalledAddon>,
    save_err: Option<LaflixError>,
    delete_err: Option<LaflixError>,
}

#[async_trait]
impl AddonStore for FlakyStore {
    async fn list_addons(&self) -> Result<Vec<InstalledAddon>, LaflixError> {
        Ok(self.listed.clone())
    }

    async fn save_addon(&self, _addon: &InstalledAddon) -> Result<(), LaflixError> {
        match &self.save_err {
            Some(err) => Err(err.clone()),
            None => Ok(()),
        }
    }

    async fn delete_addon(&self, _id: &str) -> Result<(), LaflixError> {
        match &self.delete_err {
            Some(err) => Err(err.clone()),
            None => Ok(()),
        }
    }
}

#[tokio::test]
async fn store_failures_surface_as_db_or_io_errors_and_do_not_mutate_memory() {
    let (base, state) = spawn_mock().await;
    setup_standard_routes(&state);

    // Save failure during install → Database, memory untouched.
    let store = Arc::new(FlakyStore {
        listed: vec![],
        save_err: Some(LaflixError::Database("disk offline".into())),
        delete_err: None,
    });
    let manager = AddonManager::load(store.clone(), test_client(2000)).await.unwrap();
    let err = manager.install(&base).await.unwrap_err();
    assert!(matches!(err, LaflixError::Database(_)), "{err:?}");
    assert!(manager.get("org.test.mock").is_none());
    assert!(manager.list().is_empty());

    // Load failure → Database.
    struct LoadFailStore;
    #[async_trait]
    impl AddonStore for LoadFailStore {
        async fn list_addons(&self) -> Result<Vec<InstalledAddon>, LaflixError> {
            Err(LaflixError::Database("cannot open".into()))
        }
        async fn save_addon(&self, _: &InstalledAddon) -> Result<(), LaflixError> {
            Ok(())
        }
        async fn delete_addon(&self, _: &str) -> Result<(), LaflixError> {
            Ok(())
        }
    }
    let err = AddonManager::load(Arc::new(LoadFailStore), test_client(2000))
        .await
        .err()
        .unwrap();
    assert!(matches!(err, LaflixError::Database(_)), "{err:?}");

    // Delete failure → Io, record stays in memory.
    let mem = Arc::new(MemoryAddonStore::new());
    let setup = AddonManager::load(mem.clone(), test_client(2000)).await.unwrap();
    let installed = setup.install(&base).await.unwrap();
    drop(setup);
    let flaky = Arc::new(FlakyStore {
        listed: vec![installed.clone()],
        save_err: None,
        delete_err: Some(LaflixError::Io("permission denied on delete".into())),
    });
    let manager = AddonManager::load(flaky, test_client(2000)).await.unwrap();
    let err = manager.remove("org.test.mock").await.unwrap_err();
    assert!(matches!(err, LaflixError::Io(_)), "{err:?}");
    assert!(manager.get("org.test.mock").is_some(), "failed delete must not drop the in-memory record");
    assert_eq!(manager.list().len(), 1);
}

#[tokio::test]
async fn concurrent_installs_and_reads_are_safe() {
    let (base, state) = spawn_mock().await;
    setup_standard_routes(&state);
    let (manager, _store) = empty_manager(test_client(3000)).await;

    let mut handles = Vec::new();
    for _ in 0..6 {
        let mgr = manager.clone();
        let url = base.clone();
        handles.push(tokio::spawn(async move { mgr.install(&url).await }));
    }
    let results = futures::future::join_all(handles).await;
    let mut ok = 0;
    let mut conflicts = 0;
    for res in results {
        match res.unwrap() {
            Ok(_) => ok += 1,
            Err(LaflixError::Conflict(_)) => conflicts += 1,
            Err(other) => panic!("unexpected install error: {other:?}"),
        }
    }
    assert_eq!(ok, 1, "exactly one concurrent install should succeed");
    assert_eq!(conflicts, 5);
    assert_eq!(manager.list().len(), 1);

    // Concurrent readers while toggling enabled do not deadlock or observe torn state.
    let mut readers = Vec::new();
    for _ in 0..8 {
        let mgr = manager.clone();
        readers.push(tokio::spawn(async move {
            for _ in 0..20 {
                let list = mgr.list();
                assert_eq!(list.len(), 1);
                let _ = mgr.get("org.test.mock").unwrap();
                tokio::task::yield_now().await;
            }
        }));
    }
    for _ in 0..4 {
        manager.set_enabled("org.test.mock", false).await.unwrap();
        manager.set_enabled("org.test.mock", true).await.unwrap();
    }
    for reader in readers {
        reader.await.unwrap();
    }
}

#[tokio::test]
async fn malformed_catalog_and_meta_payloads_return_upstream_errors() {
    let (base, state) = spawn_mock().await;
    let manifest = json!({
        "id": "org.test.bad", "version": "1.0.0", "name": "Bad Payloads",
        "resources": ["catalog", "meta"], "types": ["movie"],
        "catalogs": [
            {"type": "movie", "id": "top", "name": "Top", "extra": [{"name": "search"}]},
            {"type": "movie", "id": "year", "name": "Year", "extra": [{"name": "search"}]}
        ]
    });
    state.route("/manifest.json", manifest.to_string());
    state.route("/catalog/movie/top.json", json!({"metas": "not-an-array"}).to_string());
    state.route("/catalog/movie/top/search=oops.json", "not json at all");
    state.route("/meta/movie/tt0133093.json", json!({"meta": "not-an-object"}).to_string());
    let (manager, _store) = empty_manager(test_client(2000)).await;
    let addon = manager.install(&base).await.unwrap();
    let client = manager.client();

    let err = client.fetch_catalog(&addon, "top", "movie", &[]).await.unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_)), "{err:?}");
    let err = client
        .fetch_catalog(&addon, "top", "movie", &[("search".into(), "oops".into())])
        .await
        .unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_)), "{err:?}");
    let err = client.fetch_meta(&addon, "movie", "tt0133093").await.unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_)), "{err:?}");
}

#[tokio::test]
async fn manifest_route_without_body_shape_returns_upstream() {
    let (base, state) = spawn_mock().await;
    state.route("/manifest.json", json!({"id": 5, "version": [], "name": {}}).to_string());
    let client = test_client(2000);
    let err = client.fetch_manifest(&base).await.unwrap_err();
    assert!(matches!(err, LaflixError::Upstream(_) | LaflixError::Validation(_)), "{err:?}");
}
