use chrono::Utc;
use laflix_core::models::{
    CatalogDescriptor, CatalogResponse, InstalledAddon, Manifest, MetaDetail, MetaPreview,
    MetaResponse, Stream, StreamResponse, Subtitle, SubtitlesResponse,
};
use laflix_core::{LaflixError, Result};
use laflix_security::HttpClient;
use serde_json::Value;
use url::Url;

const MANIFEST_LIMIT: usize = 512 * 1024;
const CATALOG_LIMIT: usize = 4 * 1024 * 1024;
const META_LIMIT: usize = 4 * 1024 * 1024;
const STREAM_LIMIT: usize = 2 * 1024 * 1024;
const SUBTITLES_LIMIT: usize = 2 * 1024 * 1024;
pub const SUBTITLE_FILE_LIMIT: usize = 4 * 1024 * 1024;
const MAX_CATALOG_ITEMS: usize = 200;
const MAX_VIDEOS: usize = 2_000;
const MAX_STREAMS: usize = 200;
const MAX_SUBTITLES: usize = 120;
const MAX_COMMUNITY_ADDONS: usize = 300;

/// Community-maintained Stremio add-on collection used by the in-app browser.
pub const ADDONS_COLLECTION_URL: &str = "https://api.strem.io/addonscollection.json";
const ADDONS_COLLECTION_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct CuratedAddon {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub manifest_url: &'static str,
}

/// Built-in registry of well-known Stremio add-ons. Installs still fetch and
/// validate the live manifest before anything is saved.
pub const CURATED_ADDONS: &[CuratedAddon] = &[
    CuratedAddon {
        id: "com.linvo.cinemeta",
        name: "Cinemeta",
        description: "Catalogs, metadata and search for movies and series.",
        manifest_url: "https://v3-cinemeta.strem.io/manifest.json",
    },
    CuratedAddon {
        id: "org.stremio.opensubtitlesv3",
        name: "OpenSubtitles v3",
        description: "Subtitle tracks for movies and episodes.",
        manifest_url: "https://opensubtitles-v3.strem.io/manifest.json",
    },
    CuratedAddon {
        id: "org.stremio.watchhub",
        name: "WatchHub",
        description: "Where-to-watch availability links, region dependent.",
        manifest_url: "https://watchhub.strem.io/manifest.json",
    },
    CuratedAddon {
        id: "community.anime.kitsu",
        name: "Anime Kitsu",
        description: "Anime catalogs, episode metadata and subtitles powered by Kitsu.",
        manifest_url: "https://anime-kitsu.strem.fun/manifest.json",
    },
];

pub fn normalize_manifest_url(input: &str) -> Result<Url> {
    let trimmed = input.trim();
    let mut url = Url::parse(trimmed)
        .map_err(|err| LaflixError::InvalidAddon(format!("invalid URL: {err}")))?;
    match url.scheme() {
        "http" | "https" => {}
        other => {
            return Err(LaflixError::InvalidAddon(format!(
                "unsupported URL scheme {other}; use http or https"
            )))
        }
    }
    if url.host_str().is_none() {
        return Err(LaflixError::InvalidAddon("URL has no host".into()));
    }
    let path = url.path().trim_end_matches('/');
    if path.is_empty() {
        url.set_path("/manifest.json");
    } else if !path.ends_with(".json") {
        url.set_path(&format!("{path}/manifest.json"));
    }
    Ok(url)
}

/// Base URL of an add-on (manifest URL with its last path segment removed),
/// always ending in a slash so relative joins stay inside the add-on prefix.
pub fn base_url(manifest_url: &str) -> Result<Url> {
    let mut url = normalize_manifest_url(manifest_url)?;
    url.set_query(None);
    url.set_fragment(None);
    let mut segments: Vec<String> = url
        .path_segments()
        .map(|parts| parts.map(str::to_string).collect())
        .unwrap_or_default();
    segments.pop();
    let mut path = String::from("/");
    for segment in segments {
        path.push_str(&segment);
        path.push('/');
    }
    url.set_path(&path);
    Ok(url)
}

pub async fn load_manifest(http: &HttpClient, input: &str) -> Result<InstalledAddon> {
    let manifest_url = normalize_manifest_url(input)?;
    let manifest: Manifest = http
        .get_json(manifest_url.as_str(), MANIFEST_LIMIT)
        .await
        .map_err(|err| LaflixError::InvalidAddon(format!("manifest fetch failed: {err}")))?;
    let manifest = validate_manifest(manifest)?;
    Ok(InstalledAddon {
        manifest_url: manifest_url.to_string(),
        manifest,
        enabled: true,
        installed_at: Utc::now().to_rfc3339(),
    })
}

fn validate_manifest(mut manifest: Manifest) -> Result<Manifest> {
    manifest.id = manifest.id.trim().to_string();
    manifest.name = manifest.name.trim().to_string();
    if manifest.id.is_empty() {
        return Err(LaflixError::InvalidAddon(
            "manifest is missing an id".into(),
        ));
    }
    if manifest.name.is_empty() {
        return Err(LaflixError::InvalidAddon(
            "manifest is missing a name".into(),
        ));
    }
    if manifest.version.trim().is_empty() {
        manifest.version = "0.0.0".into();
    }
    if manifest.types.is_empty() {
        manifest.types = vec!["movie".into(), "series".into()];
    }
    if manifest.catalogs.len() > 200 {
        manifest.catalogs.truncate(200);
    }
    for catalog in &mut manifest.catalogs {
        catalog.media_type = catalog.media_type.trim().to_lowercase();
        if catalog.media_type.is_empty() {
            catalog.media_type = "movie".into();
        }
        if catalog.id.trim().is_empty() {
            catalog.id = "top".into();
        }
        // Reasonable guard against hostile manifests: cap the extra list.
        if catalog.extra.len() > 32 {
            catalog.extra.truncate(32);
        }
    }
    Ok(manifest)
}

pub fn catalog_supports_search(catalog: &CatalogDescriptor) -> bool {
    catalog.extra.iter().any(|extra| extra.name == "search")
}

pub async fn fetch_catalog(
    http: &HttpClient,
    addon: &InstalledAddon,
    media_type: &str,
    catalog_id: &str,
    extra: &[(&str, &str)],
) -> Result<Vec<MetaPreview>> {
    if !addon.manifest.supports_resource("catalog", media_type) {
        return Err(LaflixError::InvalidAddon(format!(
            "{} has no catalog resource for {media_type}",
            addon.manifest.name
        )));
    }
    let catalog = addon
        .manifest
        .catalogs
        .iter()
        .find(|catalog| catalog.media_type == media_type && catalog.id == catalog_id)
        .ok_or_else(|| {
            LaflixError::NotFound(format!(
                "{} catalog {media_type}/{catalog_id}",
                addon.manifest.name
            ))
        })?;
    let _ = catalog;

    let base = base_url(&addon.manifest_url)?;
    let encoded_type = encode_segment(media_type);
    let encoded_id = encode_segment(catalog_id);
    let path = if extra.is_empty() {
        format!("catalog/{encoded_type}/{encoded_id}.json")
    } else {
        let extra_path = extra
            .iter()
            .map(|(key, value)| format!("{}={}", encode_segment(key), encode_segment(value)))
            .collect::<Vec<_>>()
            .join("&");
        format!("catalog/{encoded_type}/{encoded_id}/{extra_path}.json")
    };
    let url = base
        .join(&path)
        .map_err(|err| LaflixError::InvalidAddon(format!("could not build catalog URL: {err}")))?;
    let response: CatalogResponse = http.get_json(url.as_str(), CATALOG_LIMIT).await?;
    let metas = response
        .metas
        .into_iter()
        .filter_map(|mut meta| {
            let id = meta.id.trim().to_string();
            if id.is_empty() {
                return None;
            }
            meta.id = id;
            if meta.media_type.trim().is_empty() {
                meta.media_type = media_type.to_string();
            }
            meta.name = meta.name.trim().to_string();
            if meta.name.is_empty() {
                meta.name = meta.id.clone();
            }
            Some(meta)
        })
        .take(MAX_CATALOG_ITEMS)
        .collect();
    Ok(metas)
}

pub async fn fetch_meta(
    http: &HttpClient,
    addon: &InstalledAddon,
    media_type: &str,
    id: &str,
) -> Result<MetaDetail> {
    if !addon.manifest.supports_resource("meta", media_type) {
        return Err(LaflixError::InvalidAddon(format!(
            "{} has no meta resource for {media_type}",
            addon.manifest.name
        )));
    }
    let base = base_url(&addon.manifest_url)?;
    let url = base
        .join(&format!(
            "meta/{}/{}.json",
            encode_segment(media_type),
            encode_segment(id)
        ))
        .map_err(|err| LaflixError::InvalidAddon(format!("could not build meta URL: {err}")))?;
    let response: MetaResponse = http.get_json(url.as_str(), META_LIMIT).await?;
    let mut meta = response
        .meta
        .ok_or_else(|| LaflixError::NotFound(format!("no metadata for {media_type}/{id}")))?;
    if meta.preview.media_type.trim().is_empty() {
        meta.preview.media_type = media_type.to_string();
    }
    if meta.preview.id.trim().is_empty() {
        meta.preview.id = id.to_string();
    }
    if meta.preview.name.trim().is_empty() {
        meta.preview.name = meta.preview.id.clone();
    }
    if meta.videos.len() > MAX_VIDEOS {
        meta.videos.truncate(MAX_VIDEOS);
    }
    Ok(meta)
}

pub async fn fetch_streams(
    http: &HttpClient,
    addon: &InstalledAddon,
    media_type: &str,
    id: &str,
) -> Result<Vec<Stream>> {
    if !addon.manifest.supports_resource("stream", media_type) {
        return Err(LaflixError::InvalidAddon(format!(
            "{} has no stream resource for {media_type}",
            addon.manifest.name
        )));
    }
    let base = base_url(&addon.manifest_url)?;
    let url = base
        .join(&format!(
            "stream/{}/{}.json",
            encode_segment(media_type),
            encode_segment(id)
        ))
        .map_err(|err| LaflixError::InvalidAddon(format!("could not build stream URL: {err}")))?;
    let response: StreamResponse = http.get_json(url.as_str(), STREAM_LIMIT).await?;
    Ok(response
        .streams
        .into_iter()
        .filter(|stream| {
            stream.url.is_some() || stream.info_hash.is_some() || stream.external_url.is_some()
        })
        .take(MAX_STREAMS)
        .collect())
}

pub async fn fetch_subtitles(
    http: &HttpClient,
    addon: &InstalledAddon,
    media_type: &str,
    id: &str,
) -> Result<Vec<Subtitle>> {
    if !addon.manifest.supports_resource("subtitles", media_type) {
        return Err(LaflixError::InvalidAddon(format!(
            "{} has no subtitles resource for {media_type}",
            addon.manifest.name
        )));
    }
    let base = base_url(&addon.manifest_url)?;
    let url = base
        .join(&format!(
            "subtitles/{}/{}.json",
            encode_segment(media_type),
            encode_segment(id)
        ))
        .map_err(|err| {
            LaflixError::InvalidAddon(format!("could not build subtitles URL: {err}"))
        })?;
    let response: SubtitlesResponse = http.get_json(url.as_str(), SUBTITLES_LIMIT).await?;
    let subtitles = response
        .subtitles
        .into_iter()
        .filter(|subtitle| {
            subtitle
                .url
                .as_deref()
                .map(|url| {
                    let trimmed = url.trim().to_ascii_lowercase();
                    trimmed.starts_with("http://") || trimmed.starts_with("https://")
                })
                .unwrap_or(false)
        })
        .take(MAX_SUBTITLES)
        .collect();
    Ok(subtitles)
}

pub async fn download_subtitle(http: &HttpClient, url: &str) -> Result<Vec<u8>> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(LaflixError::InvalidAddon(
            "subtitle URL must use http or https".into(),
        ));
    }
    http.get_bytes(url, SUBTITLE_FILE_LIMIT).await
}

/// Fetch the community add-on collection and turn every valid entry into an
/// installable manifest. The transport URL is what gets fetched and validated
/// through the guarded HTTP client when the user actually installs it.
pub async fn fetch_community_addons(http: &HttpClient) -> Result<Vec<InstalledAddon>> {
    let value: Value = http
        .get_json(ADDONS_COLLECTION_URL, ADDONS_COLLECTION_LIMIT)
        .await
        .map_err(|err| LaflixError::InvalidAddon(format!("add-on browser fetch failed: {err}")))?;
    Ok(parse_community_addons(&value))
}

pub fn parse_community_addons(value: &Value) -> Vec<InstalledAddon> {
    let Some(entries) = value.as_array() else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for entry in entries {
        if out.len() >= MAX_COMMUNITY_ADDONS {
            break;
        }
        let Some(transport_url) = entry
            .get("transportUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| !url.is_empty())
        else {
            continue;
        };
        let Some(manifest_value) = entry.get("manifest") else {
            continue;
        };
        let Ok(manifest) = serde_json::from_value::<Manifest>(manifest_value.clone()) else {
            continue;
        };
        let Ok(manifest) = validate_manifest(manifest) else {
            continue;
        };
        if !seen.insert(manifest.id.clone()) {
            continue;
        }
        let Ok(manifest_url) = normalize_manifest_url(transport_url) else {
            continue;
        };
        out.push(InstalledAddon {
            manifest_url: manifest_url.to_string(),
            manifest,
            enabled: true,
            installed_at: String::new(),
        });
    }
    out
}

fn encode_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        let ch = byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "network test against live Cinemeta"]
    async fn live_cinemeta_catalog_and_meta() {
        let http = HttpClient::new(false);
        let addon = load_manifest(&http, "https://v3-cinemeta.strem.io/manifest.json")
            .await
            .expect("Cinemeta manifest");
        assert_eq!(addon.manifest.id, "com.linvo.cinemeta");
        assert!(!addon.manifest.catalogs.is_empty());
        let catalog = addon
            .manifest
            .catalogs
            .iter()
            .find(|catalog| catalog.media_type == "movie")
            .expect("movie catalog");
        let items = fetch_catalog(&http, &addon, &catalog.media_type, &catalog.id, &[])
            .await
            .expect("movie catalog items");
        assert!(!items.is_empty(), "Cinemeta returned no movies");
        let first = &items[0];
        assert!(!first.name.is_empty());
        let meta = fetch_meta(&http, &addon, &catalog.media_type, &first.id)
            .await
            .expect("movie metadata");
        assert!(!meta.preview.name.is_empty());
    }

    #[test]
    fn parses_detailed_resource_objects() {
        let raw = r#"{
            "id": "org.example.demo",
            "version": "1.0.0",
            "name": "Demo",
            "resources": [
                "catalog",
                { "name": "meta", "types": ["movie", "series"], "idPrefixes": ["tt"] },
                { "name": "stream", "types": ["movie"] }
            ],
            "types": ["movie", "series"],
            "catalogs": [
                { "type": "movie", "id": "top", "name": "Popular", "extra": [{ "name": "search", "isRequired": false }] }
            ]
        }"#;
        let manifest: Manifest = serde_json::from_str(raw).expect("manifest");
        assert!(manifest.supports_resource("catalog", "movie"));
        assert!(manifest.supports_resource("meta", "series"));
        assert!(manifest.supports_resource("stream", "movie"));
        assert!(!manifest.supports_resource("stream", "series"));
        assert!(manifest.catalogs[0].supports_search());
    }

    #[test]
    fn manifest_url_normalization() {
        let url = normalize_manifest_url("https://example.com").unwrap();
        assert_eq!(url.as_str(), "https://example.com/manifest.json");
        let url = normalize_manifest_url("https://example.com/addon/").unwrap();
        assert_eq!(url.as_str(), "https://example.com/addon/manifest.json");
        let url = normalize_manifest_url("https://example.com/cfg/manifest.json").unwrap();
        assert_eq!(url.as_str(), "https://example.com/cfg/manifest.json");
    }

    #[test]
    fn base_url_keeps_prefix() {
        let base = base_url("https://example.com/addon/manifest.json").unwrap();
        assert_eq!(base.as_str(), "https://example.com/addon/");
        let joined = base.join("catalog/movie/top.json").unwrap();
        assert_eq!(
            joined.as_str(),
            "https://example.com/addon/catalog/movie/top.json"
        );
    }

    #[tokio::test]
    async fn protocol_roundtrip_against_mock_addon() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buf[..n]);
                    let path = request
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let body = if path == "/addon/manifest.json" {
                        r#"{"id":"test.addon","version":"1.0.0","name":"Mock","description":"Mock addon","resources":["catalog","meta","stream","subtitles"],"types":["movie","series"],"catalogs":[{"type":"movie","id":"top","name":"Top","extra":[{"name":"search"}]}]}"#.to_string()
                    } else if path == "/addon/catalog/movie/top.json" {
                        r#"{"metas":[{"id":"tt1","type":"movie","name":"Alpha","poster":"https://example.com/a.jpg","releaseInfo":"2024"}]}"#.to_string()
                    } else if path.starts_with("/addon/catalog/movie/top/search=") {
                        r#"{"metas":[{"id":"tt2","type":"movie","name":"Alpha Result"}]}"#
                            .to_string()
                    } else if path == "/addon/meta/movie/tt1.json" {
                        r#"{"meta":{"id":"tt1","type":"movie","name":"Alpha","description":"First","videos":[]}}"#.to_string()
                    } else if path == "/addon/stream/movie/tt1.json" {
                        r#"{"streams":[{"name":"Mock","title":"1080p","url":"https://example.com/video.mp4"}]}"#.to_string()
                    } else if path == "/addon/subtitles/movie/tt1.json" {
                        format!(
                            r#"{{"subtitles":[{{"id":"1","url":"http://{addr}/addon/subs.srt","lang":"en","title":"English"}},{{"id":"2","url":"not-a-url","lang":"xx"}}]}}"#
                        )
                    } else if path == "/addon/subs.srt" {
                        "1\n00:00:01,000 --> 00:00:02,000\nHello subtitles\n".to_string()
                    } else {
                        "{}".to_string()
                    };
                    let status = if body == "{}" {
                        "404 Not Found"
                    } else {
                        "200 OK"
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        let base = format!("http://{addr}/addon/manifest.json");
        // Guard blocks loopback unless the user opted in.
        let guarded = HttpClient::new(false);
        assert!(matches!(
            guarded.get_bytes(&base, 1024).await,
            Err(LaflixError::Blocked(_))
        ));

        let http = HttpClient::new(true);
        let addon = load_manifest(&http, &base).await.expect("manifest");
        assert_eq!(addon.manifest.name, "Mock");

        let catalog = fetch_catalog(&http, &addon, "movie", "top", &[])
            .await
            .expect("catalog");
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].name, "Alpha");

        let search = fetch_catalog(&http, &addon, "movie", "top", &[("search", "alpha result")])
            .await
            .expect("search");
        assert_eq!(search[0].id, "tt2");

        let meta = fetch_meta(&http, &addon, "movie", "tt1")
            .await
            .expect("meta");
        assert_eq!(meta.preview.description.as_deref(), Some("First"));

        let streams = fetch_streams(&http, &addon, "movie", "tt1")
            .await
            .expect("streams");
        assert_eq!(streams.len(), 1);
        assert_eq!(
            streams[0].url.as_deref(),
            Some("https://example.com/video.mp4")
        );

        let subtitles = fetch_subtitles(&http, &addon, "movie", "tt1")
            .await
            .expect("subtitles");
        assert_eq!(subtitles.len(), 1);
        assert_eq!(subtitles[0].lang.as_deref(), Some("en"));
        assert_eq!(
            subtitles[0].url.as_deref(),
            Some(format!("http://{addr}/addon/subs.srt").as_str())
        );
        let bytes = download_subtitle(&http, &format!("http://{addr}/addon/subs.srt"))
            .await
            .expect("subtitle download");
        assert!(String::from_utf8_lossy(&bytes).contains("Hello subtitles"));

        server.abort();
    }

    #[test]
    fn parses_community_addon_collection() {
        let value: Value = serde_json::from_str(
            r#"[
              {"transportUrl":"https://example.com/manifest.json","manifest":{"id":"com.example.one","version":"1.0.0","name":"One","description":"First","resources":["catalog"],"types":["movie"],"catalogs":[]}},
              {"transportUrl":"https://example.com/manifest.json","manifest":{"id":"com.example.one","version":"1.1.0","name":"One dup"}},
              {"transportUrl":"ftp://bad.example/manifest.json","manifest":{"id":"com.example.bad","name":"Bad"}},
              {"transportUrl":"https://example.com/two","manifest":{"id":"com.example.two","version":"2.0.0","name":"Two","resources":["stream"],"types":["movie"]}}
            ]"#,
        )
        .expect("json");
        let addons = parse_community_addons(&value);
        assert_eq!(addons.len(), 2);
        assert_eq!(addons[0].manifest.name, "One");
        assert_eq!(
            addons[1].manifest_url,
            "https://example.com/two/manifest.json"
        );
        assert_eq!(addons[1].manifest.id, "com.example.two");
    }

    #[test]
    fn percent_encoding() {
        assert_eq!(encode_segment("a b"), "a%20b");
        assert_eq!(encode_segment("tt123:1:2"), "tt123%3A1%3A2");
    }
}
