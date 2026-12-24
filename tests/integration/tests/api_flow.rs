//! Black-box API integration tests.
//!
//! A mock Stremio-compatible add-on is served on loopback and the full local
//! API (Axum router + SQLite + add-on manager + metadata cache + resolver +
//! torrent engine) runs against a temporary data directory. No external
//! network access is required.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use http_body_util::BodyExt;
use laflix_api::{build_router, AppState};
use laflix_core::{AppPaths, Settings};
use laflix_database::Database;
use serde_json::{json, Value};
use tower::ServiceExt;

const TOKEN: &str = "integration-test-token-0123456789abcdef";

struct Harness {
    app: Router,
    state: AppState,
    addon_base: String,
    _tmp: tempfile::TempDir,
}

async fn spawn_mock_addon() -> (String, tokio::task::JoinHandle<()>) {
    let manifest = json!({
        "id": "org.test.mock",
        "version": "1.2.3",
        "name": "MockFlix",
        "description": "Deterministic mock add-on for LAFLIX integration tests",
        "logo": "https://mock.example.test/logo.png",
        "resources": ["catalog", "meta", "stream", "subtitles"],
        "types": ["movie"],
        "idPrefixes": ["tt"],
        "catalogs": [{
            "type": "movie",
            "id": "top",
            "name": "Popular",
            "extra": [
                { "name": "search" },
                { "name": "genre", "options": ["Action", "Drama"] },
                { "name": "skip" }
            ]
        }]
    });

    let app = Router::new()
        .route("/manifest.json", get(move || async move { Json(manifest.clone()) }))
        .route(
            "/catalog/movie/top.json",
            get(|| async {
                Json(json!({
                    "metas": [{
                        "id": "tt1000001",
                        "type": "movie",
                        "name": "The Test Movie",
                        "poster": "https://images.example.test/poster/medium/tt1000001.jpg",
                        "background": "https://images.example.test/background/large/tt1000001.jpg",
                        "releaseInfo": "2024",
                        "imdbRating": "7.8",
                        "genres": ["Action", "Drama"],
                        "description": "A movie that exists only inside the integration test.",
                        "runtime": "120 min"
                    }]
                }))
            }),
        )
        .route(
            "/catalog/movie/top/{extra}",
            get(|axum::extract::Path(extra): axum::extract::Path<String>| async move {
                if extra.starts_with("search=") {
                    Json(json!({
                        "metas": [{
                            "id": "tt1000002",
                            "type": "movie",
                            "name": "Echo in the Machine",
                            "poster": "https://images.example.test/poster/medium/tt1000002.jpg",
                            "releaseInfo": "2023",
                            "imdbRating": "6.5",
                            "genres": ["Drama"]
                        }]
                    }))
                } else {
                    Json(json!({ "metas": [] }))
                }
            }),
        )
        .route(
            "/meta/movie/tt1000001.json",
            get(|| async {
                Json(json!({
                    "meta": {
                        "id": "tt1000001",
                        "type": "movie",
                        "name": "The Test Movie",
                        "poster": "https://images.example.test/poster/medium/tt1000001.jpg",
                        "background": "https://images.example.test/background/large/tt1000001.jpg",
                        "logo": "https://images.example.test/logo/tt1000001.png",
                        "description": "A movie that exists only inside the integration test.",
                        "releaseInfo": "2024",
                        "imdbRating": "7.8",
                        "runtime": "120 min",
                        "genres": ["Action", "Drama"],
                        "cast": ["Ada Lovelace", "Grace Hopper"],
                        "director": ["Alan Turing"],
                        "videos": []
                    }
                }))
            }),
        )
        .route(
            "/stream/movie/tt1000001.json",
            get(|| async {
                Json(json!({
                    "streams": [{
                        "name": "MockFlix",
                        "title": "Mock 1080p\n💾 1.5 GB 👤 42",
                        "url": "https://cdn.example.test/video.mp4",
                        "behaviorHints": {
                            "filename": "the-test-movie-1080p.mp4",
                            "videoSize": 1610612736u64
                        }
                    }]
                }))
            }),
        )
        .route(
            "/subtitles/movie/tt1000001.json",
            get(|| async {
                Json(json!({
                    "subtitles": [{
                        "id": "sub-1",
                        "url": "https://subs.example.test/en.srt",
                        "lang": "en",
                        "label": "English"
                    }]
                }))
            }),
        );

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), handle)
}

/// The AES key file must be created on first start (0600 on Unix).
fn state_key_file_exists(h: &Harness) -> bool {
    h.state.paths.secret_key_path.is_file()
}

async fn setup() -> Harness {
    let tmp = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_roots(tmp.path().join("data"), tmp.path().join("cache"));
    paths.ensure().unwrap();

    // Allow loopback add-ons for the mock server and shorten the timeout.
    {
        let db = Database::connect(&paths.db_path).await.unwrap();
        let mut settings = Settings::default();
        settings.addons.allow_local_network_addons = true;
        settings.streaming.addon_timeout_seconds = 5;
        db.save_settings(&settings).await.unwrap();
        db.close().await;
    }

    let (addon_base, _mock_handle) = spawn_mock_addon().await;
    let state = AppState::initialize(paths, TOKEN.to_string()).await.unwrap();
    let app = build_router(state.clone());
    Harness {
        app,
        state,
        addon_base,
        _tmp: tmp,
    }
}

impl Harness {
    async fn call(&self, method: Method, uri: &str, token: Option<&str>, body: Option<Value>) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = if let Some(body) = body {
            builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&body).unwrap()))
                .unwrap()
        } else {
            builder.body(Body::empty()).unwrap()
        };
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, value)
    }

    async fn get(&self, uri: &str) -> (StatusCode, Value) {
        self.call(Method::GET, uri, Some(TOKEN), None).await
    }
    async fn post(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, uri, Some(TOKEN), Some(body)).await
    }
    async fn put(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, uri, Some(TOKEN), Some(body)).await
    }
    async fn patch(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, uri, Some(TOKEN), Some(body)).await
    }
    async fn delete(&self, uri: &str) -> (StatusCode, Value) {
        self.call(Method::DELETE, uri, Some(TOKEN), None).await
    }

    /// Raw GET (for HLS playlists/segments): returns status, content-type and bytes.
    async fn get_raw(&self, uri: &str) -> (StatusCode, String, Vec<u8>) {
        let request = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .body(Body::empty())
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let bytes = response.into_body().collect().await.unwrap().to_bytes().to_vec();
        (status, content_type, bytes)
    }
}

async fn teardown(h: Harness) {
    h.state.player.shutdown().await;
    if let Some(t) = &h.state.torrent {
        let _ = t.stop_all(true).await;
    }
    h.state.db.close().await;
    drop(h);
}

#[tokio::test]
async fn installer_torrentio_flag_is_consumed_and_auto_installs_addon() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_roots(tmp.path().join("data"), tmp.path().join("cache"));
    paths.ensure().unwrap();
    {
        let db = Database::connect(&paths.db_path).await.unwrap();
        let mut settings = Settings::default();
        settings.addons.allow_local_network_addons = true;
        settings.streaming.addon_timeout_seconds = 5;
        db.save_settings(&settings).await.unwrap();
        db.close().await;
    }
    let (addon_base, _mock_handle) = spawn_mock_addon().await;
    let flag = paths.data_dir.join(laflix_api::INSTALL_TORRENTIO_FLAG);
    std::fs::write(&flag, format!("{addon_base}/manifest.json\n")).unwrap();

    let state = AppState::initialize(paths.clone(), TOKEN.to_string()).await.unwrap();
    assert!(!flag.exists(), "installer flag must be consumed on startup");
    let mut installed = false;
    for _ in 0..100 {
        if state.addons.list().iter().any(|addon| addon.id == "org.test.mock") {
            installed = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(installed, "installer-requested add-on was not auto-installed");
}

#[tokio::test]
async fn auth_bootstrap_and_empty_home() {
    let h = setup().await;

    // Health is public.
    let (status, body) = h.call(Method::GET, "/api/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["name"], "LAFLIX");

    // Everything else requires the per-run bearer token.
    let (status, body) = h.call(Method::GET, "/api/bootstrap", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "unauthorized");
    let (status, _) = h.call(Method::GET, "/api/bootstrap", Some("wrong-token"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, boot) = h.get("/api/bootstrap").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(boot["appName"], "LAFLIX");
    assert_eq!(boot["engine"]["uploadEnabled"], false);
    assert_eq!(boot["status"]["addonsInstalled"], 0);
    assert_eq!(boot["status"]["torrentEngineAvailable"], true);
    assert!(boot["paths"]["dataDir"].as_str().unwrap().len() > 3);

    // With no add-ons the homepage is honestly empty (no fabricated content).
    let (status, home) = h.get("/api/home").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(home["hero"].as_array().unwrap().len(), 0);
    assert_eq!(home["sections"].as_array().unwrap().len(), 0);

    assert!(boot["engine"]["ffmpegAvailable"].is_boolean());
    assert!(boot["engine"].get("ffmpegPath").is_some());

    // Playback without mpv configured fails with a clear 503 error body. When
    // mpv happens to be installed on the test machine the request would start
    // a real session, so that branch is only exercised when the engine is absent.
    if !h.state.player.engine_available() {
        let (status, body) = h
            .post(
                "/api/play",
                json!({
                    "source": {
                        "id": "x", "providerId": "p", "providerName": "P", "title": "X",
                        "sourceType": "http", "url": "https://cdn.example.test/v.mp4",
                        "availability": "unverified", "compatibility": "supported", "score": 1.0
                    },
                    "mediaId": "tt1000001", "type": "movie", "title": "The Test Movie"
                }),
            )
            .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"]["code"], "unavailable");
        assert!(body["error"]["message"].as_str().unwrap().contains("mpv"));
    }

    let (_, state) = h.get("/api/player").await;
    assert_eq!(state["status"], "idle");
    assert!(state["session"].is_null());
    let (_, web_state) = h.get("/api/webplayer/state").await;
    assert!(web_state.is_null());

    teardown(h).await;
}

#[tokio::test]
async fn addons_catalog_meta_search_streams_flow() {
    let h = setup().await;

    // Install from the mock add-on's manifest URL.
    let (status, installed) = h
        .post("/api/addons", json!({ "manifestUrl": format!("{}/manifest.json", h.addon_base) }))
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    assert_eq!(installed["id"], "org.test.mock");
    assert_eq!(installed["name"], "MockFlix");
    assert_eq!(installed["version"], "1.2.3");
    assert_eq!(installed["enabled"], true);
    assert_eq!(installed["status"], "connected");
    assert_eq!(installed["permissions"]["network"], true);

    // Same URL twice → conflict.
    let (status, err) = h
        .post("/api/addons", json!({ "manifestUrl": format!("{}/manifest.json", h.addon_base) }))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(err["error"]["code"], "conflict");

    // Invalid URL schemes are rejected before any request is made.
    let (status, err) = h.post("/api/addons", json!({ "manifestUrl": "file:///etc/passwd" })).await;
    assert!(status == StatusCode::BAD_REQUEST || status == StatusCode::FORBIDDEN, "status={status}");
    let code = err["error"]["code"].as_str().unwrap_or("");
    assert!(code == "blocked_url" || code == "invalid_input", "code={code}");

    let (_, list) = h.get("/api/addons").await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    // Home: hero + dynamic rows come from the real catalog.
    let (status, home) = h.get("/api/home").await;
    assert_eq!(status, StatusCode::OK, "{home}");
    let hero = home["hero"].as_array().unwrap();
    assert!(hero.iter().any(|m| m["name"] == "The Test Movie"), "hero: {hero:?}");
    let sections = home["sections"].as_array().unwrap();
    let popular = sections
        .iter()
        .find(|s| s["id"] == "popular-movies")
        .expect("popular-movies row");
    assert_eq!(popular["layout"], "poster");
    assert_eq!(popular["items"][0]["id"], "tt1000001");
    assert_eq!(popular["items"][0]["addonId"], "org.test.mock");
    assert_eq!(popular["catalog"]["id"], "top");
    assert_eq!(popular["catalog"]["addonId"], "org.test.mock");
    // The mock has only one movie, so the genre rows return the same item only
    // when the extra matches; the mock ignores genre extras and returns it too.
    assert_eq!(home["status"]["addonsInstalled"], 1);
    assert_eq!(home["status"]["catalogCapableAddons"], 1);
    assert_eq!(home["status"]["streamCapableAddons"], 1);

    // Catalog listing + direct page.
    let (_, catalogs) = h.get("/api/catalogs?type=movie").await;
    let cat = &catalogs.as_array().unwrap()[0];
    assert_eq!(cat["id"], "top");
    assert_eq!(cat["name"], "Popular");
    assert_eq!(cat["addonName"], "MockFlix");
    let (status, page) = h.get("/api/catalog/movie/top").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    // Pagination forwards `skip`; the mock returns an empty page for skip-only extras.
    let (status, page2) = h.get("/api/catalog/movie/top?skip=1").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page2["items"].as_array().unwrap().len(), 0);
    assert_eq!(page2["hasMore"], false);

    // Discover with filters goes through the same catalog.
    let (status, discovered) = h.get("/api/discover?type=movie&catalogId=top&year=2024&minRating=7").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(discovered["items"].as_array().unwrap().len(), 1);
    let (_, filtered) = h.get("/api/discover?type=movie&catalogId=top&year=1999").await;
    assert_eq!(filtered["items"].as_array().unwrap().len(), 0);

    // Meta detail is normalized.
    let (status, meta) = h.get("/api/meta/movie/tt1000001").await;
    assert_eq!(status, StatusCode::OK, "{meta}");
    assert_eq!(meta["name"], "The Test Movie");
    assert_eq!(meta["year"], "2024");
    assert_eq!(meta["imdbRating"], 7.8);
    assert_eq!(meta["runtime"], "120 min");
    assert_eq!(meta["cast"], json!(["Ada Lovelace", "Grace Hopper"]));
    assert_eq!(meta["director"], json!(["Alan Turing"]));
    assert_eq!(meta["sources"], json!(["org.test.mock"]));
    assert_eq!(meta["inWatchlist"], false);
    assert!(meta["genres"].as_array().unwrap().contains(&json!("Action")));

    let (status, err) = h.get("/api/meta/movie/tt9999999").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(err["error"]["code"], "not_found");

    // Search records history and returns merged results.
    let (status, results) = h.get("/api/search?q=echo").await;
    assert_eq!(status, StatusCode::OK, "{results}");
    assert_eq!(results["total"], 1);
    assert_eq!(results["results"][0]["name"], "Echo in the Machine");
    assert_eq!(results["sections"].as_array().unwrap().len(), 1);
    let (_, history) = h.get("/api/search/history").await;
    assert_eq!(history[0]["query"], "echo");
    let (_, suggestions) = h.get("/api/search/suggestions?q=ec").await;
    assert!(suggestions["suggestions"].as_array().unwrap().contains(&json!("echo")));
    let (status, _) = h.delete("/api/search/history/echo").await;
    assert_eq!(status, StatusCode::OK);
    let (_, history) = h.get("/api/search/history").await;
    assert_eq!(history.as_array().unwrap().len(), 0);

    // Streams resolve through the add-on stream provider.
    let (status, streams) = h.get("/api/streams/movie/tt1000001").await;
    assert_eq!(status, StatusCode::OK, "{streams}");
    assert_eq!(streams["media"]["name"], "The Test Movie");
    assert_eq!(streams["providersQueried"], json!(["Add-on streams"]));
    let sources = streams["sources"].as_array().unwrap();
    assert_eq!(sources.len(), 1, "{streams}");
    let source = &sources[0];
    assert_eq!(source["providerId"], "addon:org.test.mock");
    assert_eq!(source["providerName"], "MockFlix");
    assert_eq!(source["addonId"], "org.test.mock");
    assert_eq!(source["sourceType"], "http");
    assert_eq!(source["resolution"], "1080p");
    assert_eq!(source["quality"], "1080p");
    assert_eq!(source["seeders"], 42);
    assert_eq!(source["sizeBytes"], 1610612736u64);
    assert_eq!(source["sizeText"], "1.5 GB");
    assert_eq!(source["availability"], "unverified");
    assert_eq!(source["url"], "https://cdn.example.test/video.mp4");
    assert!(source["videoCodec"].is_null());
    let compat = source["compatibility"].as_str().unwrap();
    assert!(compat == "supported" || compat == "unavailable", "compat={compat}");

    // Subtitles endpoint lists tracks from the subtitle resource.
    let (status, subs) = h.get("/api/subtitles/movie/tt1000001").await;
    assert_eq!(status, StatusCode::OK, "{subs}");
    let subs = subs.as_array().unwrap();
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0]["lang"], "en");
    assert_eq!(subs[0]["addonName"], "MockFlix");
    assert_eq!(subs[0]["format"], "srt");
    assert_eq!(subs[0]["url"], "https://subs.example.test/en.srt");

    // Health check against the live mock manifest.
    let (status, health) = h.post("/api/addons/org.test.mock/health", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{health}");
    assert_eq!(health["healthy"], true);
    assert_eq!(health["status"], "connected");
    assert_eq!(health["updateAvailable"], false);
    assert!(health["latencyMs"].is_number());

    // Disable → no streams, no meta; re-enable → back.
    let (status, disabled) = h.patch("/api/addons/org.test.mock", json!({ "enabled": false })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disabled["enabled"], false);
    assert_eq!(disabled["status"], "disabled");
    let (_, streams_off) = h.get("/api/streams/movie/tt1000001").await;
    assert_eq!(streams_off["sources"].as_array().unwrap().len(), 0);
    // Cached metadata may still be served for library titles, but a cache miss
    // while the add-on is disabled returns 404 rather than calling out.
    let (_, home_off) = h.get("/api/home").await;
    assert_eq!(home_off["sections"].as_array().unwrap().len(), 0);
    assert_eq!(home_off["hero"].as_array().unwrap().len(), 0);
    let (status, _) = h.get("/api/meta/movie/tt1000003").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, enabled) = h.patch("/api/addons/org.test.mock", json!({ "enabled": true })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(enabled["enabled"], true);

    // Revoking the network permission blocks the add-on entirely.
    let (status, restricted) = h
        .patch(
            "/api/addons/org.test.mock",
            json!({ "permissions": { "network": false, "allowedResources": [] } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(restricted["permissions"]["network"], false);
    assert_eq!(restricted["status"], "disabled");
    let (_, streams_blocked) = h.get("/api/streams/movie/tt1000001").await;
    assert_eq!(streams_blocked["sources"].as_array().unwrap().len(), 0);
    // Restore permissions for teardown.
    let (status, _) = h
        .patch(
            "/api/addons/org.test.mock",
            json!({ "enabled": true, "permissions": { "network": true, "allowedResources": [] } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Remove.
    let (status, removed) = h.delete("/api/addons/org.test.mock").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(removed["removed"], true);
    let (_, list) = h.get("/api/addons").await;
    assert_eq!(list.as_array().unwrap().len(), 0);

    teardown(h).await;
}

#[tokio::test]
async fn library_collections_progress_backup_and_providers_flow() {
    let h = setup().await;
    let (status, _) = h
        .post("/api/addons", json!({ "manifestUrl": format!("{}/manifest.json", h.addon_base) }))
        .await;
    assert_eq!(status, StatusCode::OK);

    // --- watchlist / favorites ---
    let media_ref = json!({
        "mediaId": "tt1000001", "type": "movie", "name": "The Test Movie",
        "poster": "https://images.example.test/poster/medium/tt1000001.jpg", "year": "2024",
        "addonId": "org.test.mock"
    });
    let (status, _) = h.post("/api/watchlist", media_ref.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = h.post("/api/favorites", media_ref.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let (_, wl) = h.get("/api/library?tab=watchlist").await;
    assert_eq!(wl["total"], 1);
    assert_eq!(wl["items"][0]["name"], "The Test Movie");
    assert_eq!(wl["items"][0]["inWatchlist"], true);
    assert_eq!(wl["items"][0]["isFavorite"], true);
    let (_, meta) = h.get("/api/meta/movie/tt1000001").await;
    assert_eq!(meta["inWatchlist"], true);
    assert_eq!(meta["isFavorite"], true);

    // Validation: missing ids rejected.
    let (status, err) = h.post("/api/watchlist", json!({ "mediaId": "", "type": "movie" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err["error"]["code"], "validation_failed");

    // --- collections ---
    let (status, col) = h.post("/api/collections", json!({ "name": "  Test Shelf  ", "description": "Picked for QA" })).await;
    assert_eq!(status, StatusCode::OK, "{col}");
    assert_eq!(col["name"], "Test Shelf");
    let col_id = col["id"].as_str().unwrap().to_string();
    let (status, col) = h
        .post(
            &format!("/api/collections/{col_id}/items"),
            json!({ "mediaId": "tt1000001", "type": "movie", "name": "The Test Movie", "poster": "p" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{col}");
    assert_eq!(col["items"].as_array().unwrap().len(), 1);
    let (status, col) = h
        .patch(&format!("/api/collections/{col_id}"), json!({ "name": "Renamed Shelf", "description": null }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(col["name"], "Renamed Shelf");
    assert!(col["items"].as_array().unwrap().len() == 1);
    let (status, col) = h
        .delete(&format!("/api/collections/{col_id}/items/movie/tt1000001"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(col["items"].as_array().unwrap().len(), 0);
    let (_, cols) = h.get("/api/collections").await;
    assert_eq!(cols.as_array().unwrap().len(), 1);

    // --- progress + watched ---
    let (status, prog) = h
        .put(
            "/api/progress",
            json!({ "mediaId": "tt1000001", "type": "movie", "title": "The Test Movie", "positionSeconds": 300.0, "durationSeconds": 600.0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{prog}");
    assert_eq!(prog["completed"], false);
    let (_, watching) = h.get("/api/library?tab=watching").await;
    assert_eq!(watching["total"], 1);
    assert_eq!(watching["items"][0]["progress"]["percentage"], 0.5);
    let (_, prog_resp) = h.get("/api/progress/movie/tt1000001").await;
    assert_eq!(prog_resp["progress"]["positionSeconds"], 300.0);

    // Completed at >= 92% is inferred by PUT when `completed` is omitted.
    let (_, prog) = h
        .put(
            "/api/progress",
            json!({ "mediaId": "tt1000001", "type": "movie", "positionSeconds": 590.0, "durationSeconds": 600.0 }),
        )
        .await;
    assert_eq!(prog["completed"], true);
    let (_, completed) = h.get("/api/library?tab=completed").await;
    assert_eq!(completed["total"], 1);
    let (_, completed_row) = h.get("/api/progress/movie/tt1000001").await;
    assert_eq!(completed_row["progress"]["title"], "The Test Movie"); // title preserved from previous row

    let (status, err) = h
        .put("/api/progress", json!({ "mediaId": "tt1000001", "type": "movie", "positionSeconds": -1.0, "durationSeconds": 10.0 }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err["error"]["code"], "invalid_input");

    // Reset to in-progress, then mark watched via library action.
    let (_, _) = h
        .put(
            "/api/progress",
            json!({ "mediaId": "tt1000001", "type": "movie", "title": "The Test Movie", "positionSeconds": 120.0, "durationSeconds": 600.0, "completed": false }),
        )
        .await;
    let (status, _) = h.post("/api/library/watched", json!({ "mediaId": "tt1000001", "type": "movie", "name": "The Test Movie" })).await;
    assert_eq!(status, StatusCode::OK);
    let (_, watching) = h.get("/api/library?tab=watching").await;
    assert_eq!(watching["total"], 0);
    let (_, completed) = h.get("/api/library?tab=completed").await;
    assert_eq!(completed["total"], 1);
    let (_, recent) = h.get("/api/library?tab=recentlyWatched").await;
    assert_eq!(recent["total"], 0); // history is written by playback finalization, not by progress rows

    // --- settings validation ---
    let (status, settings) = h.get("/api/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(settings["playback"]["preferredQuality"], "auto");
    let mut updated = settings.clone();
    updated["appearance"]["accentColor"] = json!("#00ffaa");
    updated["streaming"]["torrentMaxDownloadKbps"] = json!(512);
    updated["streaming"]["torrentMaxUploadKbps"] = json!(999);
    updated["streaming"]["torrentDownloadDir"] = json!(h.state.paths.download_dir.to_string_lossy());
    let (status, saved) = h.put("/api/settings", updated.clone()).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["appearance"]["accentColor"], "#00FFAA");
    assert_eq!(saved["streaming"]["torrentMaxDownloadKbps"], 512);
    assert_eq!(saved["streaming"]["torrentMaxUploadKbps"], 0); // forced to zero
    assert_eq!(saved["appearance"]["posterSize"], "md");

    let mut invalid = saved.clone();
    invalid["playback"]["completedThreshold"] = json!(10);
    let (status, err) = h.put("/api/settings", invalid).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err["error"]["code"], "validation_failed");
    let mut invalid = saved.clone();
    invalid["appearance"]["accentColor"] = json!("red");
    let (status, _) = h.put("/api/settings", invalid).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut invalid = saved.clone();
    invalid["streaming"]["torrentMaxDownloadKbps"] = json!(1);
    let (status, _) = h.put("/api/settings", invalid).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // --- providers ---
    let (status, provider) = h
        .post(
            "/api/providers",
            json!({
                "kind": "directUrl",
                "name": "Direct Test",
                "priority": 5,
                "enabled": true,
                "config": {
                    "mode": "auto",
                    "urlTemplate": null,
                    "quality": "1080p",
                    "language": "English",
                    "headers": [{
                        "name": "Authorization",
                        "value": "Bearer super-secret-token"
                    }],
                    "entries": [{
                        "matchId": "tt1000001",
                        "mediaType": "movie",
                        "url": "https://direct.example.test/movie.m3u8",
                        "quality": "1080p",
                        "language": "English"
                    }]
                }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{provider}");
    let provider_id = provider["id"].as_str().unwrap().to_string();
    assert!(provider_id.starts_with("prov_"));
    assert_eq!(provider["config"]["headers"][0]["value"], "Bearer super-secret-token");

    // Credentials are sealed at rest in SQLite but listed decrypted to the
    // authenticated local UI.
    let raw_config: String = sqlx::query_scalar("SELECT config_json FROM providers WHERE id = ?")
        .bind(&provider_id)
        .fetch_one(h.state.db.pool())
        .await
        .unwrap();
    assert!(!raw_config.contains("super-secret-token"), "plaintext header leaked into SQLite");
    assert!(raw_config.contains("valueSealed"));
    let (_, listed) = h.get("/api/providers").await;
    assert_eq!(listed[0]["config"]["headers"][0]["value"], "Bearer super-secret-token");
    assert!(state_key_file_exists(&h));

    let (_, streams) = h.get("/api/streams/movie/tt1000001").await;
    assert_eq!(streams["providersQueried"], json!(["Add-on streams", "Direct Test"]));
    let sources = streams["sources"].as_array().unwrap();
    let direct = sources.iter().find(|s| s["providerName"] == "Direct Test").expect("direct source");
    assert_eq!(direct["sourceType"], "hls");
    assert_eq!(direct["url"], "https://direct.example.test/movie.m3u8");
    assert_eq!(direct["quality"], "1080p");
    assert_eq!(direct["language"], "English");
    assert_eq!(direct["availability"], "unverified");

    // Invalid provider configs are rejected.
    let (status, _) = h
        .post(
            "/api/providers",
            json!({ "kind": "directUrl", "name": "Bad", "config": { "mode": "ftp", "urlTemplate": "https://x/{id}", "entries": [], "headers": [] } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = h
        .post(
            "/api/providers",
            json!({ "kind": "localLibrary", "name": "No roots", "config": { "roots": [], "recursive": true } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Disabling the provider removes it from resolution.
    let (status, disabled) = h
        .put(
            &format!("/api/providers/{provider_id}"),
            json!({
                "kind": "directUrl", "name": "Direct Test", "priority": 5, "enabled": false,
                "config": provider["config"]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disabled["enabled"], false);
    let (_, streams) = h.get("/api/streams/movie/tt1000001").await;
    assert_eq!(streams["providersQueried"], json!(["Add-on streams"]));
    assert!(!streams["sources"].as_array().unwrap().iter().any(|s| s["providerName"] == "Direct Test"));

    // --- backup export / import (v2: library + history + add-ons + providers) ---
    let (status, _) = h
        .post(
            "/api/history",
            json!({
                "mediaId": "tt1000001", "type": "movie", "title": "The Test Movie",
                "durationSeconds": 6000.0, "completed": false
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    h.state.db.add_search_history("dune").await.unwrap();

    let (status, backup) = h.get("/api/backup").await;
    assert_eq!(status, StatusCode::OK, "{backup}");
    assert_eq!(backup["version"], 2);
    assert_eq!(backup["watchlist"].as_array().unwrap().len(), 1);
    assert_eq!(backup["favorites"].as_array().unwrap().len(), 1);
    assert_eq!(backup["progress"].as_array().unwrap().len(), 1);
    assert_eq!(backup["collections"].as_array().unwrap().len(), 1);
    assert_eq!(backup["watchHistory"].as_array().unwrap().len(), 1);
    assert_eq!(backup["searchHistory"].as_array().unwrap().len(), 1);
    assert_eq!(backup["addons"].as_array().unwrap().len(), 1);
    assert_eq!(backup["addons"][0]["manifestUrl"], format!("{}/manifest.json", h.addon_base));
    assert_eq!(backup["providers"].as_array().unwrap().len(), 1);
    // The portable file carries the decrypted header so another device can re-seal it.
    assert_eq!(backup["providers"][0]["config"]["headers"][0]["value"], "Bearer super-secret-token");
    assert_eq!(backup["settings"]["appearance"]["accentColor"], "#00FFAA");

    // Simulate a fresh device for history/search: wipe them before restoring.
    h.state.db.clear_history().await.unwrap();
    h.state.db.clear_search_history().await.unwrap();
    let (status, imported) = h.post("/api/backup", backup.clone()).await;
    assert_eq!(status, StatusCode::OK, "{imported}");
    assert_eq!(imported["watchlist"], 1);
    assert_eq!(imported["watchHistory"], 1);
    assert_eq!(imported["searchHistory"], 1);
    assert_eq!(imported["addons"], 1);
    assert_eq!(imported["providers"], 1);
    assert_eq!(imported["settingsApplied"], true);
    // Idempotent: importing again does not duplicate collections, history or add-ons.
    let (_, imported2) = h.post("/api/backup", backup.clone()).await;
    assert_eq!(imported2["collections"], 1);
    // Re-importing the same file inserts no duplicate history/search rows.
    assert_eq!(imported2["watchHistory"], 0);
    assert_eq!(imported2["searchHistory"], 0);
    assert_eq!(imported2["addons"], 1);
    let (_, cols) = h.get("/api/collections").await;
    assert_eq!(cols.as_array().unwrap().len(), 1);
    assert_eq!(h.state.db.list_history(10).await.unwrap().len(), 1);
    assert_eq!(h.state.addons.list().len(), 1);
    // Imported provider credentials are sealed again with this device's key.
    let raw_after: String = sqlx::query_scalar("SELECT config_json FROM providers WHERE id = ?")
        .bind(&provider_id)
        .fetch_one(h.state.db.pool())
        .await
        .unwrap();
    assert!(!raw_after.contains("super-secret-token"), "import wrote plaintext header to SQLite");
    assert!(raw_after.contains("valueSealed"));

    // Version 1 files (no history/add-ons/providers) still import cleanly.
    let mut v1 = backup.clone();
    v1["version"] = json!(1);
    if let Some(obj) = v1.as_object_mut() {
        for key in ["watchHistory", "searchHistory", "addons", "providers"] {
            obj.remove(key);
        }
    }
    let (status, imported_v1) = h.post("/api/backup", v1).await;
    assert_eq!(status, StatusCode::OK, "{imported_v1}");
    assert_eq!(imported_v1["watchHistory"], 0);
    assert_eq!(imported_v1["addons"], 0);

    // Foreign sealed header blobs are rejected instead of being stored undecryptable.
    let mut sealed_backup = backup.clone();
    sealed_backup["providers"][0]["config"]["headers"][0] =
        json!({ "name": "Authorization", "valueSealed": "AAAA" });
    let (status, _) = h.post("/api/backup", sealed_backup).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Provider configs are validated like the providers API before any writes.
    let mut bad_provider = backup.clone();
    bad_provider["providers"][0]["config"] =
        json!({ "mode": "ftp", "urlTemplate": "https://x/{id}", "entries": [], "headers": [] });
    let (status, _) = h.post("/api/backup", bad_provider).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Malformed history rows are rejected before any section is written.
    let mut bad_history = backup.clone();
    bad_history["watchHistory"][0]["mediaId"] = json!("");
    let (status, _) = h.post("/api/backup", bad_history).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let mut bad_backup = backup.clone();
    bad_backup["version"] = json!(99);
    let (status, _) = h.post("/api/backup", bad_backup).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // --- storage + cache ---
    let (status, storage) = h.get("/api/storage").await;
    assert_eq!(status, StatusCode::OK);
    assert!(storage["databaseBytes"].as_u64().unwrap() > 0);
    assert!(storage["metadataCacheEntries"].as_u64().unwrap() >= 1);
    let (status, cleared) = h.post("/api/storage/cache/clear", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert!(cleared["clearedEntries"].as_u64().unwrap() >= 1);
    assert_eq!(cleared["storage"]["metadataCacheEntries"], 0);

    // --- privacy ---
    let (status, _) = h.post("/api/privacy/clear-activity", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let (_, watching) = h.get("/api/library?tab=watching").await;
    assert_eq!(watching["total"], 0);
    let (_, completed) = h.get("/api/library?tab=completed").await;
    assert_eq!(completed["total"], 0);
    let (_, wl) = h.get("/api/library?tab=watchlist").await;
    assert_eq!(wl["total"], 1); // library organization is kept

    // Reset requires explicit confirmation.
    let (status, _) = h.post("/api/privacy/reset", json!({ "confirm": false })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, reset) = h
        .post("/api/privacy/reset", json!({ "confirm": true, "keepAddons": true, "keepProviders": false }))
        .await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    assert_eq!(reset["reset"], true);
    let (_, list) = h.get("/api/addons").await;
    assert_eq!(list.as_array().unwrap().len(), 1); // add-ons kept
    let (_, providers) = h.get("/api/providers").await;
    assert_eq!(providers.as_array().unwrap().len(), 0); // providers removed
    let (_, wl) = h.get("/api/library?tab=watchlist").await;
    assert_eq!(wl["total"], 0);
    let (_, settings) = h.get("/api/settings").await;
    assert_eq!(settings["appearance"]["accentColor"], "#E50914"); // defaults restored

    teardown(h).await;
}

#[tokio::test]
async fn embedded_webplayer_transcode_seek_audio_flow() {
    // Requires FFmpeg + FFprobe on the test machine; gracefully skips otherwise.
    let Some(tools) = laflix_api::webplayer::discover_ffmpeg_tools().await else {
        eprintln!("skipping embedded webplayer test: ffmpeg/ffprobe not available");
        return;
    };
    let fixture_dir = tempfile::tempdir().unwrap();
    let mkv = fixture_dir.path().join("Embedded.Test.2024.mkv");
    let generated = std::process::Command::new(&tools.ffmpeg)
        .args([
            "-hide_banner", "-loglevel", "error", "-y",
            "-f", "lavfi", "-i", "testsrc=size=320x180:rate=25",
            "-f", "lavfi", "-i", "sine=frequency=440",
            "-f", "lavfi", "-i", "sine=frequency=880",
            "-t", "6", "-map", "0:v", "-map", "1:a", "-map", "2:a",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "ultrafast", "-c:a", "aac",
            "-metadata:s:a:0", "language=eng", "-metadata:s:a:0", "title=English Dub",
            "-metadata:s:a:1", "language=fra", "-metadata:s:a:1", "title=French Dub",
        ])
        .arg(&mkv)
        .output();
    match generated {
        Ok(out) if out.status.success() => {}
        _ => {
            eprintln!("skipping embedded webplayer test: ffmpeg could not generate the fixture (libx264/aac missing?)");
            return;
        }
    }

    let h = setup().await;
    let request = json!({
        "source": {
            "id": "test:local:0", "providerId": "local", "providerName": "Local Test",
            "title": "Embedded Test", "sourceType": "local", "url": mkv.to_string_lossy(),
            "availability": "available", "compatibility": "supported", "score": 1.0
        },
        "mediaId": "tt7777777", "type": "movie", "title": "Embedded Test", "startPositionSeconds": 0
    });
    let (status, started) = h.post("/api/webplayer/start", request).await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["mode"], "hls");
    assert_eq!(started["audioTracks"].as_array().unwrap().len(), 2);
    assert_eq!(started["audioTracks"][0]["title"], "English Dub");
    assert_eq!(started["ffmpegUsed"], true);
    let session_id = started["sessionId"].as_str().unwrap().to_string();

    // Poll until the first HLS segment is ready.
    let mut state = Value::Null;
    for _ in 0..60 {
        let (s, body) = h.get("/api/webplayer/state").await;
        assert_eq!(s, StatusCode::OK);
        state = body;
        if state["status"] != "preparing" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    assert_eq!(state["status"], "ready", "{state}");
    assert!(state["durationSeconds"].as_f64().unwrap() > 4.0);
    let playlist_url = state["streamUrl"].as_str().unwrap().to_string();

    // Playlist + first segment are served with auth and correct content types.
    let (s, ctype, bytes) = h.get_raw(&playlist_url).await;
    assert_eq!(s, StatusCode::OK);
    assert!(ctype.starts_with("application/vnd.apple.mpegurl"), "{ctype}");
    let playlist = String::from_utf8_lossy(&bytes).to_string();
    assert!(playlist.contains("#EXTM3U") && playlist.contains(".ts"), "{playlist}");
    let segment = playlist
        .lines()
        .find(|l| l.trim_end().ends_with(".ts"))
        .expect("segment line")
        .trim()
        .to_string();
    let (s, ctype, seg_bytes) = h
        .get_raw(&format!("/api/webplayer/hls/{session_id}/e1/{segment}"))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(ctype.starts_with("video/mp2t"), "{ctype}");
    assert!(seg_bytes.len() > 1000);

    // Unauthenticated / unknown resource is rejected.
    let (s, _, _) = h.get_raw("/api/webplayer/hls/not-a-session/e1/index.m3u8").await;
    assert!(s == StatusCode::NOT_FOUND || s == StatusCode::FORBIDDEN || s == StatusCode::UNAUTHORIZED);

    // Seek restarts FFmpeg in a new epoch at the requested offset.
    let (s, seeked) = h
        .post("/api/webplayer/command", json!({ "action": "seek", "positionSeconds": 2.5 }))
        .await;
    assert_eq!(s, StatusCode::OK, "{seeked}");
    assert_eq!(seeked["epoch"], 2);
    assert!((seeked["startOffsetSeconds"].as_f64().unwrap() - 2.5).abs() < 1e-6);
    assert!(seeked["streamUrl"].as_str().unwrap().contains("/e2/index.m3u8"));
    let mut ready = false;
    for _ in 0..60 {
        let (_, body) = h.get("/api/webplayer/state").await;
        if body["status"] == "ready" && body["epoch"] == 2 {
            ready = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    assert!(ready, "epoch 2 never became ready");
    let (s, _, bytes) = h.get_raw(seeked["streamUrl"].as_str().unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(String::from_utf8_lossy(&bytes).contains(".ts"));

    // Switch to the French audio dub (new epoch, selected flag moves).
    let french_index = state["audioTracks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["language"] == "fra")
        .and_then(|t| t["index"].as_i64())
        .expect("french track");
    let (s, audio) = h
        .post(
            "/api/webplayer/command",
            json!({ "action": "setAudio", "index": french_index, "positionSeconds": 1.0 }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{audio}");
    assert_eq!(audio["epoch"], 3);
    let selected: Vec<&Value> = audio["audioTracks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["selected"] == true)
        .collect();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0]["title"], "French Dub");

    // Speeds outside the supported range are rejected.
    let (s, _) = h
        .post("/api/webplayer/command", json!({ "action": "setSpeed", "speed": 60.0, "positionSeconds": 1.0 }))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Above the element's 16x ceiling: FFmpeg bakes time compression into a new
    // epoch; the playlist duration shrinks by the speed factor (6s clip at 50x).
    let (s, turbo) = h
        .post("/api/webplayer/command", json!({ "action": "setSpeed", "speed": 50.0, "positionSeconds": 1.0 }))
        .await;
    assert_eq!(s, StatusCode::OK, "{turbo}");
    assert_eq!(turbo["streamSpeed"], 50.0);
    assert_eq!(turbo["epoch"], 4);
    assert_eq!(turbo["startOffsetSeconds"], 1.0);
    assert!(turbo["streamUrl"].as_str().unwrap().contains("/e4/index.m3u8"), "{turbo}");
    let mut turbo_ready = false;
    for _ in 0..80 {
        let (_, body) = h.get("/api/webplayer/state").await;
        if body["status"] == "ready" && body["epoch"] == 4 {
            turbo_ready = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }
    assert!(turbo_ready, "turbo epoch never became ready");
    let (s, _, bytes) = h.get_raw(turbo["streamUrl"].as_str().unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    let turbo_playlist = String::from_utf8_lossy(&bytes).to_string();
    let turbo_total: f64 = turbo_playlist
        .lines()
        .filter_map(|l| l.strip_prefix("#EXTINF:"))
        .filter_map(|rest| rest.split(',').next())
        .filter_map(|v| v.trim().parse::<f64>().ok())
        .sum();
    assert!(turbo_total > 0.0 && turbo_total < 1.0, "accelerated playlist total={turbo_total} ({turbo_playlist})");

    // Seeking inside a turbo session keeps the accelerated factor.
    let (s, turbo_seek) = h
        .post("/api/webplayer/command", json!({ "action": "seek", "positionSeconds": 2.0 }))
        .await;
    assert_eq!(s, StatusCode::OK, "{turbo_seek}");
    assert_eq!(turbo_seek["epoch"], 5);
    assert_eq!(turbo_seek["streamSpeed"], 50.0);
    assert_eq!(turbo_seek["startOffsetSeconds"], 2.0);

    // Returning to a native speed restarts FFmpeg at 1x in another epoch.
    let (s, back) = h
        .post("/api/webplayer/command", json!({ "action": "setSpeed", "speed": 1.0, "positionSeconds": 2.0 }))
        .await;
    assert_eq!(s, StatusCode::OK, "{back}");
    assert_eq!(back["epoch"], 6);
    assert_eq!(back["streamSpeed"], 1.0);
    let mut back_ready = false;
    for _ in 0..80 {
        let (_, body) = h.get("/api/webplayer/state").await;
        if body["status"] == "ready" && body["epoch"] == 6 {
            back_ready = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }
    assert!(back_ready, "normal epoch after turbo never became ready");
    let (s, _, bytes) = h.get_raw(back["streamUrl"].as_str().unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    let back_total: f64 = String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|l| l.strip_prefix("#EXTINF:"))
        .filter_map(|rest| rest.split(',').next())
        .filter_map(|v| v.trim().parse::<f64>().ok())
        .sum();
    assert!(back_total > 2.0, "normal playlist total={back_total}");

    // Stop clears the session and removes the HLS cache directory.
    let (s, stopped) = h.post("/api/webplayer/command", json!({ "action": "stop" })).await;
    assert_eq!(s, StatusCode::OK);
    assert!(stopped.is_null());
    let (_, state_after) = h.get("/api/webplayer/state").await;
    assert!(state_after.is_null());
    let (s, _, _) = h.get_raw(&playlist_url).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let hls_dir = h.state.paths.cache_dir.join("hls").join(&session_id);
    assert!(!hls_dir.exists(), "HLS temp dir should be cleaned on stop");

    teardown(h).await;
}

#[tokio::test]
async fn embedded_webplayer_start_can_be_cancelled_while_probing() {
    let h = setup().await;

    // Always available (no FFmpeg / network dependency): a magnet metadata
    // lookup sits in resolve_input before any FFmpeg check, so cancelling it
    // returns 409 promptly without publishing a session.
    let magnet_request = json!({
        "source": {
            "id": "slow:magnet", "providerId": "p", "providerName": "Magnet Test", "title": "Magnet",
            "sourceType": "magnet",
            "url": "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=slow",
            "infoHash": "0123456789abcdef0123456789abcdef01234567",
            "availability": "available", "compatibility": "supported", "score": 1.0
        },
        "mediaId": "tt0000003", "type": "movie", "title": "Magnet Movie", "startPositionSeconds": 0
    });
    let started = std::time::Instant::now();
    let cancel_task = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        h.post("/api/webplayer/command", json!({ "action": "cancelStart" })).await
    };
    let ((start_status, start_body), (cancel_status, cancel_body)) =
        tokio::join!(h.post("/api/webplayer/start", magnet_request), cancel_task);
    assert_eq!(cancel_status, StatusCode::OK, "{cancel_body}");
    assert_eq!(start_status, StatusCode::CONFLICT, "{start_body}");
    assert_eq!(start_body["error"]["code"], "conflict");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(8),
        "cancel took {:?}",
        started.elapsed()
    );
    let (_, state) = h.get("/api/webplayer/state").await;
    assert!(state.is_null(), "cancelled start must not publish a session");

    // Cancelling with nothing pending is a harmless no-op.
    let (s, body) = h.post("/api/webplayer/command", json!({ "action": "cancelStart" })).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert!(body.is_null());

    // With FFmpeg present, also prove a stalled FFprobe (blackhole TCP URL) is
    // killed promptly when the start is cancelled.
    if h.state.webplayer.ffmpeg_available() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let blackhole = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((stream, _)) = listener.accept().await {
                held.push(stream);
            }
        });
        let request = json!({
            "source": {
                "id": "slow:0", "providerId": "p", "providerName": "Slow", "title": "Slow",
                "sourceType": "http", "url": format!("http://{addr}/stream.m3u8"),
                "availability": "available", "compatibility": "supported", "score": 1.0
            },
            "mediaId": "tt0000002", "type": "movie", "title": "Slow Movie", "startPositionSeconds": 0
        });
        let started = std::time::Instant::now();
        let cancel_task = async {
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            h.post("/api/webplayer/command", json!({ "action": "cancelStart" })).await
        };
        let ((start_status, start_body), (cancel_status, cancel_body)) =
            tokio::join!(h.post("/api/webplayer/start", request), cancel_task);
        assert_eq!(cancel_status, StatusCode::OK, "{cancel_body}");
        assert_eq!(start_status, StatusCode::CONFLICT, "{start_body}");
        assert_eq!(start_body["error"]["code"], "conflict");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "ffprobe cancel took {:?}",
            started.elapsed()
        );
        let (_, state) = h.get("/api/webplayer/state").await;
        assert!(state.is_null(), "cancelled start must not publish a session");
        blackhole.abort();
    }

    teardown(h).await;
}

#[tokio::test]
async fn embedded_subtitle_auto_sync_aligns_delayed_cues() {
    let Some(tools) = laflix_api::webplayer::discover_ffmpeg_tools().await else {
        eprintln!("skipping subtitle auto-sync test: ffmpeg/ffprobe not available");
        return;
    };
    let fixture_dir = tempfile::tempdir().unwrap();
    let mkv = fixture_dir.path().join("SyncTest.mkv");
    let generated = std::process::Command::new(&tools.ffmpeg)
        .args([
            "-hide_banner", "-loglevel", "error", "-y",
            "-f", "lavfi", "-i", "color=c=black:s=320x180:r=25:d=14",
            "-f", "lavfi", "-i",
            "aevalsrc=if(between(t\\,2\\,3)+between(t\\,5\\,6)+between(t\\,8\\,9)+between(t\\,11\\,12)\\,0.45*sin(2*PI*440*t)\\,0):s=48000:d=14",
            "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-pix_fmt", "yuv420p",
            "-preset", "ultrafast", "-c:a", "aac", "-shortest",
        ])
        .arg(&mkv)
        .output();
    match generated {
        Ok(out) if out.status.success() => {}
        _ => {
            eprintln!("skipping subtitle auto-sync test: could not generate the audio fixture");
            return;
        }
    }

    let h = setup().await;
    let request = json!({
        "source": {
            "id": "local:sync", "providerId": "local", "providerName": "Local Sync",
            "title": "Sync Test", "sourceType": "local", "url": mkv.to_string_lossy(),
            "availability": "available", "compatibility": "supported", "score": 1.0
        },
        "mediaId": "tt0000004", "type": "movie", "title": "Sync Test", "startPositionSeconds": 0
    });
    let (status, started) = h.post("/api/webplayer/start", request).await;
    assert_eq!(status, StatusCode::OK, "{started}");

    // Subtitle cues are 1.5 s later than the tone bursts; auto-sync should
    // return -1.5 s (show subtitles 1.5 s earlier to line up).
    let delayed = json!({
        "cues": [
            { "start": 3.5, "end": 4.5 }, { "start": 6.5, "end": 7.5 },
            { "start": 9.5, "end": 10.5 }, { "start": 12.5, "end": 13.5 }
        ],
        "positionSeconds": 0.0
    });
    let (status, synced) = h.post("/api/webplayer/sync-subtitle", delayed).await;
    assert_eq!(status, StatusCode::OK, "{synced}");
    assert_eq!(synced["confident"], true, "{synced}");
    let offset = synced["offsetSeconds"].as_f64().unwrap();
    assert!((offset + 1.5).abs() <= 0.3, "offset={offset} full={synced}");
    assert!(synced["confidence"].as_f64().unwrap() > 0.3, "{synced}");
    assert!(synced["analyzedSeconds"].as_f64().unwrap() > 13.0);
    assert!(synced["windowStartSeconds"].as_f64().unwrap() < 0.1);

    // Uniform cue coverage has no timing structure: no confident shift.
    let uniform = json!({ "cues": [{ "start": 0.0, "end": 14.0 }], "positionSeconds": 0.0 });
    let (status, low) = h.post("/api/webplayer/sync-subtitle", uniform).await;
    assert_eq!(status, StatusCode::OK, "{low}");
    assert_eq!(low["confident"], false, "{low}");

    // Empty / invalid cues are rejected cleanly.
    let (status, _) = h.post("/api/webplayer/sync-subtitle", json!({ "cues": [] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let _ = h.post("/api/webplayer/command", json!({ "action": "stop" })).await;
    teardown(h).await;
}

#[tokio::test]
async fn registry_blocks_private_targets_unless_enabled_and_reports_honestly() {
    // Without allow_local_network, a loopback add-on URL must be rejected.
    let tmp = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_roots(tmp.path().join("data"), tmp.path().join("cache"));
    paths.ensure().unwrap();
    let (addon_base, _mock) = spawn_mock_addon().await;
    let state: Arc<AppState> = Arc::new(AppState::initialize(paths, TOKEN.to_string()).await.unwrap());
    let app = build_router((*state).clone());

    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/addons")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::to_vec(&json!({ "manifestUrl": format!("{addon_base}/manifest.json") })).unwrap(),
        ))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["error"]["code"], "blocked_url");

    state.player.shutdown().await;
    if let Some(t) = &state.torrent {
        let _ = t.stop_all(true).await;
    }
    state.db.close().await;
}
