use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use laflix_core::{LaflixError, Result, Settings, SourceType};

use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/settings", get(get_settings).put(put_settings))
}

/// Validate and normalize a settings document. Shared by `PUT /api/settings`
/// and backup restore so both paths enforce the same invariants.
pub fn validate_settings(mut s: Settings) -> Result<Settings> {
    let err = |msg: &str| LaflixError::Validation(msg.to_string());

    // General
    s.general.language = s.general.language.trim().to_string();
    if s.general.language.is_empty() || s.general.language.chars().count() > 16 {
        return Err(LaflixError::Validation("language tag must be 1-16 characters".into()));
    }
    if !matches!(s.general.default_page.as_str(), "home" | "discover" | "library") {
        return Err(err("defaultPage must be home, discover or library"));
    }
    if !matches!(s.general.startup_behavior.as_str(), "home" | "restore_last") {
        return Err(err("startupBehavior must be home or restore_last"));
    }

    // Playback
    if !matches!(
        s.playback.preferred_quality.as_str(),
        "auto" | "4k" | "2160p" | "1080p" | "720p" | "480p"
    ) {
        return Err(err("preferredQuality is not a recognized quality"));
    }
    if !matches!(s.playback.player_engine.as_str(), "embedded" | "auto" | "mpv") {
        return Err(err("playerEngine must be embedded, auto or mpv"));
    }
    if !matches!(s.playback.resume_behavior.as_str(), "always" | "ask" | "never") {
        return Err(err("resumeBehavior must be always, ask or never"));
    }
    if !(75..=200).contains(&s.playback.subtitle_scale) {
        return Err(err("subtitleScale must be between 75 and 200"));
    }
    if !(80..=99).contains(&s.playback.completed_threshold) {
        return Err(err("completedThreshold must be between 80 and 99"));
    }
    if !(1..=120).contains(&s.playback.skip_seconds) {
        return Err(err("skipSeconds must be between 1 and 120"));
    }
    if !(5..=600).contains(&s.playback.skip_long_seconds) {
        return Err(err("skipLongSeconds must be between 5 and 600"));
    }
    s.playback.preferred_audio_language = s.playback.preferred_audio_language.trim().to_string();
    s.playback.subtitle_language = s.playback.subtitle_language.trim().to_string();

    // Streaming
    if !matches!(
        s.streaming.max_quality.as_str(),
        "auto" | "4k" | "2160p" | "1080p" | "720p" | "480p"
    ) {
        return Err(err("maxQuality is not a recognized quality"));
    }
    // Clean language preferences: trim, drop empties, dedupe (case-insensitive), cap 12.
    let mut langs: Vec<String> = Vec::new();
    for lang in s.streaming.preferred_languages {
        let l = lang.trim().to_string();
        if !l.is_empty() && l.chars().count() <= 24 && !langs.iter().any(|x| x.eq_ignore_ascii_case(&l)) {
            langs.push(l);
        }
    }
    langs.truncate(12);
    s.streaming.preferred_languages = langs;

    let mut prefs: Vec<SourceType> = Vec::new();
    for t in s.streaming.source_preferences {
        if !prefs.contains(&t) {
            prefs.push(t);
        }
    }
    if prefs.is_empty() {
        prefs = SourceType::default_preference();
    }
    s.streaming.source_preferences = prefs;

    s.streaming.torrent_download_dir = s.streaming.torrent_download_dir.trim().to_string();
    if s.streaming.torrent_download_dir.chars().count() > 500 {
        return Err(err("torrentDownloadDir is too long"));
    }
    if let Some(kbps) = s.streaming.torrent_max_download_kbps {
        if kbps < 64 {
            return Err(err("torrentMaxDownloadKbps must be at least 64 KiB/s or null for unlimited"));
        }
        if kbps > 10_000_000 {
            return Err(err("torrentMaxDownloadKbps is unreasonably large"));
        }
    }
    // Uploads are disabled at the engine level; never persist a non-zero value.
    s.streaming.torrent_max_upload_kbps = 0;
    if let Some(port) = s.streaming.torrent_listen_port {
        if !(1024..=65535).contains(&port) {
            return Err(err("torrentListenPort must be between 1024 and 65535, or empty for automatic"));
        }
    }
    s.streaming.torrent_piece_deadline_ms = s.streaming.torrent_piece_deadline_ms.clamp(5_000, 120_000);
    s.streaming.addon_timeout_seconds = s.streaming.addon_timeout_seconds.clamp(5, 120);

    // Add-ons
    s.addons.health_check_interval_minutes = s.addons.health_check_interval_minutes.clamp(5, 1440);

    // Appearance
    if !matches!(s.appearance.theme.as_str(), "dark" | "black") {
        return Err(err("theme must be dark or black"));
    }
    let accent = s.appearance.accent_color.trim().to_string();
    if accent.len() != 7
        || !accent.starts_with('#')
        || !accent[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err(err("accentColor must be a #RRGGBB hex color"));
    }
    s.appearance.accent_color = accent.to_ascii_uppercase();
    if !matches!(s.appearance.poster_size.as_str(), "sm" | "md" | "lg") {
        return Err(err("posterSize must be sm, md or lg"));
    }
    if !matches!(s.appearance.tv_mode.as_str(), "auto" | "on" | "off") {
        return Err(err("tvMode must be auto, on or off"));
    }
    if !matches!(s.appearance.backdrop_quality.as_str(), "high" | "medium" | "low") {
        s.appearance.backdrop_quality = "high".into();
    }

    Ok(s)
}

async fn get_settings(State(state): State<AppState>) -> ApiResult<Json<Settings>> {
    Ok(Json(state.db.get_settings().await.map_err(ApiError::from)?))
}

async fn put_settings(
    State(state): State<AppState>,
    Json(body): Json<Settings>,
) -> ApiResult<Json<Settings>> {
    let validated = validate_settings(body).map_err(ApiError::from)?;
    state.db.save_settings(&validated).await.map_err(ApiError::from)?;

    // Apply live-capable settings right away. Add-on timeout / local-network
    // permission are baked into the add-on HTTP client and apply on restart.
    if let Some(torrent) = &state.torrent {
        if let Err(err) = torrent.set_download_limit(validated.streaming.torrent_max_download_kbps).await {
            tracing::warn!(%err, "could not apply download limit to torrent engine");
        }
    }
    Ok(Json(validated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_validate_and_upload_is_forced_to_zero() {
        let mut s = Settings::default();
        s.streaming.torrent_max_upload_kbps = 500;
        let out = validate_settings(s).unwrap();
        assert_eq!(out.streaming.torrent_max_upload_kbps, 0);
    }

    #[test]
    fn invalid_values_are_rejected() {
        let mut s = Settings::default();
        s.playback.completed_threshold = 10;
        assert!(validate_settings(s).is_err());

        let mut s = Settings::default();
        s.appearance.accent_color = "red".into();
        assert!(validate_settings(s).is_err());

        let mut s = Settings::default();
        s.streaming.torrent_max_download_kbps = Some(1);
        assert!(validate_settings(s).is_err());

        let mut s = Settings::default();
        s.streaming.torrent_listen_port = Some(80);
        assert!(validate_settings(s).is_err());

        let mut s = Settings::default();
        s.general.default_page = "evil".into();
        assert!(validate_settings(s).is_err());
    }

    #[test]
    fn skip_durations_validate_and_keep_defaults() {
        let defaults = Settings::default();
        assert_eq!(defaults.playback.skip_seconds, 10);
        assert_eq!(defaults.playback.skip_long_seconds, 30);
        // Older stored settings without the skip fields deserialize to defaults.
        let old: Settings = serde_json::from_value(serde_json::json!({
            "playback": { "preferredQuality": "1080p", "playerEngine": "embedded" }
        }))
        .unwrap();
        assert_eq!(old.playback.skip_seconds, 10);
        assert_eq!(old.playback.skip_long_seconds, 30);

        let mut s = Settings::default();
        s.playback.skip_seconds = 0;
        assert!(validate_settings(s).is_err());
        let mut s = Settings::default();
        s.playback.skip_seconds = 121;
        assert!(validate_settings(s).is_err());
        let mut s = Settings::default();
        s.playback.skip_seconds = 15;
        s.playback.skip_long_seconds = 4;
        assert!(validate_settings(s).is_err());
        let mut s = Settings::default();
        s.playback.skip_seconds = 15;
        s.playback.skip_long_seconds = 601;
        assert!(validate_settings(s).is_err());
        let mut s = Settings::default();
        s.playback.skip_seconds = 15;
        s.playback.skip_long_seconds = 60;
        let out = validate_settings(s).unwrap();
        assert_eq!(out.playback.skip_seconds, 15);
        assert_eq!(out.playback.skip_long_seconds, 60);
    }

    #[test]
    fn normalization_dedupes_preferences() {
        let mut s = Settings::default();
        s.streaming.preferred_languages = vec![" en ".into(), "EN".into(), "".into(), "fr".into()];
        s.streaming.source_preferences = vec![SourceType::Http, SourceType::Http, SourceType::Magnet];
        let out = validate_settings(s).unwrap();
        assert_eq!(out.streaming.preferred_languages, vec!["en", "fr"]);
        assert_eq!(out.streaming.source_preferences, vec![SourceType::Http, SourceType::Magnet]);
    }
}
