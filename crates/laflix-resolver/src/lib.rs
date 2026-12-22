//! Central stream resolver for LAFLIX.
//!
//! [`Resolver::resolve`] queries every provider concurrently, tolerates
//! individual provider failures (collected as warnings), then hands every
//! candidate to [`Resolver::finalize`], which dedupes, assigns playback
//! compatibility against the local engine capabilities, scores candidates
//! deterministically, sorts them and picks the single recommended source.
//!
//! Nothing is labelled "available" or "recommended" without evidence: remote
//! sources stay `Unverified`, external/unknown targets stay `Unknown`, and a
//! candidate is only recommended when its playback path is `Supported`, it is
//! not `Unavailable`, and it carries a playable target (URL or torrent hash).

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use futures::future::join_all;
use laflix_core::{
    PlaybackCapabilities, PlaybackCompatibility, ResolveOutcome, ResolvePreferences,
    SourceAvailability, SourceType, StreamCandidate,
};
use laflix_providers::{
    canonical_language, language_forms, ProviderRequest, StreamProvider,
};

/// Cap applied to the seeder bonus; 5000 seeders yields the full +20.
const MAX_SEEDERS_FOR_SCORE: u32 = 5000;
const SEEDERS_PER_POINT: f32 = 250.0;

/// Note used whenever mpv is required but missing. Kept verbatim from the
/// internal contract because the UI surfaces it.
const NOTE_MPV_MISSING: &str = "mpv playback engine not found";
/// Note used whenever a torrent/magnet source needs the torrent engine.
const NOTE_TORRENT_MISSING: &str = "torrent engine not available";
/// Note for external targets (YouTube, ...): LAFLIX cannot verify playability.
const NOTE_EXTERNAL_TARGET: &str = "external target — LAFLIX cannot verify playability";
/// Note for candidates with no resolvable target type.
const NOTE_UNKNOWN_TARGET: &str = "unknown source type — LAFLIX cannot verify playability";
/// Note for a local-library file that no longer exists on disk.
const NOTE_LOCAL_FILE_MISSING: &str = "file not found";

pub struct Resolver;

impl Resolver {
    /// Query every provider concurrently (`join_all`). A failing provider
    /// contributes one warning (`"{provider name}: {error}"`) and never aborts
    /// the request. Candidates are merged in provider order, then passed to
    /// [`Resolver::finalize`]; collected warnings are carried on the outcome.
    pub async fn resolve(
        providers: &[Arc<dyn StreamProvider>],
        request: &ProviderRequest,
        prefs: &ResolvePreferences,
        caps: &PlaybackCapabilities,
    ) -> ResolveOutcome {
        let futures = providers.iter().map(|provider| provider.resolve(request));
        let results = join_all(futures).await;

        let mut candidates: Vec<StreamCandidate> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();
        for (provider, result) in providers.iter().zip(results.into_iter()) {
            match result {
                Ok(mut list) => candidates.append(&mut list),
                Err(err) => warnings.push(format!("{}: {}", provider.name(), err)),
            }
        }

        let mut outcome = Self::finalize(candidates, prefs, caps);
        outcome.warnings = warnings;
        outcome
    }

    /// Pure merge/dedupe + compatibility + scoring + ordering + recommendation.
    /// `warnings` is always empty here; [`Resolver::resolve`] fills it.
    pub fn finalize(
        candidates: Vec<StreamCandidate>,
        prefs: &ResolvePreferences,
        caps: &PlaybackCapabilities,
    ) -> ResolveOutcome {
        let mut sources = dedupe(candidates);
        for candidate in &mut sources {
            apply_compatibility(candidate, caps);
            candidate.score = score_candidate(candidate, prefs);
        }

        sources.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.id.cmp(&b.id))
        });

        let recommended = sources
            .iter()
            .find(|candidate| is_recommendable(candidate))
            .map(|candidate| candidate.id.clone());

        ResolveOutcome {
            sources,
            recommended,
            warnings: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Dedupe
// ---------------------------------------------------------------------------

type DedupeKey = (SourceType, String, Option<String>, Option<String>);

fn dedupe_key(candidate: &StreamCandidate) -> DedupeKey {
    let target = candidate
        .url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .or_else(|| {
            candidate
                .info_hash
                .as_deref()
                .map(str::trim)
                .filter(|hash| !hash.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_default();
    (
        candidate.source_type,
        target,
        candidate.quality.clone(),
        candidate.resolution.clone(),
    )
}

/// Rank used to choose between duplicates: more seeders first, then larger
/// size. Missing values count as zero; equal ranks keep the first candidate.
fn duplicate_rank(candidate: &StreamCandidate) -> (u32, u64) {
    (
        candidate.seeders.unwrap_or(0),
        candidate.size_bytes.unwrap_or(0),
    )
}

fn dedupe(candidates: Vec<StreamCandidate>) -> Vec<StreamCandidate> {
    let mut kept: Vec<StreamCandidate> = Vec::with_capacity(candidates.len());
    let mut index_by_key: HashMap<DedupeKey, usize> = HashMap::new();
    for candidate in candidates {
        let key = dedupe_key(&candidate);
        match index_by_key.get(&key) {
            Some(&index) => {
                if duplicate_rank(&candidate) > duplicate_rank(&kept[index]) {
                    kept[index] = candidate;
                }
            }
            None => {
                index_by_key.insert(key, kept.len());
                kept.push(candidate);
            }
        }
    }
    kept
}

// ---------------------------------------------------------------------------
// Compatibility
// ---------------------------------------------------------------------------

fn local_file_exists(url: Option<&str>) -> bool {
    url.map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| Path::new(path).is_file())
        .unwrap_or(false)
}

/// Fill `availability` (local existence check), `compatibility` and
/// `compatibility_note` on a candidate from the local engine capabilities.
fn apply_compatibility(candidate: &mut StreamCandidate, caps: &PlaybackCapabilities) {
    let mut availability = candidate.availability;
    let mut note: Option<String> = None;
    let mut local_missing = false;

    // Rule: Local file missing → Unavailable, note "file not found".
    if candidate.source_type == SourceType::Local && !local_file_exists(candidate.url.as_deref()) {
        availability = SourceAvailability::Unavailable;
        local_missing = true;
    }

    let mut compatibility = match candidate.source_type {
        SourceType::Http
        | SourceType::Hls
        | SourceType::Dash
        | SourceType::Local
        | SourceType::PersonalMedia => {
            if caps.mpv_available {
                PlaybackCompatibility::Supported
            } else {
                note = Some(NOTE_MPV_MISSING.to_string());
                PlaybackCompatibility::Unavailable
            }
        }
        SourceType::Magnet | SourceType::Torrent => {
            if caps.mpv_available && caps.torrent_engine_available {
                PlaybackCompatibility::Supported
            } else {
                let mut missing: Vec<&str> = Vec::new();
                if !caps.mpv_available {
                    missing.push(NOTE_MPV_MISSING);
                }
                if !caps.torrent_engine_available {
                    missing.push(NOTE_TORRENT_MISSING);
                }
                note = Some(missing.join("; "));
                PlaybackCompatibility::Unavailable
            }
        }
        SourceType::External => {
            note = Some(NOTE_EXTERNAL_TARGET.to_string());
            PlaybackCompatibility::Unknown
        }
        SourceType::Unknown => {
            note = Some(NOTE_UNKNOWN_TARGET.to_string());
            PlaybackCompatibility::Unknown
        }
    };

    // Rule: any candidate whose availability is Unavailable cannot be played.
    if availability == SourceAvailability::Unavailable {
        compatibility = PlaybackCompatibility::Unavailable;
        if local_missing {
            note = Some(NOTE_LOCAL_FILE_MISSING.to_string());
        }
    }

    candidate.availability = availability;
    candidate.compatibility = compatibility;
    candidate.compatibility_note = note;
}

// ---------------------------------------------------------------------------
// Scoring
// ---------------------------------------------------------------------------

fn normalize_quality_token(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "4k" | "uhd" => "2160p".to_string(),
        "fhd" | "fullhd" | "full hd" => "1080p".to_string(),
        other => other.to_string(),
    }
}

fn quality_points(candidate: &StreamCandidate, preferred_quality: &str) -> f32 {
    let preferred = preferred_quality.trim();
    let preference_active = !preferred.is_empty() && !preferred.eq_ignore_ascii_case("auto");
    if preference_active {
        let wanted = normalize_quality_token(preferred);
        let matches = [candidate.resolution.as_deref(), candidate.quality.as_deref()]
            .into_iter()
            .flatten()
            .any(|value| normalize_quality_token(value) == wanted);
        if matches {
            return 25.0;
        }
    }
    let effective = candidate
        .resolution
        .as_deref()
        .or(candidate.quality.as_deref())
        .map(normalize_quality_token);
    match effective.as_deref() {
        Some("2160p") => 8.0,
        Some("1440p") => 6.0,
        Some("1080p") => 10.0,
        Some("720p") => 5.0,
        Some("480p") => 2.0,
        _ => 0.0,
    }
}

/// Case-insensitive, word-boundary substring check. Boundaries are Unicode
/// alphanumeric checks: "en" matches "Movie.EN.1080p" but not "Seven".
fn contains_word_boundary(haystack_lower: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() || needle_lower.len() > haystack_lower.len() {
        return false;
    }
    let mut offset = 0;
    while let Some(relative) = haystack_lower[offset..].find(needle_lower) {
        let start = offset + relative;
        let end = start + needle_lower.len();
        let before_ok = haystack_lower[..start]
            .chars()
            .next_back()
            .map(|c| !c.is_alphanumeric())
            .unwrap_or(true);
        let after_ok = haystack_lower[end..]
            .chars()
            .next()
            .map(|c| !c.is_alphanumeric())
            .unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
        match haystack_lower[start..].chars().next() {
            Some(ch) => offset = start + ch.len_utf8(),
            None => break,
        }
    }
    false
}

fn language_points(candidate: &StreamCandidate, preferred_languages: &[String]) -> f32 {
    if preferred_languages.is_empty() {
        return 0.0;
    }
    let title_lower = candidate.title.to_lowercase();
    let description_lower = candidate.description.as_deref().map(str::to_lowercase);
    let candidate_language = candidate
        .language
        .as_deref()
        .map(str::trim)
        .filter(|lang| !lang.is_empty());
    let candidate_lower = candidate_language.map(str::to_lowercase);
    let candidate_canonical = candidate_language.and_then(canonical_language);

    for preferred in preferred_languages {
        let forms = language_forms(preferred);
        if forms.is_empty() {
            continue;
        }
        if let Some(candidate_lower) = candidate_lower.as_deref() {
            if forms.iter().any(|form| form == candidate_lower) {
                return 12.0;
            }
        }
        if let (Some(candidate_canonical), Some(preferred_canonical)) =
            (candidate_canonical, canonical_language(preferred))
        {
            if candidate_canonical == preferred_canonical {
                return 12.0;
            }
        }
        if forms
            .iter()
            .any(|form| contains_word_boundary(&title_lower, form))
        {
            return 12.0;
        }
        if let Some(description) = description_lower.as_deref() {
            if forms
                .iter()
                .any(|form| contains_word_boundary(description, form))
            {
                return 12.0;
            }
        }
    }
    0.0
}

fn score_candidate(candidate: &StreamCandidate, prefs: &ResolvePreferences) -> f32 {
    let mut score = 0.0_f32;

    // Availability: Available +40 / Unverified +5 / Unavailable -200.
    score += match candidate.availability {
        SourceAvailability::Available => 40.0,
        SourceAvailability::Unverified => 5.0,
        SourceAvailability::Unavailable => -200.0,
    };

    // Compatibility: Supported +30 / Unknown -10 / Unavailable -200.
    score += match candidate.compatibility {
        PlaybackCompatibility::Supported => 30.0,
        PlaybackCompatibility::Unknown => -10.0,
        PlaybackCompatibility::Unavailable => -200.0,
    };

    // Source type preference: (len - position) * 6; unlisted types get 0.
    // The first position wins when a type is listed twice.
    if let Some(position) = prefs
        .source_preferences
        .iter()
        .position(|source_type| *source_type == candidate.source_type)
    {
        score += (prefs.source_preferences.len() - position) as f32 * 6.0;
    }

    score += quality_points(candidate, &prefs.preferred_quality);
    score += language_points(candidate, &prefs.preferred_languages);

    // Seeders: min(seeders, 5000) / 250, up to +20.
    if let Some(seeders) = candidate.seeders {
        score += seeders.min(MAX_SEEDERS_FOR_SCORE) as f32 / SEEDERS_PER_POINT;
    }

    if candidate.size_bytes.is_some() {
        score += 1.0;
    }
    if !candidate.subtitles.is_empty() {
        score += 2.0;
    }

    // f32 arithmetic; rounding to 3 decimals keeps serialized scores tidy and
    // deterministic across builds.
    (score * 1000.0).round() / 1000.0
}

// ---------------------------------------------------------------------------
// Recommendation
// ---------------------------------------------------------------------------

fn has_playable_target(candidate: &StreamCandidate) -> bool {
    let has_url = candidate
        .url
        .as_deref()
        .map(str::trim)
        .map(|url| !url.is_empty())
        .unwrap_or(false);
    if has_url {
        return true;
    }
    // A torrent with an info hash but no prebuilt magnet URL is still playable
    // through the torrent engine.
    candidate.source_type.is_torrent_like()
        && candidate
            .info_hash
            .as_deref()
            .map(str::trim)
            .map(|hash| !hash.is_empty())
            .unwrap_or(false)
}

fn is_recommendable(candidate: &StreamCandidate) -> bool {
    candidate.compatibility == PlaybackCompatibility::Supported
        && candidate.availability != SourceAvailability::Unavailable
        && has_playable_target(candidate)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    use std::sync::Arc;

    use async_trait::async_trait;
    use laflix_core::{
        LaflixError, PlaybackCapabilities, PlaybackCompatibility, ResolvePreferences, Result,
        SourceAvailability, SourceType, StreamBehaviorHints, StreamCandidate, SubtitleRef,
    };
    use laflix_providers::{ProviderRequest, StreamProvider};

    use super::*;

    const NO_CAPS: PlaybackCapabilities = PlaybackCapabilities {
        mpv_available: false,
        torrent_engine_available: false,
    };
    const MPV_ONLY: PlaybackCapabilities = PlaybackCapabilities {
        mpv_available: true,
        torrent_engine_available: false,
    };
    const MPV_AND_TORRENT: PlaybackCapabilities = PlaybackCapabilities {
        mpv_available: true,
        torrent_engine_available: true,
    };

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(tag: &str) -> Self {
            let n = TEMP_COUNTER.fetch_add(1, AtomicOrdering::SeqCst);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let mut path = std::env::temp_dir();
            path.push(format!(
                "laflix-resolver-{tag}-{}-{n}-{nanos}.mp4",
                std::process::id()
            ));
            std::fs::write(&path, b"laflix").expect("write temp file");
            Self { path }
        }

        fn url(&self) -> String {
            self.path.to_string_lossy().into_owned()
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    fn candidate(id: &str, source_type: SourceType) -> StreamCandidate {
        StreamCandidate {
            id: id.to_string(),
            provider_id: "test-provider".to_string(),
            provider_name: "Test Provider".to_string(),
            addon_id: None,
            title: format!("Source {id}"),
            description: None,
            source_type,
            url: Some(format!("https://cdn.example/{id}.mp4")),
            info_hash: None,
            quality: None,
            resolution: None,
            video_codec: None,
            audio_codec: None,
            language: None,
            size_bytes: None,
            size_text: None,
            seeders: None,
            subtitles: Vec::new(),
            availability: SourceAvailability::Unverified,
            compatibility: PlaybackCompatibility::Unknown,
            compatibility_note: None,
            score: 0.0,
            behavior_hints: StreamBehaviorHints::default(),
        }
    }

    fn prefs(
        quality: &str,
        languages: &[&str],
        sources: Vec<SourceType>,
    ) -> ResolvePreferences {
        ResolvePreferences {
            auto_select: true,
            preferred_quality: quality.to_string(),
            preferred_languages: languages.iter().map(|s| s.to_string()).collect(),
            source_preferences: sources,
        }
    }

    /// Empty language list and `auto` quality so only explicit factors score.
    fn neutral_prefs(sources: Vec<SourceType>) -> ResolvePreferences {
        prefs("auto", &[], sources)
    }

    fn by_id<'a>(outcome: &'a ResolveOutcome, id: &str) -> &'a StreamCandidate {
        outcome
            .sources
            .iter()
            .find(|candidate| candidate.id == id)
            .unwrap_or_else(|| panic!("candidate {id} missing"))
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-3,
            "expected {expected}, got {actual}"
        );
    }

    // ---- capabilities -----------------------------------------------------

    #[test]
    fn no_caps_marks_every_source_unavailable_and_recommends_nothing() {
        let local_file = TempFile::new("nocaps-ok");
        let mut local_ok = candidate("local-ok", SourceType::Local);
        local_ok.url = Some(local_file.url());
        local_ok.availability = SourceAvailability::Available;
        let mut local_missing = candidate("local-missing", SourceType::Local);
        local_missing.url = Some("Z:/definitely/not/here/movie.mkv".to_string());
        local_missing.availability = SourceAvailability::Available;

        let mut unknown = candidate("unknown", SourceType::Unknown);
        unknown.availability = SourceAvailability::Unverified;

        let candidates = vec![
            candidate("http", SourceType::Http),
            candidate("hls", SourceType::Hls),
            candidate("dash", SourceType::Dash),
            candidate("personal", SourceType::PersonalMedia),
            local_ok,
            local_missing,
            candidate("magnet", SourceType::Magnet),
            candidate("torrent", SourceType::Torrent),
            candidate("external", SourceType::External),
            unknown,
        ];
        let outcome = Resolver::finalize(candidates, &neutral_prefs(vec![]), &NO_CAPS);
        assert_eq!(outcome.recommended, None);
        assert!(outcome.warnings.is_empty());

        for id in ["http", "hls", "dash", "personal", "local-ok"] {
            let c = by_id(&outcome, id);
            assert_eq!(c.compatibility, PlaybackCompatibility::Unavailable, "{id}");
            assert_eq!(
                c.compatibility_note.as_deref(),
                Some("mpv playback engine not found"),
                "{id}"
            );
            assert_ne!(c.availability, SourceAvailability::Unavailable, "{id}");
        }

        let missing = by_id(&outcome, "local-missing");
        assert_eq!(missing.availability, SourceAvailability::Unavailable);
        assert_eq!(missing.compatibility, PlaybackCompatibility::Unavailable);
        assert_eq!(missing.compatibility_note.as_deref(), Some("file not found"));

        for id in ["magnet", "torrent"] {
            let c = by_id(&outcome, id);
            assert_eq!(c.compatibility, PlaybackCompatibility::Unavailable, "{id}");
            let note = c.compatibility_note.as_deref().unwrap_or("");
            assert!(note.contains("mpv playback engine not found"), "{id}: {note}");
            assert!(note.contains("torrent engine not available"), "{id}: {note}");
        }

        let external = by_id(&outcome, "external");
        assert_eq!(external.compatibility, PlaybackCompatibility::Unknown);
        assert_eq!(
            external.compatibility_note.as_deref(),
            Some("external target — LAFLIX cannot verify playability")
        );
        assert_eq!(external.availability, SourceAvailability::Unverified);

        let unknown = by_id(&outcome, "unknown");
        assert_eq!(unknown.compatibility, PlaybackCompatibility::Unknown);
        assert!(unknown
            .compatibility_note
            .as_deref()
            .unwrap_or("")
            .contains("unknown source type"));
    }

    #[test]
    fn mpv_only_supports_direct_and_local_but_not_torrents() {
        let local_file = TempFile::new("mpv-only");
        let mut local = candidate("local", SourceType::Local);
        local.url = Some(local_file.url());
        local.availability = SourceAvailability::Available;

        let candidates = vec![
            candidate("http", SourceType::Http),
            candidate("hls", SourceType::Hls),
            candidate("dash", SourceType::Dash),
            candidate("personal", SourceType::PersonalMedia),
            local,
            candidate("magnet", SourceType::Magnet),
            candidate("torrent", SourceType::Torrent),
            candidate("external", SourceType::External),
        ];
        let outcome = Resolver::finalize(candidates, &neutral_prefs(vec![]), &MPV_ONLY);

        for id in ["http", "hls", "dash", "personal", "local"] {
            let c = by_id(&outcome, id);
            assert_eq!(c.compatibility, PlaybackCompatibility::Supported, "{id}");
            assert_eq!(c.compatibility_note, None, "{id}");
        }
        for id in ["magnet", "torrent"] {
            let c = by_id(&outcome, id);
            assert_eq!(c.compatibility, PlaybackCompatibility::Unavailable, "{id}");
            let note = c.compatibility_note.as_deref().unwrap_or("");
            assert_eq!(note, "torrent engine not available", "{id}");
        }
        assert_eq!(
            by_id(&outcome, "external").compatibility,
            PlaybackCompatibility::Unknown
        );
        // An existing local file is Available (+40), so it outranks the remote
        // Unverified direct sources and is recommended.
        for id in ["http", "hls", "dash", "personal"] {
            assert_close(by_id(&outcome, id).score, 35.0);
        }
        assert_close(by_id(&outcome, "local").score, 70.0);
        assert_eq!(outcome.recommended.as_deref(), Some("local"));
    }

    #[test]
    fn mpv_only_recommends_supported_direct_sources_not_external() {
        let outcome = Resolver::finalize(
            vec![candidate("ext", SourceType::External), candidate("http", SourceType::Http)],
            &neutral_prefs(vec![]),
            &MPV_ONLY,
        );
        // http: 5 + 30 = 35; ext: 5 - 10 = -5.
        assert_eq!(outcome.sources[0].id, "http");
        assert_eq!(outcome.recommended.as_deref(), Some("http"));
        assert_eq!(outcome.sources[1].id, "ext");
        assert_close(outcome.sources[0].score, 35.0);
        assert_close(outcome.sources[1].score, -5.0);
    }

    #[test]
    fn mpv_and_torrent_makes_magnet_and_torrent_supported() {
        let outcome = Resolver::finalize(
            vec![
                candidate("magnet", SourceType::Magnet),
                candidate("torrent", SourceType::Torrent),
            ],
            &neutral_prefs(vec![SourceType::Magnet]),
            &MPV_AND_TORRENT,
        );
        for id in ["magnet", "torrent"] {
            let c = by_id(&outcome, id);
            assert_eq!(c.compatibility, PlaybackCompatibility::Supported, "{id}");
            assert_eq!(c.compatibility_note, None, "{id}");
        }
        // magnet: 5 + 30 + (1-0)*6 = 41; torrent: 5 + 30 + 0 = 35.
        assert_eq!(outcome.sources[0].id, "magnet");
        assert_close(by_id(&outcome, "magnet").score, 41.0);
        assert_close(by_id(&outcome, "torrent").score, 35.0);
        assert_eq!(outcome.recommended.as_deref(), Some("magnet"));
    }

    // ---- preferences ------------------------------------------------------

    #[test]
    fn http_preferred_over_magnet_by_default_order() {
        let prefs = neutral_prefs(SourceType::default_preference());
        let outcome = Resolver::finalize(
            vec![candidate("magnet", SourceType::Magnet), candidate("http", SourceType::Http)],
            &prefs,
            &MPV_AND_TORRENT,
        );
        // http: 5+30+54=89; magnet: 5+30+36=71.
        assert_eq!(outcome.sources[0].id, "http");
        assert_close(by_id(&outcome, "http").score, 89.0);
        assert_close(by_id(&outcome, "magnet").score, 71.0);
        assert_eq!(outcome.recommended.as_deref(), Some("http"));

        // With no preference for http the order flips.
        let magnet_first = neutral_prefs(vec![SourceType::Magnet, SourceType::Http]);
        let outcome = Resolver::finalize(
            vec![candidate("magnet", SourceType::Magnet), candidate("http", SourceType::Http)],
            &magnet_first,
            &MPV_AND_TORRENT,
        );
        assert_eq!(outcome.sources[0].id, "magnet");
        // magnet: 5+30+12=47; http: 5+30+6=41.
        assert_close(by_id(&outcome, "magnet").score, 47.0);
        assert_close(by_id(&outcome, "http").score, 41.0);
    }

    #[test]
    fn unlisted_source_types_get_no_preference_points() {
        let outcome = Resolver::finalize(
            vec![
                candidate("http", SourceType::Http),
                candidate("hls", SourceType::Hls),
            ],
            &neutral_prefs(vec![SourceType::Hls]),
            &MPV_ONLY,
        );
        assert_close(by_id(&outcome, "hls").score, 5.0 + 30.0 + 6.0);
        assert_close(by_id(&outcome, "http").score, 5.0 + 30.0);
        assert_eq!(outcome.sources[0].id, "hls");

        // Duplicate entries in the preference list use the first position.
        let dup = neutral_prefs(vec![
            SourceType::Hls,
            SourceType::Http,
            SourceType::Hls,
            SourceType::Http,
        ]);
        let outcome = Resolver::finalize(
            vec![
                candidate("http", SourceType::Http),
                candidate("hls", SourceType::Hls),
            ],
            &dup,
            &MPV_ONLY,
        );
        // hls pos 0 → 4*6=24; http pos 1 → 3*6=18.
        assert_close(by_id(&outcome, "hls").score, 35.0 + 24.0);
        assert_close(by_id(&outcome, "http").score, 35.0 + 18.0);
    }

    #[test]
    fn quality_preference_bonus_and_resolution_base_table() {
        let mk = |id: &str, resolution: Option<&str>, quality: Option<&str>| {
            let mut c = candidate(id, SourceType::Http);
            c.resolution = resolution.map(str::to_string);
            c.quality = quality.map(str::to_string);
            c
        };
        let sources = vec![SourceType::Http];

        // preferred "1080p" → exact match gives +25 instead of the base.
        let outcome = Resolver::finalize(
            vec![
                mk("1080p", Some("1080p"), Some("1080p")),
                mk("720p", Some("720p"), Some("720p")),
                mk("2160p", Some("2160p"), Some("4K")),
                mk("480p", Some("480p"), Some("480p")),
                mk("1440p", Some("1440p"), Some("1440p")),
                mk("none", None, None),
            ],
            &prefs("1080p", &[], sources.clone()),
            &MPV_ONLY,
        );
        let base = 5.0 + 30.0 + 6.0; // Unverified + Supported + only preference
        assert_close(by_id(&outcome, "1080p").score, base + 25.0);
        assert_close(by_id(&outcome, "2160p").score, base + 8.0);
        assert_close(by_id(&outcome, "1440p").score, base + 6.0);
        assert_close(by_id(&outcome, "720p").score, base + 5.0);
        assert_close(by_id(&outcome, "480p").score, base + 2.0);
        assert_close(by_id(&outcome, "none").score, base);
        let order: Vec<&str> = outcome.sources.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(order, vec!["1080p", "2160p", "1440p", "720p", "480p", "none"]);

        // "auto" disables the exact-match bonus; base table applies (1080p +10).
        let outcome = Resolver::finalize(
            vec![
                mk("1080p", Some("1080p"), Some("1080p")),
                mk("2160p", Some("2160p"), Some("4K")),
            ],
            &prefs("auto", &[], sources.clone()),
            &MPV_ONLY,
        );
        assert_close(by_id(&outcome, "1080p").score, base + 10.0);
        assert_close(by_id(&outcome, "2160p").score, base + 8.0);

        // Empty preferred quality behaves like auto.
        let outcome = Resolver::finalize(
            vec![mk("1080p", Some("1080p"), None)],
            &prefs("", &[], sources.clone()),
            &MPV_ONLY,
        );
        assert_close(by_id(&outcome, "1080p").score, base + 10.0);

        // "4K" / "2160p" / "uhd" are equivalent against resolution or quality.
        for pref in ["4k", "4K", "2160p", "UHD"] {
            let outcome = Resolver::finalize(
                vec![
                    mk("res", Some("2160p"), None),
                    mk("qual", None, Some("4K")),
                    mk("both", Some("2160p"), Some("4K")),
                    mk("720p", Some("720p"), Some("720p")),
                ],
                &prefs(pref, &[], sources.clone()),
                &MPV_ONLY,
            );
            for id in ["res", "qual", "both"] {
                assert_close(by_id(&outcome, id).score, base + 25.0);
            }
            assert_close(by_id(&outcome, "720p").score, base + 5.0);
        }

        // Exact match also beats base when preferred is 720p.
        let outcome = Resolver::finalize(
            vec![
                mk("1080p", Some("1080p"), None),
                mk("720p", Some("720p"), None),
            ],
            &prefs("720p", &[], sources),
            &MPV_ONLY,
        );
        assert_close(by_id(&outcome, "720p").score, base + 25.0);
        assert_close(by_id(&outcome, "1080p").score, base + 10.0);
        assert_eq!(outcome.sources[0].id, "720p");
    }

    #[test]
    fn language_bonus_matches_label_code_and_title_or_description_words() {
        let base = 5.0 + 30.0 + 6.0; // Unverified + Supported + [Http] preference

        let mut english_label = candidate("en-label", SourceType::Http);
        english_label.language = Some("English".into());

        let mut russian_title = candidate("ru-title", SourceType::Http);
        russian_title.title = "Movie.Russian.1080p".into();

        let mut seven_title = candidate("seven", SourceType::Http);
        seven_title.title = "Seven.1995.1080p".into();

        let mut multi_lang = candidate("multi", SourceType::Http);
        multi_lang.language = Some("Multi".into());

        let mut spanish_desc = candidate("es-desc", SourceType::Http);
        spanish_desc.description = Some("Audio: Spanish (Latino)".into());

        let list = vec![
            english_label.clone(),
            russian_title.clone(),
            seven_title.clone(),
            multi_lang.clone(),
            spanish_desc.clone(),
        ];
        let sources = vec![SourceType::Http];

        // Preferred code "en" matches label "English" and never "Seven".
        let outcome = Resolver::finalize(list.clone(), &prefs("auto", &["en"], sources.clone()), &MPV_ONLY);
        assert_close(by_id(&outcome, "en-label").score, base + 12.0);
        assert_close(by_id(&outcome, "seven").score, base);
        assert_close(by_id(&outcome, "ru-title").score, base);
        assert_close(by_id(&outcome, "multi").score, base);
        assert_close(by_id(&outcome, "es-desc").score, base);

        // Preferred code "ru" matches "Russian" in the title.
        let outcome = Resolver::finalize(list.clone(), &prefs("auto", &["ru"], sources.clone()), &MPV_ONLY);
        assert_close(by_id(&outcome, "ru-title").score, base + 12.0);
        assert_close(by_id(&outcome, "en-label").score, base);

        // Preferred label "Russian" also matches the label "English"? No.
        let outcome = Resolver::finalize(list.clone(), &prefs("auto", &["Russian"], sources.clone()), &MPV_ONLY);
        assert_close(by_id(&outcome, "ru-title").score, base + 12.0);
        assert_close(by_id(&outcome, "en-label").score, base);

        // Preferred code "es" matches "Spanish" in the description.
        let outcome = Resolver::finalize(list.clone(), &prefs("auto", &["es"], sources.clone()), &MPV_ONLY);
        assert_close(by_id(&outcome, "es-desc").score, base + 12.0);
        assert_close(by_id(&outcome, "seven").score, base);

        // Several preferred languages match the same candidate → bonus once.
        let mut both = candidate("both", SourceType::Http);
        both.language = Some("English".into());
        both.title = "Movie Russian English".into();
        both.description = Some("Spanish audio".into());
        let mut all_matching = list.clone();
        all_matching.push(both);
        let outcome = Resolver::finalize(
            all_matching,
            &prefs("auto", &["en", "ru", "es"], sources.clone()),
            &MPV_ONLY,
        );
        assert_close(by_id(&outcome, "both").score, base + 12.0);
        assert_close(by_id(&outcome, "seven").score, base);

        // Case-insensitive preferred label, and title word boundary:
        // "en" inside "seven" is not a standalone word.
        let mut en_title = candidate("en-title", SourceType::Http);
        en_title.title = "Movie.EN.1080p".into();
        let outcome = Resolver::finalize(
            vec![en_title, seven_title],
            &prefs("auto", &["en"], sources),
            &MPV_ONLY,
        );
        assert_close(by_id(&outcome, "en-title").score, base + 12.0);
        assert_close(by_id(&outcome, "seven").score, base);
    }

    #[test]
    fn seeders_size_and_subtitles_bonuses() {
        let base = 5.0 + 30.0 + 6.0;
        let mk = |id: &str| candidate(id, SourceType::Http);

        let mut zero = mk("zero");
        zero.seeders = Some(0);
        let mut quarter = mk("quarter");
        quarter.seeders = Some(250);
        let mut half = mk("half");
        half.seeders = Some(2500);
        let mut full = mk("full");
        full.seeders = Some(5000);
        let mut over = mk("over");
        over.seeders = Some(9_000);
        let mut sized = mk("sized");
        sized.size_bytes = Some(1024);
        let mut size_text_only = mk("size-text-only");
        size_text_only.size_text = Some("1.0 GB".into());
        let mut subs = mk("subs");
        subs.subtitles = vec![SubtitleRef {
            id: "s1".into(),
            url: "https://subs.example/a.vtt".into(),
            lang: "en".into(),
            label: None,
            format: Some("vtt".into()),
        }];
        let mut everything = mk("everything");
        everything.seeders = Some(5000);
        everything.size_bytes = Some(1);
        everything.subtitles = vec![SubtitleRef {
            id: "s2".into(),
            url: "https://subs.example/b.vtt".into(),
            lang: "en".into(),
            label: None,
            format: None,
        }];
        let mut small = mk("small-seeders-size");
        small.seeders = Some(100);
        small.size_bytes = Some(1234);

        let outcome = Resolver::finalize(
            vec![
                zero, quarter, half, full, over, sized, size_text_only, subs, small, everything,
            ],
            &neutral_prefs(vec![SourceType::Http]),
            &MPV_ONLY,
        );
        assert_close(by_id(&outcome, "zero").score, base);
        assert_close(by_id(&outcome, "quarter").score, base + 1.0);
        assert_close(by_id(&outcome, "half").score, base + 10.0);
        assert_close(by_id(&outcome, "full").score, base + 20.0);
        assert_close(by_id(&outcome, "over").score, base + 20.0);
        assert_close(by_id(&outcome, "sized").score, base + 1.0);
        assert_close(by_id(&outcome, "size-text-only").score, base);
        assert_close(by_id(&outcome, "subs").score, base + 2.0);
        assert_close(by_id(&outcome, "everything").score, base + 23.0);
        // 100/250 = 0.4, +1 size.
        assert_close(by_id(&outcome, "small-seeders-size").score, base + 1.4);
        assert_eq!(outcome.sources[0].id, "everything");
    }

    #[test]
    fn score_is_rounded_to_three_decimals() {
        let mut c = candidate("http", SourceType::Http);
        c.seeders = Some(1); // 0.004
        let outcome = Resolver::finalize(
            vec![c],
            &neutral_prefs(vec![SourceType::Http]),
            &MPV_ONLY,
        );
        assert_close(by_id(&outcome, "http").score, 41.004);
        assert_eq!(by_id(&outcome, "http").score, 41.004_f32);
    }

    // ---- dedupe -----------------------------------------------------------

    #[test]
    fn dedupe_keeps_higher_seeders_then_size_and_prefers_first_on_tie() {
        let mk = |id: &str, url: &str, quality: Option<&str>, seeders: Option<u32>, size: Option<u64>| {
            let mut c = candidate(id, SourceType::Http);
            c.url = Some(url.to_string());
            c.quality = quality.map(str::to_string);
            c.resolution = quality.map(str::to_string);
            c.seeders = seeders;
            c.size_bytes = size;
            c
        };
        let candidates = vec![
            mk("dup-first", "https://cdn.example/same.mp4", Some("1080p"), Some(10), Some(100)),
            mk("dup-more-seeders", "https://cdn.example/same.mp4", Some("1080p"), Some(500), Some(50)),
            mk("dup-bigger-size", "https://cdn.example/same.mp4", Some("1080p"), Some(500), Some(500)),
            mk("dup-tie-later", "https://cdn.example/same.mp4", Some("1080p"), Some(500), Some(500)),
            mk("different-quality", "https://cdn.example/same.mp4", Some("720p"), Some(1), Some(1)),
            mk("different-url", "https://cdn.example/other.mp4", Some("1080p"), Some(1), Some(1)),
            mk("no-seeders", "https://cdn.example/none.mp4", None, None, Some(10)),
            mk("no-seeders-but-bigger", "https://cdn.example/none.mp4", None, Some(0), Some(20)),
            mk("no-seeders-but-smaller", "https://cdn.example/none.mp4", None, None, Some(5)),
        ];
        let outcome = Resolver::finalize(
            candidates,
            &neutral_prefs(vec![SourceType::Http]),
            &MPV_ONLY,
        );
        let ids: Vec<&str> = outcome.sources.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), 4, "ids: {ids:?}");
        // Winner of the 1080p duplicate group is the larger size with 500 seeders.
        assert!(ids.contains(&"dup-bigger-size"));
        assert!(!ids.contains(&"dup-first"));
        assert!(!ids.contains(&"dup-more-seeders"));
        assert!(!ids.contains(&"dup-tie-later"));
        assert!(ids.contains(&"different-quality"));
        assert!(ids.contains(&"different-url"));
        // None-seeders group: Some(0)+bigger size ranks above None+smaller and
        // ties on (0, 20) with the first (None, 20)? First has size 10 → replaced.
        assert!(ids.contains(&"no-seeders-but-bigger"));
        assert!(!ids.contains(&"no-seeders"));
        assert!(!ids.contains(&"no-seeders-but-smaller"));

        // Equal rank keeps the first occurrence in provider order.
        let tie_a = mk("tie-a", "https://cdn.example/tie.mp4", Some("1080p"), Some(5), Some(5));
        let tie_b = mk("tie-b", "https://cdn.example/tie.mp4", Some("1080p"), Some(5), Some(5));
        let outcome = Resolver::finalize(
            vec![tie_a, tie_b],
            &neutral_prefs(vec![SourceType::Http]),
            &MPV_ONLY,
        );
        assert_eq!(outcome.sources.len(), 1);
        assert_eq!(outcome.sources[0].id, "tie-a");
    }

    #[test]
    fn dedupe_uses_url_then_info_hash_and_separates_source_types() {
        // Hash-only candidates (no URL) dedupe on info_hash.
        let mut low = candidate("hash-low", SourceType::Magnet);
        low.url = None;
        low.info_hash = Some("abc123".into());
        low.seeders = Some(3);
        let mut high = candidate("hash-high", SourceType::Magnet);
        high.url = None;
        high.info_hash = Some("abc123".into());
        high.seeders = Some(300);
        // Different source type, same target → kept separately.
        let mut torrent = candidate("torrent-same", SourceType::Torrent);
        torrent.url = None;
        torrent.info_hash = Some("abc123".into());
        torrent.seeders = Some(1);
        // Different hash → separate.
        let mut other_hash = candidate("other-hash", SourceType::Magnet);
        other_hash.url = None;
        other_hash.info_hash = Some("def456".into());

        let outcome = Resolver::finalize(
            vec![low, high, torrent, other_hash],
            &neutral_prefs(vec![SourceType::Magnet]),
            &MPV_AND_TORRENT,
        );
        let ids: Vec<&str> = outcome.sources.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), 3, "ids: {ids:?}");
        assert!(ids.contains(&"hash-high"));
        assert!(ids.contains(&"torrent-same"));
        assert!(ids.contains(&"other-hash"));
        assert!(!ids.contains(&"hash-low"));
    }

    // ---- recommendation & ordering ---------------------------------------

    #[test]
    fn external_unknown_and_unavailable_are_never_recommended() {
        // Only external/unknown candidates.
        let outcome = Resolver::finalize(
            vec![
                candidate("ext", SourceType::External),
                {
                    let mut c = candidate("unknown", SourceType::Unknown);
                    c.availability = SourceAvailability::Unverified;
                    c
                },
                {
                    let mut c = candidate("ext-unavailable", SourceType::External);
                    c.availability = SourceAvailability::Unavailable;
                    c
                },
            ],
            &neutral_prefs(vec![]),
            &MPV_AND_TORRENT,
        );
        assert_eq!(outcome.recommended, None);
        assert_eq!(
            by_id(&outcome, "ext").compatibility,
            PlaybackCompatibility::Unknown
        );
        assert_eq!(
            by_id(&outcome, "ext").availability,
            SourceAvailability::Unverified
        );
        let ext_unavailable = by_id(&outcome, "ext-unavailable");
        assert_eq!(
            ext_unavailable.compatibility,
            PlaybackCompatibility::Unavailable
        );
        assert_eq!(
            ext_unavailable.compatibility_note.as_deref(),
            Some("external target — LAFLIX cannot verify playability")
        );
        let unknown = by_id(&outcome, "unknown");
        assert_eq!(unknown.compatibility, PlaybackCompatibility::Unknown);
    }

    #[test]
    fn local_file_missing_is_marked_unavailable_and_hidden_from_recommendation() {
        let missing_path = {
            let mut p = std::env::temp_dir();
            p.push(format!("laflix-resolver-missing-{}.mkv", std::process::id()));
            p
        };
        let _ = std::fs::remove_file(&missing_path);
        let mut missing = candidate("local-gone", SourceType::Local);
        missing.url = Some(missing_path.to_string_lossy().into_owned());
        missing.availability = SourceAvailability::Available; // provider thought it existed

        let mut no_url = candidate("local-no-url", SourceType::Local);
        no_url.url = None;
        no_url.availability = SourceAvailability::Available;

        let outcome = Resolver::finalize(
            vec![missing, no_url],
            &neutral_prefs(vec![SourceType::Local]),
            &MPV_ONLY,
        );
        assert_eq!(outcome.recommended, None);
        for id in ["local-gone", "local-no-url"] {
            let c = by_id(&outcome, id);
            assert_eq!(c.availability, SourceAvailability::Unavailable, "{id}");
            assert_eq!(c.compatibility, PlaybackCompatibility::Unavailable, "{id}");
            assert_eq!(c.compatibility_note.as_deref(), Some("file not found"), "{id}");
        }

        // Existing file stays Available + Supported and is recommended.
        let existing = TempFile::new("local-ok");
        let mut ok = candidate("local-ok", SourceType::Local);
        ok.url = Some(existing.url());
        ok.availability = SourceAvailability::Available;
        let outcome = Resolver::finalize(vec![ok], &neutral_prefs(vec![SourceType::Local]), &MPV_ONLY);
        let c = by_id(&outcome, "local-ok");
        assert_eq!(c.availability, SourceAvailability::Available);
        assert_eq!(c.compatibility, PlaybackCompatibility::Supported);
        assert_eq!(c.compatibility_note, None);
        assert_eq!(outcome.recommended.as_deref(), Some("local-ok"));
    }

    #[test]
    fn recommendation_requires_a_playable_target() {
        let mut no_url_http = candidate("http-no-url", SourceType::Http);
        no_url_http.url = None;
        // Hls rather than Http so the two target-less candidates do not share
        // a dedupe key (same source type, empty target, no quality/resolution).
        let mut blank_url_http = candidate("hls-blank-url", SourceType::Hls);
        blank_url_http.url = Some("   ".into());
        let mut empty_magnet = candidate("magnet-empty", SourceType::Magnet);
        empty_magnet.url = None;
        empty_magnet.info_hash = Some("  ".into());

        let outcome = Resolver::finalize(
            vec![no_url_http, blank_url_http, empty_magnet],
            &neutral_prefs(vec![]),
            &MPV_AND_TORRENT,
        );
        // Type-compatible and within the engine capabilities, but none carries
        // a playable target → nothing is recommended.
        assert_eq!(outcome.recommended, None);
        for id in ["http-no-url", "hls-blank-url"] {
            assert_eq!(by_id(&outcome, id).compatibility, PlaybackCompatibility::Supported);
        }
        assert!(by_id(&outcome, "magnet-empty").compatibility == PlaybackCompatibility::Supported);

        // A torrent with just an info hash is a playable target when supported.
        let mut hash_only = candidate("magnet-playable", SourceType::Magnet);
        hash_only.url = None;
        hash_only.info_hash = Some("abcdef".into());
        let outcome = Resolver::finalize(
            vec![hash_only],
            &neutral_prefs(vec![SourceType::Magnet]),
            &MPV_AND_TORRENT,
        );
        assert_eq!(outcome.recommended.as_deref(), Some("magnet-playable"));

        // The same hash-only torrent without the torrent engine is unavailable
        // and never recommended.
        let mut hash_only = candidate("magnet-no-engine", SourceType::Magnet);
        hash_only.url = None;
        hash_only.info_hash = Some("abcdef".into());
        let outcome = Resolver::finalize(
            vec![hash_only],
            &neutral_prefs(vec![SourceType::Magnet]),
            &MPV_ONLY,
        );
        assert_eq!(outcome.recommended, None);
    }

    #[test]
    fn deterministic_tie_break_sorts_by_score_desc_then_id_asc() {
        let mut a = candidate("b-source", SourceType::Http);
        let mut b = candidate("a-source", SourceType::Http);
        let mut top = candidate("z-top", SourceType::Http);
        top.seeders = Some(250); // +1
        a.url = Some("https://cdn.example/one.mp4".into());
        b.url = Some("https://cdn.example/two.mp4".into());
        let outcome = Resolver::finalize(
            vec![a, b, top],
            &neutral_prefs(vec![SourceType::Http]),
            &MPV_ONLY,
        );
        let ids: Vec<&str> = outcome.sources.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["z-top", "a-source", "b-source"]);
        assert_eq!(outcome.recommended.as_deref(), Some("z-top"));

        // Among equal top scores the smallest id wins and is recommended.
        let mut x = candidate("x", SourceType::Http);
        x.url = Some("https://cdn.example/x.mp4".into());
        let mut y = candidate("y", SourceType::Http);
        y.url = Some("https://cdn.example/y.mp4".into());
        let outcome = Resolver::finalize(
            vec![y, x],
            &neutral_prefs(vec![SourceType::Http]),
            &MPV_ONLY,
        );
        assert_eq!(
            outcome.sources.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec!["x", "y"]
        );
        assert_eq!(outcome.recommended.as_deref(), Some("x"));

        // Repeated finalize of the same input is identical (including scores).
        let again = Resolver::finalize(outcome.sources.clone(), &neutral_prefs(vec![SourceType::Http]), &MPV_ONLY);
        assert_eq!(
            again.sources.iter().map(|c| (c.id.clone(), c.score)).collect::<Vec<_>>(),
            outcome.sources.iter().map(|c| (c.id.clone(), c.score)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn finalize_recomputes_stale_compatibility_notes_and_scores() {
        let mut ext = candidate("ext", SourceType::External);
        ext.score = 999.0;
        ext.compatibility = PlaybackCompatibility::Supported;
        ext.compatibility_note = Some("stale".into());
        let mut http = candidate("http", SourceType::Http);
        http.score = 999.0;
        http.compatibility = PlaybackCompatibility::Unavailable;
        http.compatibility_note = Some("stale".into());
        let outcome = Resolver::finalize(
            vec![ext, http],
            &neutral_prefs(vec![SourceType::Http]),
            &MPV_ONLY,
        );
        let ext = by_id(&outcome, "ext");
        assert_eq!(ext.compatibility, PlaybackCompatibility::Unknown);
        assert_eq!(
            ext.compatibility_note.as_deref(),
            Some("external target — LAFLIX cannot verify playability")
        );
        assert!(ext.score < 0.0);
        let http = by_id(&outcome, "http");
        assert_eq!(http.compatibility, PlaybackCompatibility::Supported);
        assert_eq!(http.compatibility_note, None);
        assert_close(http.score, 41.0);
        assert_eq!(outcome.recommended.as_deref(), Some("http"));
    }

    // ---- resolve (async, providers) ---------------------------------------

    struct StaticProvider {
        id: &'static str,
        name: &'static str,
        kind: &'static str,
        result: std::result::Result<Vec<StreamCandidate>, LaflixError>,
    }

    #[async_trait]
    impl StreamProvider for StaticProvider {
        fn id(&self) -> &str {
            self.id
        }
        fn name(&self) -> &str {
            self.name
        }
        fn kind(&self) -> &str {
            self.kind
        }
        async fn resolve(&self, _req: &ProviderRequest) -> Result<Vec<StreamCandidate>> {
            self.result.clone()
        }
    }

    fn test_request() -> ProviderRequest {
        ProviderRequest {
            media_type: "movie".to_string(),
            media_id: "tt0133093".to_string(),
            title: "The Matrix".to_string(),
            year: Some("1999".to_string()),
            season: None,
            episode: None,
            imdb_id: Some("tt0133093".to_string()),
        }
    }

    #[tokio::test]
    async fn resolve_merges_in_provider_order_and_collects_warnings() {
        let mut first = candidate("shared", SourceType::Http);
        first.provider_name = "First Provider".into();
        first.title = "From first provider".into();
        first.seeders = Some(100);
        let mut second = candidate("shared", SourceType::Http);
        second.provider_name = "Second Provider".into();
        second.title = "From second provider".into();
        second.seeders = Some(100);
        let unique = candidate("second-only", SourceType::Hls);

        let providers: Vec<Arc<dyn StreamProvider>> = vec![
            Arc::new(StaticProvider {
                id: "first",
                name: "First Provider",
                kind: "test",
                result: Ok(vec![first]),
            }),
            Arc::new(StaticProvider {
                id: "broken",
                name: "Broken Provider",
                kind: "test",
                result: Err(LaflixError::Upstream("boom".into())),
            }),
            Arc::new(StaticProvider {
                id: "second",
                name: "Second Provider",
                kind: "test",
                result: Ok(vec![second, unique]),
            }),
        ];

        let outcome = Resolver::resolve(
            &providers,
            &test_request(),
            &neutral_prefs(vec![SourceType::Http, SourceType::Hls]),
            &MPV_ONLY,
        )
        .await;

        assert_eq!(outcome.warnings, vec!["Broken Provider: upstream error: boom".to_string()]);
        assert_eq!(outcome.sources.len(), 2);
        let shared = by_id(&outcome, "shared");
        // Equal rank duplicates keep the first provider's candidate.
        assert_eq!(shared.provider_name, "First Provider");
        assert_eq!(shared.title, "From first provider");
        assert!(outcome.sources.iter().any(|c| c.id == "second-only"));
        assert_eq!(outcome.recommended.as_deref(), Some("shared"));
        // http 5+30+12 + seeders 100/250 = 47.4; hls 5+30+6 = 41 → shared wins.
        assert_close(shared.score, 47.4);
    }

    #[tokio::test]
    async fn resolve_with_all_providers_failing_returns_empty_sources_with_warnings() {
        let providers: Vec<Arc<dyn StreamProvider>> = vec![
            Arc::new(StaticProvider {
                id: "a",
                name: "Provider A",
                kind: "test",
                result: Err(LaflixError::Timeout("slow".into())),
            }),
            Arc::new(StaticProvider {
                id: "b",
                name: "Provider B",
                kind: "addon",
                result: Err(LaflixError::Upstream("all stream add-ons failed: x".into())),
            }),
        ];
        let outcome = Resolver::resolve(
            &providers,
            &test_request(),
            &neutral_prefs(vec![]),
            &MPV_AND_TORRENT,
        )
        .await;
        assert!(outcome.sources.is_empty());
        assert_eq!(outcome.recommended, None);
        assert_eq!(
            outcome.warnings,
            vec![
                "Provider A: timed out: slow".to_string(),
                "Provider B: upstream error: all stream add-ons failed: x".to_string(),
            ]
        );
    }

    #[tokio::test]
    async fn resolve_with_no_providers_is_empty_and_clean() {
        let outcome = Resolver::resolve(
            &[],
            &test_request(),
            &neutral_prefs(vec![]),
            &MPV_ONLY,
        )
        .await;
        assert!(outcome.sources.is_empty());
        assert_eq!(outcome.recommended, None);
        assert!(outcome.warnings.is_empty());
    }

    #[tokio::test]
    async fn resolve_runs_providers_concurrently() {
        use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrd};
        use std::time::Duration;

        struct SlowProvider {
            started: Arc<AtomicUsize>,
        }

        #[async_trait]
        impl StreamProvider for SlowProvider {
            fn id(&self) -> &str {
                "slow"
            }
            fn name(&self) -> &str {
                "Slow"
            }
            fn kind(&self) -> &str {
                "test"
            }
            async fn resolve(&self, _req: &ProviderRequest) -> Result<Vec<StreamCandidate>> {
                self.started.fetch_add(1, AtomicOrd::SeqCst);
                tokio::time::sleep(Duration::from_millis(120)).await;
                Ok(Vec::new())
            }
        }

        // Two providers that each sleep 120 ms must finish in well under their
        // combined sequential time when polled concurrently.
        let started = Arc::new(AtomicUsize::new(0));
        let providers: Vec<Arc<dyn StreamProvider>> = vec![
            Arc::new(SlowProvider {
                started: Arc::clone(&started),
            }),
            Arc::new(SlowProvider {
                started: Arc::clone(&started),
            }),
        ];
        let begin = std::time::Instant::now();
        let outcome = Resolver::resolve(
            &providers,
            &test_request(),
            &neutral_prefs(vec![]),
            &MPV_ONLY,
        )
        .await;
        let elapsed = begin.elapsed();
        assert_eq!(started.load(AtomicOrd::SeqCst), 2);
        assert!(outcome.warnings.is_empty());
        assert!(
            elapsed < Duration::from_millis(230),
            "providers did not run concurrently: {elapsed:?}"
        );
    }
}
