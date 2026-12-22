use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::future::join_all;
use laflix_core::{
    LaflixError, MediaSummary, MediaType, PlaybackCapabilities, ResolvePreferences, StreamsResponse,
    SubtitleRef, Video,
};
use laflix_providers::{ProviderRegistry, ProviderRequest};
use laflix_resolver::Resolver;
use laflix_security::{build_http_client, fetch_limited_bytes, validate_url_resolved, UrlPolicy};
use laflix_subtitles::{convert_to_vtt, detect_format, parse, SubtitleFormat};
use serde::{Deserialize, Serialize};

use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/streams/{media_type}/{id}", get(streams))
        .route("/api/subtitles/{media_type}/{id}", get(subtitle_tracks))
        .route("/api/subtitles/convert", post(convert_subtitle))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StreamsQuery {
    season: Option<u32>,
    episode: Option<u32>,
    episode_id: Option<String>,
    title: Option<String>,
    year: Option<String>,
}

fn is_episodic(media_type: &str) -> bool {
    MediaType::parse(media_type).is_episodic()
}

fn target_video_id(base_id: &str, media_type: &str, season: Option<u32>, episode: Option<u32>, episode_id: Option<&str>) -> String {
    if let Some(id) = episode_id.map(str::trim).filter(|s| !s.is_empty()) {
        return id.to_string();
    }
    if is_episodic(media_type) {
        if let (Some(s), Some(e)) = (season, episode) {
            return format!("{base_id}:{s}:{e}");
        }
    }
    base_id.to_string()
}

fn year_from_media(media: &MediaSummary) -> Option<String> {
    media
        .year
        .clone()
        .or_else(|| media.release_info.clone())
        .map(|s| {
            // Extract the first 4-digit year from release info like "2014–2019".
            let digits: String = s.chars().filter(|c| c.is_ascii_digit()).take(4).collect();
            if digits.len() == 4 { digits } else { s }
        })
}

async fn streams(
    State(state): State<AppState>,
    Path((media_type, id)): Path<(String, String)>,
    Query(query): Query<StreamsQuery>,
) -> ApiResult<Json<StreamsResponse>> {
    if media_type.trim().is_empty() || id.trim().is_empty() {
        return Err(ApiError(LaflixError::InvalidInput("type and id are required".into())));
    }

    // Metadata is optional for stream resolution: if no metadata add-on knows
    // this title we still try stream add-ons and user providers with the data
    // the caller supplied.
    let detail = state.metadata.meta(&media_type, &id).await.ok();
    let (mut media, videos) = match detail {
        Some(detail) => (detail.media, detail.videos),
        None => {
            let mut m = MediaSummary::new(&id, MediaType::parse(&media_type), query.title.clone().unwrap_or_else(|| id.clone()));
            m.year = query.year.clone();
            m.release_info = query.year.clone();
            (m, Vec::new())
        }
    };

    let target_id = target_video_id(&id, &media_type, query.season, query.episode, query.episode_id.as_deref());
    let episode: Option<Video> = if let Some(ep_id) = query.episode_id.as_deref() {
        videos.iter().find(|v| v.id == ep_id).cloned()
    } else if let (Some(s), Some(e)) = (query.season, query.episode) {
        videos.iter().find(|v| v.season == Some(s) && v.episode == Some(e)).cloned()
    } else {
        None
    };

    let request = ProviderRequest {
        media_type: media_type.clone(),
        media_id: target_id,
        title: media.name.clone(),
        year: year_from_media(&media),
        season: query.season,
        episode: query.episode,
        imdb_id: Some(id.clone()),
    };

    let records: Vec<laflix_core::ProviderRecord> = match state.db.list_providers().await {
        Ok(records) => records
            .iter()
            .map(|record| crate::secrets::decrypt_provider(&state.secret_key, record))
            .collect(),
        Err(err) => {
            tracing::warn!(%err, "provider lookup failed; continuing with add-on streams only");
            Vec::new()
        }
    };
    let providers = ProviderRegistry::build(state.addons.clone(), &records);
    let providers_queried: Vec<String> = providers.iter().map(|p| p.name().to_string()).collect();

    let settings = state.db.get_settings().await.unwrap_or_default();
    let prefs = ResolvePreferences {
        auto_select: settings.streaming.auto_select_source,
        preferred_quality: settings.streaming.max_quality.clone(),
        preferred_languages: settings.streaming.preferred_languages.clone(),
        source_preferences: settings.streaming.source_preferences.clone(),
    };
    let caps = PlaybackCapabilities {
        mpv_available: state.player.engine_available(),
        torrent_engine_available: state.torrent_available(),
    };

    let outcome = Resolver::resolve(&providers, &request, &prefs, &caps).await;

    if let Ok(maps) = state.db.enrichment_maps().await {
        laflix_database::Database::apply_enrichment(&maps, &mut media);
    }

    Ok(Json(StreamsResponse {
        media,
        episode,
        sources: outcome.sources,
        providers_queried,
        warnings: outcome.warnings,
    }))
}

// ----------------------------------------------------------------- subtitles

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubtitlesQuery {
    season: Option<u32>,
    episode: Option<u32>,
    episode_id: Option<String>,
    video_hash: Option<String>,
    video_size: Option<u64>,
    filename: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrackDto {
    pub id: String,
    pub addon_id: Option<String>,
    pub addon_name: Option<String>,
    pub url: String,
    pub lang: String,
    pub label: String,
    pub format: String,
}

fn format_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    let ext = path.rsplit('.').next().unwrap_or("");
    match ext {
        "srt" => "srt".into(),
        "vtt" => "vtt".into(),
        "ass" => "ass".into(),
        "ssa" => "ssa".into(),
        _ => String::new(),
    }
}

async fn subtitle_tracks(
    State(state): State<AppState>,
    Path((media_type, id)): Path<(String, String)>,
    Query(query): Query<SubtitlesQuery>,
) -> ApiResult<Json<Vec<SubtitleTrackDto>>> {
    let target_id = target_video_id(&id, &media_type, query.season, query.episode, query.episode_id.as_deref());
    let mut extra: Vec<(String, String)> = Vec::new();
    if let Some(hash) = query.video_hash.filter(|v| !v.trim().is_empty()) {
        extra.push(("videoHash".into(), hash));
    }
    if let Some(size) = query.video_size {
        extra.push(("videoSize".into(), size.to_string()));
    }
    if let Some(name) = query.filename.filter(|v| !v.trim().is_empty()) {
        extra.push(("filename".into(), name));
    }

    let eligible: Vec<_> = state
        .addons
        .list()
        .into_iter()
        .filter(|addon| {
            addon.enabled
                && addon.permissions.network
                && addon.permissions.permits_resource("subtitles")
                && addon.manifest.supports_resource("subtitles", &media_type, &target_id)
        })
        .collect();

    let fetches = eligible.into_iter().map(|addon| {
        let manager = state.addons.clone();
        let media_type = media_type.clone();
        let target_id = target_id.clone();
        let extra = extra.clone();
        async move {
            let result = tokio::time::timeout(
                Duration::from_secs(15),
                manager.client().fetch_subtitles(&addon, &media_type, &target_id, &extra),
            )
            .await;
            (addon, result)
        }
    });

    let mut out: Vec<SubtitleTrackDto> = Vec::new();
    for (addon, result) in join_all(fetches).await {
        match result {
            Ok(Ok(tracks)) => {
                for (index, track) in tracks.into_iter().enumerate() {
                    let label = track
                        .label
                        .clone()
                        .filter(|l| !l.trim().is_empty())
                        .unwrap_or_else(|| {
                            if track.lang.trim().is_empty() {
                                format!("Subtitle {}", index + 1)
                            } else {
                                track.lang.clone()
                            }
                        });
                    let format = track
                        .format
                        .clone()
                        .filter(|f| !f.trim().is_empty())
                        .unwrap_or_else(|| format_from_url(&track.url));
                    out.push(SubtitleTrackDto {
                        id: format!("{}:{}", addon.id, track.id),
                        addon_id: Some(addon.id.clone()),
                        addon_name: Some(addon.name.clone()),
                        url: track.url.clone(),
                        lang: track.lang.clone(),
                        label,
                        format,
                    });
                }
            }
            Ok(Err(err)) => tracing::debug!(addon = %addon.id, %err, "subtitle add-on failed"),
            Err(_) => tracing::debug!(addon = %addon.id, "subtitle add-on timed out"),
        }
    }
    Ok(Json(out))
}

#[derive(Debug, Deserialize)]
struct ConvertSubtitleRequest {
    url: String,
    #[serde(default)]
    format: Option<String>,
}

#[derive(Debug, Serialize)]
struct ConvertSubtitleResponse {
    vtt: String,
    cues: usize,
}

async fn convert_subtitle(
    State(state): State<AppState>,
    Json(body): Json<ConvertSubtitleRequest>,
) -> ApiResult<Json<ConvertSubtitleResponse>> {
    let settings = state.db.get_settings().await.unwrap_or_default();
    let policy = UrlPolicy {
        allow_private_network: settings.addons.allow_local_network_addons,
    };
    let url = validate_url_resolved(body.url.trim(), &policy)
        .await
        .map_err(ApiError::from)?;
    let client = build_http_client(policy, Duration::from_secs(20)).map_err(ApiError::from)?;
    let (bytes, _) = fetch_limited_bytes(&client, &url, &policy, 8 * 1024 * 1024)
        .await
        .map_err(ApiError::from)?;
    let text = String::from_utf8_lossy(&bytes).to_string();
    let requested = body
        .format
        .as_deref()
        .and_then(parse_format_hint);
    let format = requested.unwrap_or_else(|| detect_format(Some(url.as_str()), &text));
    let cues = parse(&text, Some(format)).map_err(|e| ApiError(LaflixError::Validation(e.to_string())))?;
    let vtt = convert_to_vtt(&text, Some(format)).map_err(|e| ApiError(LaflixError::Validation(e.to_string())))?;
    Ok(Json(ConvertSubtitleResponse { vtt, cues: cues.len() }))
}

fn parse_format_hint(value: &str) -> Option<SubtitleFormat> {
    match value.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "srt" => Some(SubtitleFormat::Srt),
        "vtt" | "webvtt" => Some(SubtitleFormat::Vtt),
        "ass" => Some(SubtitleFormat::Ass),
        "ssa" => Some(SubtitleFormat::Ssa),
        _ => None,
    }
}

// Keep Subtitles Track reference type used for clarity in docs/tests.
#[allow(dead_code)]
fn _subtitle_ref_marker(_: Option<SubtitleRef>) {}
