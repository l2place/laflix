//! User-configured provider that turns URL entries / templates into candidates.
//!
//! HTTP headers configured in [`laflix_core::DirectUrlProviderConfig::headers`]
//! are deliberately **not** embedded in `StreamCandidate` — the core model has
//! no headers field. If header forwarding is wanted, the API layer must apply
//! `config.headers` itself when it starts playback; this crate never leaks
//! secrets into candidate payloads that the frontend receives.

use async_trait::async_trait;
use laflix_core::{
    DirectUrlEntry, DirectUrlProviderConfig, LaflixError, PlaybackCompatibility, ProviderKind,
    ProviderRecord, Result, SourceAvailability, SourceType, StreamBehaviorHints, StreamCandidate,
};
use url::Url;

use crate::fnv::short_hash;
use crate::normalize::non_empty_trimmed;
use crate::request::{ProviderRequest, StreamProvider};

/// `StreamProvider::kind()` value for direct-URL providers.
pub const DIRECT_URL_KIND: &str = "direct_url";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirectMode {
    Auto,
    Http,
    Hls,
    Dash,
}

impl DirectMode {
    fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(Self::Auto),
            "http" => Ok(Self::Http),
            "hls" => Ok(Self::Hls),
            "dash" => Ok(Self::Dash),
            other => Err(LaflixError::InvalidInput(format!(
                "unsupported direct URL provider mode '{other}': expected auto, http, hls or dash"
            ))),
        }
    }

    fn source_type(self, url: &Url) -> SourceType {
        match self {
            Self::Http => SourceType::Http,
            Self::Hls => SourceType::Hls,
            Self::Dash => SourceType::Dash,
            Self::Auto => {
                let path = url.path().to_ascii_lowercase();
                if path.ends_with(".m3u8") {
                    SourceType::Hls
                } else if path.ends_with(".mpd") {
                    SourceType::Dash
                } else {
                    SourceType::Http
                }
            }
        }
    }
}

/// Provider for `ProviderKind::DirectUrl` records. Construct with
/// [`DirectUrlProvider::new`], which validates the record's config.
#[derive(Debug, Clone)]
pub struct DirectUrlProvider {
    record_id: String,
    record_name: String,
    config: DirectUrlProviderConfig,
    mode: DirectMode,
}

impl DirectUrlProvider {
    /// Parse and validate a `DirectUrl` [`ProviderRecord`].
    ///
    /// Rejects a record of another kind, malformed config JSON, unsupported
    /// `mode`, entries with an empty `matchId` or a non-http(s)/hostless URL,
    /// a blank `urlTemplate`, and templates whose http(s) prefix or rendered
    /// shape cannot produce a valid URL.
    pub fn new(record: &ProviderRecord) -> Result<Self> {
        if record.kind != ProviderKind::DirectUrl {
            return Err(LaflixError::InvalidInput(format!(
                "provider '{}' is not a direct URL provider",
                record.id
            )));
        }
        let config: DirectUrlProviderConfig = serde_json::from_value(record.config.clone())
            .map_err(|err| {
                LaflixError::InvalidInput(format!("invalid direct URL provider config: {err}"))
            })?;
        let mode = DirectMode::parse(&config.mode)?;

        for (index, entry) in config.entries.iter().enumerate() {
            if entry.match_id.trim().is_empty() {
                return Err(LaflixError::InvalidInput(format!(
                    "direct URL entry {index} has an empty matchId"
                )));
            }
            validate_http_url(&entry.url).map_err(|reason| {
                LaflixError::InvalidInput(format!(
                    "direct URL entry {index} (matchId '{}') is invalid: {reason}",
                    entry.match_id.trim()
                ))
            })?;
        }

        if let Some(template) = config.url_template.as_deref() {
            let trimmed = template.trim();
            if trimmed.is_empty() {
                return Err(LaflixError::InvalidInput(
                    "direct URL provider urlTemplate must not be empty".to_string(),
                ));
            }
            let lower = trimmed.to_ascii_lowercase();
            if !(lower.starts_with("http://") || lower.starts_with("https://")) {
                return Err(LaflixError::InvalidInput(
                    "direct URL provider urlTemplate must start with http:// or https://"
                        .to_string(),
                ));
            }
            // Render once with representative values so templates that can
            // never produce a valid URL (bad host, illegal characters in the
            // literal parts, ...) are rejected at construction time.
            let sample = render_template(trimmed, &sample_request()).unwrap_or_default();
            validate_http_url(&sample).map_err(|reason| {
                LaflixError::InvalidInput(format!(
                    "direct URL provider urlTemplate is invalid: {reason}"
                ))
            })?;
        }

        Ok(Self {
            record_id: record.id.clone(),
            record_name: record.name.clone(),
            config,
            mode,
        })
    }

    fn build_candidate(
        &self,
        index: usize,
        url: &str,
        parsed: &Url,
        quality: Option<&str>,
        language: Option<&str>,
    ) -> StreamCandidate {
        let source_type = self.mode.source_type(parsed);
        let quality_owned = quality.map(str::to_string);
        let quality_or_type = quality_owned
            .clone()
            .unwrap_or_else(|| source_type.label().to_string());
        let filename = parsed
            .path_segments()
            .and_then(|mut segments| segments.next_back())
            .filter(|segment| !segment.is_empty())
            .map(str::to_string);
        StreamCandidate {
            id: format!("{}:{}:{}", self.record_id, index, short_hash(url)),
            provider_id: self.record_id.clone(),
            provider_name: self.record_name.clone(),
            addon_id: None,
            title: format!("{} — {}", self.record_name, quality_or_type),
            description: Some(format!("Direct URL provider · {}", source_type.label())),
            source_type,
            url: Some(url.to_string()),
            info_hash: None,
            quality: quality_owned,
            resolution: None,
            video_codec: None,
            audio_codec: None,
            language: language.map(str::to_string),
            size_bytes: None,
            size_text: None,
            seeders: None,
            subtitles: Vec::new(),
            availability: SourceAvailability::Unverified,
            compatibility: PlaybackCompatibility::Unknown,
            compatibility_note: None,
            score: 0.0,
            behavior_hints: StreamBehaviorHints {
                filename,
                ..Default::default()
            },
        }
    }
}

#[async_trait]
impl StreamProvider for DirectUrlProvider {
    fn id(&self) -> &str {
        &self.record_id
    }

    fn name(&self) -> &str {
        &self.record_name
    }

    fn kind(&self) -> &str {
        DIRECT_URL_KIND
    }

    async fn resolve(&self, req: &ProviderRequest) -> Result<Vec<StreamCandidate>> {
        let mut out = Vec::new();

        // 1. Explicit per-title entries. Every matching entry contributes a
        //    candidate; index in the id is the entry's position in the config
        //    so ids stay stable when sibling entries do not match.
        for (index, entry) in self.config.entries.iter().enumerate() {
            if !entry_matches(entry, req) {
                continue;
            }
            let raw_url = entry.url.trim();
            let parsed = match validate_http_url(raw_url) {
                Ok(parsed) => parsed,
                Err(reason) => {
                    tracing::warn!(
                        provider = %self.record_id,
                        index,
                        %reason,
                        "skipping direct URL entry with invalid URL"
                    );
                    continue;
                }
            };
            let quality = non_empty_trimmed(entry.quality.as_deref())
                .or_else(|| non_empty_trimmed(self.config.quality.as_deref()));
            let language = non_empty_trimmed(entry.language.as_deref())
                .or_else(|| non_empty_trimmed(self.config.language.as_deref()));
            out.push(self.build_candidate(index, raw_url, &parsed, quality, language));
        }
        if !out.is_empty() {
            return Ok(out);
        }

        // 2. Template fallback, only when no entry matched.
        let Some(template) = non_empty_trimmed(self.config.url_template.as_deref()) else {
            return Ok(out);
        };
        let Some(rendered) = render_template(template, req) else {
            // Template needs {season}/{episode} and the request is not episodic.
            return Ok(out);
        };
        let parsed = match validate_http_url(&rendered) {
            Ok(parsed) => parsed,
            Err(reason) => {
                tracing::warn!(
                    provider = %self.record_id,
                    %reason,
                    "direct URL template produced an invalid URL; skipping"
                );
                return Ok(out);
            }
        };
        let quality = non_empty_trimmed(self.config.quality.as_deref());
        let language = non_empty_trimmed(self.config.language.as_deref());
        out.push(self.build_candidate(0, &rendered, &parsed, quality, language));
        Ok(out)
    }
}

fn sample_request() -> ProviderRequest {
    ProviderRequest {
        media_type: "movie".to_string(),
        media_id: "tt0000000".to_string(),
        title: "SampleTitle".to_string(),
        year: None,
        season: Some(1),
        episode: Some(1),
        imdb_id: Some("tt0000000".to_string()),
    }
}

/// Validate an absolute http(s) URL with a host. Returns the parsed URL.
fn validate_http_url(raw: &str) -> std::result::Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL is empty".to_string());
    }
    let parsed = Url::parse(trimmed).map_err(|err| format!("not a valid URL ({err})"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(format!(
                "unsupported URL scheme '{other}' (only http and https are allowed)"
            ))
        }
    }
    if parsed.host_str().map(str::is_empty).unwrap_or(true) {
        return Err("URL has no host".to_string());
    }
    Ok(parsed)
}

fn entry_matches(entry: &DirectUrlEntry, req: &ProviderRequest) -> bool {
    let wanted = entry.match_id.trim();
    if wanted.is_empty() {
        return false;
    }
    let matches_media = wanted.eq_ignore_ascii_case(req.media_id.trim())
        || non_empty_trimmed(req.imdb_id.as_deref())
            .map(|imdb| wanted.eq_ignore_ascii_case(imdb))
            .unwrap_or(false);
    if !matches_media {
        return false;
    }
    if let Some(media_type) = non_empty_trimmed(entry.media_type.as_deref()) {
        if !media_type.eq_ignore_ascii_case(req.media_type.trim()) {
            return false;
        }
    }
    if let Some(season) = entry.season {
        if req.season != Some(season) {
            return false;
        }
    }
    if let Some(episode) = entry.episode {
        if req.episode != Some(episode) {
            return false;
        }
    }
    true
}

/// Render `{id}`, `{imdb_id}`, `{type}`, `{season}`, `{episode}`, `{title}` in
/// a single pass. Returns `None` when the template needs `{season}` or
/// `{episode}` and the request does not carry them. Unknown `{...}` sequences
/// are left verbatim so a later URL validation can reject them if invalid.
fn render_template(template: &str, req: &ProviderRequest) -> Option<String> {
    if template.contains("{season}") && req.season.is_none() {
        return None;
    }
    if template.contains("{episode}") && req.episode.is_none() {
        return None;
    }
    let id_value = non_empty_trimmed(req.imdb_id.as_deref()).unwrap_or_else(|| req.media_id.trim());
    // `byte_serialize` implements form-urlencoded encoding, where spaces become
    // '+'. In a URL path '+' is a literal plus, so rewrite encoded spaces to
    // %20 to get true percent-encoding that works in both paths and queries.
    let title_encoded: String = url::form_urlencoded::byte_serialize(req.title.as_bytes())
        .collect::<String>()
        .replace('+', "%20");

    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let key = &after[..close];
                let replacement: Option<String> = match key {
                    "id" | "imdb_id" => Some(id_value.to_string()),
                    "type" => Some(req.media_type.trim().to_string()),
                    "season" => req.season.map(|season| season.to_string()),
                    "episode" => req.episode.map(|episode| episode.to_string()),
                    "title" => Some(title_encoded.clone()),
                    _ => None,
                };
                match replacement {
                    Some(value) => out.push_str(&value),
                    None => {
                        out.push('{');
                        out.push_str(key);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                // Unbalanced '{': keep the remainder verbatim.
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use laflix_core::{ProviderKind, ProviderRecord};
    use serde_json::json;

    use super::*;

    fn record(id: &str, name: &str, config: serde_json::Value) -> ProviderRecord {
        ProviderRecord {
            id: id.to_string(),
            kind: ProviderKind::DirectUrl,
            name: name.to_string(),
            config,
            enabled: true,
            priority: 0,
            created_at: Utc::now(),
        }
    }

    fn request(media_type: &str, media_id: &str, title: &str) -> ProviderRequest {
        ProviderRequest {
            media_type: media_type.to_string(),
            media_id: media_id.to_string(),
            title: title.to_string(),
            year: None,
            season: None,
            episode: None,
            imdb_id: None,
        }
    }

    fn full_config() -> serde_json::Value {
        json!({
            "urlTemplate": "https://tmpl.example/{type}/{id}.m3u8",
            "mode": "auto",
            "quality": "1080p",
            "language": "English",
            "entries": [
                {
                    "matchId": "tt0816692",
                    "mediaType": "movie",
                    "url": "https://cdn.example/movie.mp4",
                    "quality": "720p",
                    "language": "French"
                },
                {
                    "matchId": "tt0816692",
                    "mediaType": "series",
                    "season": 1,
                    "episode": 2,
                    "url": "https://cdn.example/s01e02.m3u8"
                },
                {
                    "matchId": "tt9999999",
                    "url": "https://cdn.example/other.mp4"
                }
            ]
        })
    }

    #[test]
    fn new_rejects_wrong_kind_malformed_config_and_bad_values() {
        let mut wrong_kind = record("p", "Provider", json!({}));
        wrong_kind.kind = ProviderKind::LocalLibrary;
        assert!(matches!(
            DirectUrlProvider::new(&wrong_kind),
            Err(LaflixError::InvalidInput(_))
        ));

        // `entries` has the wrong JSON type.
        let bad_shape = record("p", "Provider", json!({ "entries": "nope" }));
        assert!(matches!(
            DirectUrlProvider::new(&bad_shape),
            Err(LaflixError::InvalidInput(_))
        ));

        let bad_mode = record("p", "Provider", json!({ "mode": "rtmp" }));
        let err = DirectUrlProvider::new(&bad_mode).unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));
        assert!(err.to_string().contains("mode"));

        for bad_url in [
            "ftp://host/file.mp4",
            "not a url",
            "https://",
            "",
            "   ",
            "/relative/file.mp4",
            "file:///c:/movie.mp4",
        ] {
            let rec = record("p", "Provider", json!({ "entries": [{ "matchId": "tt1", "url": bad_url }] }));
            assert!(
                matches!(DirectUrlProvider::new(&rec), Err(LaflixError::InvalidInput(_))),
                "URL {bad_url:?} should be rejected"
            );
        }

        let blank_match = record(
            "p",
            "Provider",
            json!({ "entries": [{ "matchId": "  ", "url": "https://cdn.example/a.mp4" }] }),
        );
        assert!(matches!(
            DirectUrlProvider::new(&blank_match),
            Err(LaflixError::InvalidInput(_))
        ));

        for bad_template in [
            json!(""),
            json!("   "),
            json!("/relative/{id}.m3u8"),
            json!("ftp://host/{id}.mp4"),
            json!("magnet:?xt=urn:btih:{id}"),
            json!("https://bad host.example/{id}"),
        ] {
            let rec = record("p", "Provider", json!({ "urlTemplate": bad_template }));
            assert!(
                matches!(DirectUrlProvider::new(&rec), Err(LaflixError::InvalidInput(_))),
                "template {bad_template:?} should be rejected"
            );
        }
    }

    #[test]
    fn new_accepts_defaults_and_static_or_placeholder_templates() {
        // Empty object → defaults (mode auto, no entries, no template).
        assert!(DirectUrlProvider::new(&record("p", "Provider", json!({}))).is_ok());
        assert!(DirectUrlProvider::new(&record(
            "p",
            "Provider",
            json!({ "urlTemplate": "https://static.example/movie.mp4" })
        ))
        .is_ok());
        assert!(DirectUrlProvider::new(&record(
            "p",
            "Provider",
            json!({ "urlTemplate": "https://static.example/{title}.mp4", "mode": "HLS" })
        ))
        .is_ok());
    }

    #[tokio::test]
    async fn matching_entry_is_used_and_template_is_not() {
        let provider = DirectUrlProvider::new(&record("p1", "My Provider", full_config())).unwrap();
        assert_eq!(provider.id(), "p1");
        assert_eq!(provider.name(), "My Provider");
        assert_eq!(provider.kind(), "direct_url");

        let mut req = request("movie", "tt0816692", "Interstellar");
        req.imdb_id = Some("tt0816692".into());
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        let c = &out[0];
        assert_eq!(c.provider_id, "p1");
        assert_eq!(c.provider_name, "My Provider");
        assert_eq!(c.addon_id, None);
        assert_eq!(c.id, format!("p1:0:{}", short_hash("https://cdn.example/movie.mp4")));
        assert_eq!(c.title, "My Provider — 720p");
        assert_eq!(c.description.as_deref(), Some("Direct URL provider · HTTP"));
        assert_eq!(c.source_type, SourceType::Http);
        assert_eq!(c.url.as_deref(), Some("https://cdn.example/movie.mp4"));
        assert_eq!(c.quality.as_deref(), Some("720p"));
        assert_eq!(c.language.as_deref(), Some("French"));
        assert_eq!(c.availability, SourceAvailability::Unverified);
        assert_eq!(c.compatibility, PlaybackCompatibility::Unknown);
        assert_eq!(c.score, 0.0);
        assert_eq!(c.behavior_hints.filename.as_deref(), Some("movie.mp4"));
        assert!(c.subtitles.is_empty());
        assert_eq!(c.info_hash, None);
        // Deterministic across calls.
        assert_eq!(provider.resolve(&req).await.unwrap(), out);
    }

    #[tokio::test]
    async fn episodic_entry_matches_only_requested_episode_and_uses_entry_index() {
        let provider = DirectUrlProvider::new(&record("p1", "My Provider", full_config())).unwrap();

        let mut req = request("series", "tt0816692:1:2", "Interstellar Show");
        req.imdb_id = Some("tt0816692".into());
        req.season = Some(1);
        req.episode = Some(2);
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        let c = &out[0];
        // Entry index 1, no entry quality → config quality "1080p", auto → .m3u8 = Hls.
        assert_eq!(c.id, format!("p1:1:{}", short_hash("https://cdn.example/s01e02.m3u8")));
        assert_eq!(c.title, "My Provider — 1080p");
        assert_eq!(c.source_type, SourceType::Hls);
        assert_eq!(c.quality.as_deref(), Some("1080p"));
        assert_eq!(c.language.as_deref(), Some("English"));
        assert_eq!(c.behavior_hints.filename.as_deref(), Some("s01e02.m3u8"));

        // Wrong episode: no entry matches → template fallback (no {season} /
        // {episode} placeholders there, so it renders with the preferred id).
        req.episode = Some(3);
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].url.as_deref(), Some("https://tmpl.example/series/tt0816692.m3u8"));
        assert_eq!(out[0].source_type, SourceType::Hls);
        assert_eq!(out[0].title, "My Provider — 1080p");
        assert_eq!(out[0].id, format!("p1:0:{}", short_hash("https://tmpl.example/series/tt0816692.m3u8")));

        // media_type filter: a series-marked entry never matches a movie request.
        let movie_req = request("movie", "tt0816692", "Interstellar");
        let out = movie_req_with_episode(&provider, movie_req, 1, 2).await;
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].url.as_deref(), Some("https://cdn.example/movie.mp4"));
    }

    async fn movie_req_with_episode(
        provider: &DirectUrlProvider,
        mut req: ProviderRequest,
        season: u32,
        episode: u32,
    ) -> Vec<StreamCandidate> {
        req.season = Some(season);
        req.episode = Some(episode);
        provider.resolve(&req).await.unwrap()
    }

    #[tokio::test]
    async fn match_id_matches_media_id_or_imdb_id_case_insensitively() {
        let provider = DirectUrlProvider::new(&record("p1", "P", full_config())).unwrap();

        // Series-style media_id matched through imdb_id.
        let mut req = request("series", "stremio:custom:42", "X");
        req.imdb_id = Some("TT0816692".into());
        req.season = Some(1);
        req.episode = Some(2);
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].url.as_deref(), Some("https://cdn.example/s01e02.m3u8"));

        // Direct media_id match. The movie entry is restricted to movies, the
        // series entry needs season/episode → a plain series request falls
        // through to the template with the media_id as {id}.
        let req = request("series", "tt0816692", "X");
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].url.as_deref(),
            Some("https://tmpl.example/series/tt0816692.m3u8")
        );
    }

    #[tokio::test]
    async fn template_renders_all_placeholders_and_encodes_title() {
        let config = json!({
            "urlTemplate": "https://tmpl.example/search?q={title}&id={id}&imdb={imdb_id}&t={type}&s={season}&e={episode}&static=1",
            "mode": "auto",
            "quality": "4K",
            "language": "Russian"
        });
        let provider = DirectUrlProvider::new(&record("p2", "Template Provider", config)).unwrap();

        let mut req = request("series", "series-123", "Spider-Man: No Way Home");
        req.season = Some(2);
        req.episode = Some(10);
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        let c = &out[0];
        assert_eq!(
            c.url.as_deref(),
            Some("https://tmpl.example/search?q=Spider-Man%3A%20No%20Way%20Home&id=series-123&imdb=series-123&t=series&s=2&e=10&static=1")
        );
        assert_eq!(c.source_type, SourceType::Http);
        assert_eq!(c.title, "Template Provider — 4K");
        assert_eq!(c.quality.as_deref(), Some("4K"));
        assert_eq!(c.language.as_deref(), Some("Russian"));
        assert_eq!(c.behavior_hints.filename.as_deref(), Some("search"));

        // imdb_id is preferred for both {id} and {imdb_id} when present.
        let mut req2 = request("movie", "stremio:movie:7", "Title");
        req2.imdb_id = Some("tt0133093".into());
        req2.season = Some(1);
        req2.episode = Some(2);
        let out = provider.resolve(&req2).await.unwrap();
        let url = out[0].url.as_deref().unwrap();
        assert!(url.contains("id=tt0133093&imdb=tt0133093&t=movie&s=1&e=2"), "{url}");
        assert!(url.starts_with("https://tmpl.example/search?q=Title&"));
    }

    #[tokio::test]
    async fn template_requiring_season_or_episode_is_skipped_for_movies() {
        let config = json!({ "urlTemplate": "https://tmpl.example/s{season}/e{episode}.mp4" });
        let provider = DirectUrlProvider::new(&record("p", "Template", config)).unwrap();

        let req = request("movie", "tt1", "Movie");
        assert!(provider.resolve(&req).await.unwrap().is_empty());

        let mut episodic = request("series", "tt1", "Show");
        episodic.season = Some(1);
        let out = provider.resolve(&episodic).await.unwrap();
        assert!(out.is_empty(), "episode missing → template skipped");

        episodic.episode = Some(4);
        let out = provider.resolve(&episodic).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].url.as_deref(), Some("https://tmpl.example/s1/e4.mp4"));
        assert_eq!(out[0].source_type, SourceType::Http);
    }

    #[tokio::test]
    async fn mode_forces_source_type_and_auto_uses_extension() {
        let entry_url = "https://cdn.example/stream.bin";

        // mode hls forces HLS even for an extensionless URL.
        let config = json!({
            "mode": "hls",
            "entries": [{ "matchId": "tt1", "url": entry_url }]
        });
        let provider = DirectUrlProvider::new(&record("p", "P", config)).unwrap();
        let out = provider.resolve(&request("movie", "tt1", "M")).await.unwrap();
        assert_eq!(out[0].source_type, SourceType::Hls);
        assert_eq!(out[0].title, "P — HLS");
        assert_eq!(out[0].description.as_deref(), Some("Direct URL provider · HLS"));
        assert_eq!(out[0].behavior_hints.filename.as_deref(), Some("stream.bin"));

        // mode dash forces DASH even for .m3u8.
        let config = json!({ "mode": "dash", "urlTemplate": "https://cdn.example/live.m3u8" });
        let provider = DirectUrlProvider::new(&record("p", "P", config)).unwrap();
        let out = provider.resolve(&request("movie", "tt1", "M")).await.unwrap();
        assert_eq!(out[0].source_type, SourceType::Dash);
        assert_eq!(out[0].title, "P — MPEG-DASH");

        // mode http forces HTTP even for .mpd.
        let config = json!({ "mode": "http", "urlTemplate": "https://cdn.example/live.mpd?v=2" });
        let provider = DirectUrlProvider::new(&record("p", "P", config)).unwrap();
        let out = provider.resolve(&request("movie", "tt1", "M")).await.unwrap();
        assert_eq!(out[0].source_type, SourceType::Http);

        // auto: .mpd → Dash, .m3u8 with query → Hls, other → Http.
        let config = json!({ "urlTemplate": "https://cdn.example/live.mpd?x=1" });
        let provider = DirectUrlProvider::new(&record("p", "P", config)).unwrap();
        let out = provider.resolve(&request("movie", "tt1", "M")).await.unwrap();
        assert_eq!(out[0].source_type, SourceType::Dash);

        let config = json!({ "urlTemplate": "https://cdn.example/live.m3u8?x=1#frag" });
        let provider = DirectUrlProvider::new(&record("p", "P", config)).unwrap();
        let out = provider.resolve(&request("movie", "tt1", "M")).await.unwrap();
        assert_eq!(out[0].source_type, SourceType::Hls);

        // mode defaults to auto when omitted.
        let config = json!({ "urlTemplate": "https://cdn.example/video.mp4" });
        let provider = DirectUrlProvider::new(&record("p", "P", config)).unwrap();
        let out = provider.resolve(&request("movie", "tt1", "M")).await.unwrap();
        assert_eq!(out[0].source_type, SourceType::Http);
    }

    #[tokio::test]
    async fn multiple_matching_entries_each_produce_a_candidate() {
        let config = json!({
            "entries": [
                { "matchId": "tt1", "url": "https://cdn.example/a.1080p.mp4", "quality": "1080p", "language": "English" },
                { "matchId": "tt1", "url": "https://cdn.example/a.720p.m3u8", "quality": "720p", "language": "Spanish" },
                { "matchId": "tt2", "url": "https://cdn.example/b.mp4" }
            ]
        });
        let provider = DirectUrlProvider::new(&record("p", "Multi", config)).unwrap();
        let out = provider.resolve(&request("movie", "tt1", "M")).await.unwrap();
        assert_eq!(out.len(), 2);
        assert!(out[0].id.starts_with("p:0:"));
        assert!(out[1].id.starts_with("p:1:"));
        assert_eq!(out[0].source_type, SourceType::Http);
        assert_eq!(out[1].source_type, SourceType::Hls);
        assert_eq!(out[1].title, "Multi — 720p");
    }

    #[tokio::test]
    async fn entry_quality_and_language_fall_back_to_config_values() {
        let config = json!({
            "quality": "1080p",
            "language": "German",
            "entries": [
                { "matchId": "tt1", "url": "https://cdn.example/a.mp4" },
                { "matchId": "tt1", "url": "https://cdn.example/b.mp4", "quality": "480p", "language": "Italian" }
            ]
        });
        let provider = DirectUrlProvider::new(&record("p", "P", config)).unwrap();
        let out = provider.resolve(&request("movie", "tt1", "M")).await.unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].quality.as_deref(), Some("1080p"));
        assert_eq!(out[0].language.as_deref(), Some("German"));
        assert_eq!(out[0].title, "P — 1080p");
        assert_eq!(out[1].quality.as_deref(), Some("480p"));
        assert_eq!(out[1].language.as_deref(), Some("Italian"));
    }

    #[tokio::test]
    async fn unmatched_request_returns_empty_ok() {
        let provider = DirectUrlProvider::new(&record("p1", "P", full_config())).unwrap();
        let mut req = request("movie", "tt0000001", "Nothing");
        // With a template, an unmatched id still renders a template candidate.
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].url.as_deref(), Some("https://tmpl.example/movie/tt0000001.m3u8"));

        // Without a template nothing matches → empty Ok, never an error.
        let no_template = record(
            "p2",
            "P",
            json!({ "entries": [{ "matchId": "tt0816692", "url": "https://cdn.example/a.mp4" }] }),
        );
        let provider = DirectUrlProvider::new(&no_template).unwrap();
        req.media_id = "tt0000001".into();
        assert!(provider.resolve(&req).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn template_that_renders_invalid_url_is_skipped() {
        // Host contains {id}: valid for the construction sample ("tt0000000"),
        // invalid for a media id containing a space, so resolve skips it with a
        // warning instead of erroring.
        let config = json!({ "urlTemplate": "https://{id}.example/stream.mp4" });
        let provider = DirectUrlProvider::new(&record("p", "P", config)).unwrap();
        let out = provider
            .resolve(&request("movie", "bad host", "M"))
            .await
            .unwrap();
        assert!(out.is_empty());

        let out = provider
            .resolve(&request("movie", "tt1234567", "M"))
            .await
            .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].url.as_deref(),
            Some("https://tt1234567.example/stream.mp4")
        );
    }

    #[test]
    fn template_rendering_handles_unknown_and_unbalanced_placeholders() {
        let req = request("movie", "tt1", "A B");
        assert_eq!(
            render_template("https://x.example/{unknown}/tail", &req).as_deref(),
            Some("https://x.example/{unknown}/tail")
        );
        assert_eq!(
            render_template("https://x.example/{id", &req).as_deref(),
            Some("https://x.example/{id")
        );
        // Rendering is single-pass: braces introduced by unknown placeholders
        // or values are never re-expanded.
        assert_eq!(
            render_template("https://x.example/{{id}}", &req).as_deref(),
            Some("https://x.example/{{id}}")
        );
    }
}
