//! Stream provider that fans out to every enabled Stremio-compatible add-on.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::future::join_all;
use laflix_addons::{AddonManager, StremioStream};
use laflix_core::{InstalledAddon, LaflixError, Result, StreamCandidate};

use crate::normalize::normalize_stremio_stream;
use crate::request::{ProviderRequest, StreamProvider};

/// Per-add-on wall-clock cap for one `/stream` fetch. Slow add-ons are
/// reported as failed while faster add-ons still contribute results.
pub const ADDON_STREAM_TIMEOUT: Duration = Duration::from_secs(20);

/// Streams from every enabled add-on exposing a `stream` resource for this
/// title. `provider_id = "addon:{addon_id}"`, `provider_name = addon.name`,
/// `addon_id = Some(addon.id)`. ONE provider instance for all add-ons.
pub struct AddonStreamsProvider {
    addons: Arc<AddonManager>,
}

impl AddonStreamsProvider {
    pub fn new(addons: Arc<AddonManager>) -> Self {
        Self { addons }
    }
}

/// An add-on is queried only when it is enabled, is allowed to use the
/// network and the `stream` resource, and its manifest declares `stream`
/// support for this media type and id.
fn eligible_for_streams(addon: &InstalledAddon, media_type: &str, media_id: &str) -> bool {
    addon.enabled
        && addon.permissions.network
        && addon.permissions.permits_resource("stream")
        && addon
            .manifest
            .supports_resource("stream", media_type, media_id)
}

type FetchOutcome = std::result::Result<Result<Vec<StremioStream>>, tokio::time::error::Elapsed>;

#[async_trait]
impl StreamProvider for AddonStreamsProvider {
    fn id(&self) -> &str {
        "addons"
    }

    fn name(&self) -> &str {
        "Add-on streams"
    }

    fn kind(&self) -> &str {
        "addon"
    }

    async fn resolve(&self, req: &ProviderRequest) -> Result<Vec<StreamCandidate>> {
        let media_type = req.media_type.clone();
        let media_id = req.media_id.clone();

        let eligible: Vec<InstalledAddon> = self
            .addons
            .list()
            .into_iter()
            .filter(|addon| eligible_for_streams(addon, &media_type, &media_id))
            .collect();

        if eligible.is_empty() {
            return Ok(Vec::new());
        }

        // One future per add-on; `join_all` polls them concurrently on this
        // task. Each fetch is bounded by `ADDON_STREAM_TIMEOUT`.
        let fetches = eligible.into_iter().map(|addon| {
            let addons = Arc::clone(&self.addons);
            let media_type = media_type.clone();
            let media_id = media_id.clone();
            async move {
                let outcome: FetchOutcome = tokio::time::timeout(
                    ADDON_STREAM_TIMEOUT,
                    addons.client().fetch_streams(&addon, &media_type, &media_id),
                )
                .await;
                (addon, outcome)
            }
        });
        let results = join_all(fetches).await;

        let mut candidates: Vec<StreamCandidate> = Vec::new();
        let mut failed: Vec<String> = Vec::new();
        let mut succeeded = 0usize;

        for (addon, outcome) in results {
            match outcome {
                Ok(Ok(streams)) => {
                    succeeded += 1;
                    for (index, stream) in streams.iter().enumerate() {
                        candidates.push(normalize_stremio_stream(&addon, stream, index));
                    }
                }
                Ok(Err(err)) => {
                    tracing::warn!(
                        addon_id = %addon.id,
                        addon_name = %addon.name,
                        error = %err,
                        "add-on stream fetch failed"
                    );
                    failed.push(format!("{}: {err}", addon.name));
                }
                Err(_) => {
                    tracing::warn!(
                        addon_id = %addon.id,
                        addon_name = %addon.name,
                        timeout_secs = ADDON_STREAM_TIMEOUT.as_secs(),
                        "add-on stream fetch timed out"
                    );
                    failed.push(format!(
                        "{}: timed out after {}s",
                        addon.name,
                        ADDON_STREAM_TIMEOUT.as_secs()
                    ));
                }
            }
        }

        if succeeded == 0 && !failed.is_empty() {
            return Err(LaflixError::Upstream(format!(
                "all stream add-ons failed: {}",
                failed.join("; ")
            )));
        }

        Ok(candidates)
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use laflix_core::{
        AddonManifest, AddonPermissions, AddonStatus, ManifestResource,
    };

    use super::*;

    fn addon(id: &str, resources: Vec<ManifestResource>) -> InstalledAddon {
        InstalledAddon {
            id: id.to_string(),
            name: format!("Addon {id}"),
            version: "1.0.0".to_string(),
            description: None,
            logo: None,
            background: None,
            url: "https://addon.example".to_string(),
            manifest_url: "https://addon.example/manifest.json".to_string(),
            manifest: AddonManifest {
                id: id.to_string(),
                version: "1.0.0".to_string(),
                name: format!("Addon {id}"),
                description: None,
                logo: None,
                background: None,
                resources,
                types: vec!["movie".to_string(), "series".to_string()],
                catalogs: Vec::new(),
                id_prefixes: Vec::new(),
                addon_catalogs: Vec::new(),
                behavior_hints: Default::default(),
                config: None,
                contact_email: None,
            },
            enabled: true,
            status: AddonStatus::Connected,
            last_error: None,
            last_checked_at: None,
            installed_at: Utc::now(),
            permissions: AddonPermissions::default(),
            config: Default::default(),
            configured_url: None,
        }
    }

    fn stream_resource() -> Vec<ManifestResource> {
        vec![ManifestResource::Name("stream".to_string())]
    }

    #[test]
    fn eligible_requires_enabled_network_permission_and_manifest_support() {
        let base = addon("a", stream_resource());
        assert!(eligible_for_streams(&base, "movie", "tt1"));
        assert!(eligible_for_streams(&base, "series", "tt1:1:2"));

        let mut disabled = base.clone();
        disabled.enabled = false;
        assert!(!eligible_for_streams(&disabled, "movie", "tt1"));

        let mut no_network = base.clone();
        no_network.permissions.network = false;
        assert!(!eligible_for_streams(&no_network, "movie", "tt1"));

        let mut catalog_only = base.clone();
        catalog_only.permissions.allowed_resources = vec!["catalog".to_string()];
        assert!(!eligible_for_streams(&catalog_only, "movie", "tt1"));

        let mut stream_allowed = base.clone();
        stream_allowed.permissions.allowed_resources =
            vec!["catalog".to_string(), "stream".to_string()];
        assert!(eligible_for_streams(&stream_allowed, "movie", "tt1"));

        let no_stream_resource = addon("b", vec![ManifestResource::Name("catalog".to_string())]);
        assert!(!eligible_for_streams(&no_stream_resource, "movie", "tt1"));

        // Resource restricted to movies only.
        let movie_only = addon(
            "c",
            vec![ManifestResource::Full {
                name: "stream".to_string(),
                types: vec!["movie".to_string()],
                id_prefixes: vec!["tt".to_string()],
            }],
        );
        assert!(eligible_for_streams(&movie_only, "movie", "tt123"));
        assert!(!eligible_for_streams(&movie_only, "series", "tt123"));
        assert!(!eligible_for_streams(&movie_only, "movie", "kitsu:1"));

        let series_only = addon(
            "d",
            vec![ManifestResource::Full {
                name: "stream".to_string(),
                types: vec!["series".to_string()],
                id_prefixes: Vec::new(),
            }],
        );
        assert!(eligible_for_streams(&series_only, "series", "tt123:1:2"));
        assert!(!eligible_for_streams(&series_only, "movie", "tt123"));
    }

    // ---- integration against the real laflix-addons client/manager ---------
    //
    // A loopback-only test server serves real Stremio manifests and stream
    // payloads. Nothing here touches the public internet.

    use laflix_addons::{MemoryAddonStore, StremioClient};
    use laflix_core::SourceType;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn manifest_json(id: &str, name: &str, resources: serde_json::Value) -> String {
        json!({
            "id": id,
            "version": "1.0.0",
            "name": name,
            "description": "loopback test add-on",
            "resources": resources,
            "types": ["movie", "series"],
            "catalogs": []
        })
        .to_string()
    }

    fn route(path: &str) -> (u16, String) {
        match path {
            "/good/manifest.json" => (
                200,
                manifest_json(
                    "org.test.good",
                    "Good Addon",
                    json!([{ "name": "stream", "types": ["movie", "series"], "idPrefixes": ["tt"] }]),
                ),
            ),
            "/good/stream/movie/tt123.json" => (
                200,
                json!({
                    "streams": [
                        {
                            "name": "Good",
                            "title": "Movie.2020.1080p.x264.English\n👤 25 💾 1.2 GB",
                            "infoHash": "ABCDEF0123456789ABCDEF0123456789ABCDEF01",
                            "fileIdx": 0
                        },
                        {
                            "name": "Good",
                            "title": "Direct MP4 720p",
                            "url": "https://cdn.example/movie.720p.mp4"
                        },
                        {
                            "title": "Entry without a playable target is dropped by the client"
                        }
                    ]
                })
                .to_string(),
            ),
            "/good/stream/series/tt123:1:2.json" => (
                200,
                json!({
                    "streams": [{
                        "name": "Good",
                        "title": "Show.S01E02.1080p",
                        "url": "https://cdn.example/show.s01e02.m3u8"
                    }]
                })
                .to_string(),
            ),
            "/bad/manifest.json" => (
                200,
                manifest_json("org.test.bad", "Bad Addon", json!(["stream"])),
            ),
            "/bad/stream/movie/tt123.json" => (200, "this is not json".to_string()),
            "/fail/manifest.json" => (
                200,
                manifest_json("org.test.fail", "Fail Addon", json!(["stream"])),
            ),
            "/fail/stream/movie/tt123.json" => (500, "upstream exploded".to_string()),
            "/catalog/manifest.json" => (
                200,
                manifest_json("org.test.catalog", "Catalog Only", json!(["catalog"])),
            ),
            _ => (404, "{}".to_string()),
        }
    }

    async fn spawn_test_server() -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback listener");
        let addr = listener.local_addr().expect("listener address");
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let mut read = 0usize;
                    loop {
                        if read == buf.len() {
                            break;
                        }
                        match socket.read(&mut buf[read..]).await {
                            Ok(0) => break,
                            Ok(n) => {
                                read += n;
                                if buf[..read].windows(4).any(|w| w == b"\r\n\r\n") {
                                    break;
                                }
                            }
                            Err(_) => return,
                        }
                    }
                    let request = String::from_utf8_lossy(&buf[..read]);
                    let target = request
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let path = target.split('?').next().unwrap_or(target);
                    // The add-on client percent-encodes ':' in Stremio ids
                    // such as `tt123:1:2`; decode it for route matching.
                    let path = path.replace("%3A", ":").replace("%3a", ":");
                    let (status, body) = route(&path);
                    let response = format!(
                        "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        (format!("http://{addr}"), handle)
    }

    async fn test_manager(base: &str) -> Arc<AddonManager> {
        let client = StremioClient::new(Duration::from_secs(5), true).expect("local client");
        let manager = AddonManager::load(MemoryAddonStore::shared(), client)
            .await
            .expect("manager");
        for path in [
            "/good/manifest.json",
            "/bad/manifest.json",
            "/fail/manifest.json",
            "/catalog/manifest.json",
        ] {
            manager
                .install(&format!("{base}{path}"))
                .await
                .unwrap_or_else(|err| panic!("install {path}: {err}"));
        }
        Arc::new(manager)
    }

    fn provider_request(media_type: &str, media_id: &str) -> ProviderRequest {
        ProviderRequest {
            media_type: media_type.to_string(),
            media_id: media_id.to_string(),
            title: "Test Movie".to_string(),
            year: Some("2020".to_string()),
            season: None,
            episode: None,
            imdb_id: Some("tt123".to_string()),
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn resolves_streams_from_real_addons_manager_and_tolerates_failing_addons() {
        let (base, server) = spawn_test_server().await;
        let manager = test_manager(&base).await;
        let provider = AddonStreamsProvider::new(Arc::clone(&manager));
        assert_eq!(provider.id(), "addons");
        assert_eq!(provider.name(), "Add-on streams");
        assert_eq!(provider.kind(), "addon");

        let out = provider
            .resolve(&provider_request("movie", "tt123"))
            .await
            .expect("partial results should be Ok while one add-on succeeds");

        // Good addon returned 2 playable streams (the third entry has no
        // target and is dropped by the client). Bad + Fail errored; Catalog
        // Only is not eligible.
        assert_eq!(out.len(), 2);
        for c in &out {
            assert_eq!(c.provider_id, "addon:org.test.good");
            assert_eq!(c.provider_name, "Good Addon");
            assert_eq!(c.addon_id.as_deref(), Some("org.test.good"));
            assert_eq!(c.availability, laflix_core::SourceAvailability::Unverified);
            assert_eq!(c.score, 0.0);
        }
        assert!(out[0].id.starts_with("addon:org.test.good:0:"));
        assert_eq!(out[0].source_type, SourceType::Magnet);
        assert_eq!(
            out[0].info_hash.as_deref(),
            Some("abcdef0123456789abcdef0123456789abcdef01")
        );
        assert_eq!(out[0].resolution.as_deref(), Some("1080p"));
        assert_eq!(out[0].video_codec.as_deref(), Some("H.264"));
        assert_eq!(out[0].language.as_deref(), Some("English"));
        assert_eq!(out[0].seeders, Some(25));
        assert_eq!(out[0].size_text.as_deref(), Some("1.2 GB"));
        assert!(out[1].id.starts_with("addon:org.test.good:1:"));
        assert_eq!(out[1].source_type, SourceType::Http);
        assert_eq!(out[1].resolution.as_deref(), Some("720p"));
        assert_eq!(out[1].url.as_deref(), Some("https://cdn.example/movie.720p.mp4"));

        server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn errors_only_when_every_attempted_addon_fails() {
        let (base, server) = spawn_test_server().await;
        let client = StremioClient::new(Duration::from_secs(5), true).expect("local client");
        let manager = Arc::new(
            AddonManager::load(MemoryAddonStore::shared(), client)
                .await
                .expect("manager"),
        );
        for path in ["/bad/manifest.json", "/fail/manifest.json", "/catalog/manifest.json"] {
            manager
                .install(&format!("{base}{path}"))
                .await
                .unwrap_or_else(|err| panic!("install {path}: {err}"));
        }
        let provider = AddonStreamsProvider::new(Arc::clone(&manager));
        let err = provider
            .resolve(&provider_request("movie", "tt123"))
            .await
            .expect_err("all attempted stream add-ons failed");
        assert!(matches!(err, laflix_core::LaflixError::Upstream(_)));
        let message = err.to_string();
        assert!(message.contains("all stream add-ons failed"), "{message}");
        assert!(message.contains("Bad Addon"), "{message}");
        assert!(message.contains("Fail Addon"), "{message}");
        // Ineligible add-ons are never attempted, so they are not named.
        assert!(!message.contains("Catalog Only"), "{message}");
        assert!(!message.contains("Good Addon"), "{message}");

        // With the good add-on installed as well the same request succeeds.
        manager
            .install(&format!("{base}/good/manifest.json"))
            .await
            .expect("install good");
        let out = provider
            .resolve(&provider_request("movie", "tt123"))
            .await
            .expect("partial failure is tolerated");
        assert_eq!(out.len(), 2);

        server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn returns_empty_when_no_addon_supports_the_request() {
        let (base, server) = spawn_test_server().await;

        // Fresh manager with only the catalog-only add-on installed:
        let client = StremioClient::new(Duration::from_secs(5), true).expect("local client");
        let catalog_only = Arc::new(
            AddonManager::load(MemoryAddonStore::shared(), client.clone())
                .await
                .expect("manager"),
        );
        catalog_only
            .install(&format!("{base}/catalog/manifest.json"))
            .await
            .expect("install catalog addon");
        let catalog_provider = AddonStreamsProvider::new(catalog_only);
        assert!(catalog_provider
            .resolve(&provider_request("movie", "tt123"))
            .await
            .expect("no stream add-ons is not an error")
            .is_empty());

        // Fresh manager with only the good add-on (stream resource restricted
        // to tt-prefixed ids and movie/series types) + catalog-only add-on.
        let restricted = Arc::new(
            AddonManager::load(MemoryAddonStore::shared(), client)
                .await
                .expect("manager"),
        );
        for path in ["/good/manifest.json", "/catalog/manifest.json"] {
            restricted
                .install(&format!("{base}{path}"))
                .await
                .unwrap_or_else(|err| panic!("install {path}: {err}"));
        }
        let provider = AddonStreamsProvider::new(restricted);

        // Unsupported id: no add-on is eligible, so nothing is attempted and
        // the outcome is an empty Ok rather than "all add-ons failed".
        assert!(provider
            .resolve(&provider_request("movie", "kitsu:42"))
            .await
            .expect("id prefix mismatch is not an error")
            .is_empty());
        // Unsupported type: same.
        assert!(provider
            .resolve(&provider_request("anime", "tt123"))
            .await
            .expect("type mismatch is not an error")
            .is_empty());

        server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn disabled_addon_is_not_queried_and_series_ids_are_forwarded() {
        let (base, server) = spawn_test_server().await;
        let client = StremioClient::new(Duration::from_secs(5), true).expect("local client");
        let manager = Arc::new(
            AddonManager::load(MemoryAddonStore::shared(), client)
                .await
                .expect("manager"),
        );
        manager
            .install(&format!("{base}/good/manifest.json"))
            .await
            .expect("install good");
        let provider = AddonStreamsProvider::new(Arc::clone(&manager));

        manager
            .set_enabled("org.test.good", false)
            .await
            .expect("disable");
        assert!(provider
            .resolve(&provider_request("movie", "tt123"))
            .await
            .expect("disabled add-ons are skipped, not failed")
            .is_empty());

        manager
            .set_enabled("org.test.good", true)
            .await
            .expect("enable");
        let mut series = provider_request("series", "tt123:1:2");
        series.season = Some(1);
        series.episode = Some(2);
        let out = provider.resolve(&series).await.expect("series streams");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].source_type, SourceType::Hls);
        assert_eq!(out[0].resolution.as_deref(), Some("1080p"));
        assert_eq!(out[0].title, "Show.S01E02.1080p");
        assert!(out[0].id.starts_with("addon:org.test.good:0:"));

        server.abort();
    }
}
