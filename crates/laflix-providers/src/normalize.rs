//! Normalization of raw Stremio streams into [`StreamCandidate`] values.

use std::sync::LazyLock;

use laflix_addons::StremioStream;
use laflix_core::{
    InstalledAddon, PlaybackCompatibility, SourceAvailability, SourceType, StreamBehaviorHints,
    StreamCandidate,
};
use regex::Regex;
use url::Url;

use crate::fnv::short_hash;
use crate::language::detect_language;

/// Trim a string and collapse empty/whitespace-only values to `None`.
pub(crate) fn non_empty_trimmed(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

/// Detected resolution token and its display quality label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResolutionLabel {
    pub resolution: &'static str,
    pub quality: &'static str,
}

/// Resolution tiers, checked highest-priority first. Tokens must stand alone
/// (not be embedded in a larger alphanumeric run) so "64k" is not "4k".
static RESOLUTION_TIERS: LazyLock<Vec<(Regex, ResolutionLabel)>> = LazyLock::new(|| {
    const TIERS: [(&str, &str, &str); 6] = [
        (r"(?:2160p|4k|uhd)", "2160p", "4K"),
        (r"(?:1440p)", "1440p", "1440p"),
        (r"(?:1080p|fhd)", "1080p", "1080p"),
        (r"(?:720p)", "720p", "720p"),
        (r"(?:480p)", "480p", "480p"),
        (r"(?:360p)", "360p", "360p"),
    ];
    TIERS
        .into_iter()
        .map(|(tokens, resolution, quality)| {
            let pattern = format!("(?i)(?:^|[^a-z0-9])(?:{tokens})(?:[^a-z0-9]|$)");
            let regex = Regex::new(&pattern).expect("static resolution regex is valid");
            (
                regex,
                ResolutionLabel {
                    resolution,
                    quality,
                },
            )
        })
        .collect()
});

/// Detect the best resolution mentioned in stream text. `4k`/`uhd` normalize
/// to `2160p` with the quality label `4K`; every other token keeps its name
/// as both resolution and quality.
pub(crate) fn parse_resolution(text: &str) -> Option<ResolutionLabel> {
    if text.is_empty() {
        return None;
    }
    RESOLUTION_TIERS
        .iter()
        .find(|(regex, _)| regex.is_match(text))
        .map(|(_, label)| *label)
}

static VIDEO_CODEC_RE: LazyLock<Regex> = LazyLock::new(|| {
    // Trailing constraint only excludes letters so "x26510bit" and "avc1"
    // still match; leading constraint excludes alphanumeric to avoid "h264"
    // matching inside a longer word.
    Regex::new(r"(?i)(?:^|[^a-z0-9])(x265|hevc|h\.?265|x264|h\.?264|avc|av1|xvid)(?:[^a-z]|$)")
        .expect("static video codec regex is valid")
});

/// First video codec mentioned in stream text, as its display label.
pub(crate) fn parse_video_codec(text: &str) -> Option<String> {
    let caps = VIDEO_CODEC_RE.captures(text)?;
    let token = caps.get(1)?.as_str().to_ascii_lowercase();
    let label = match token.as_str() {
        "x265" | "hevc" | "h.265" | "h265" => "HEVC",
        "x264" | "h.264" | "h264" | "avc" => "H.264",
        "av1" => "AV1",
        "xvid" => "XviD",
        _ => return None,
    };
    Some(label.to_string())
}

static AUDIO_CODEC_RE: LazyLock<Regex> = LazyLock::new(|| {
    // "ddp5.1" / "dd+5.1" are common glued forms, hence the trailing rule
    // only excludes letters.
    Regex::new(
        r"(?i)(?:^|[^a-z0-9])(dd\+|eac3|ddp|truehd|dts|ac3|dd5\.1|aac|opus|flac)(?:[^a-z]|$)",
    )
    .expect("static audio codec regex is valid")
});

/// First audio codec mentioned in stream text, as its display label.
pub(crate) fn parse_audio_codec(text: &str) -> Option<String> {
    let caps = AUDIO_CODEC_RE.captures(text)?;
    let token = caps.get(1)?.as_str().to_ascii_lowercase();
    let label = match token.as_str() {
        "dd+" | "eac3" | "ddp" => "E-AC-3",
        "truehd" => "TrueHD",
        "dts" => "DTS",
        "ac3" | "dd5.1" => "AC-3",
        "aac" => "AAC",
        "opus" => "Opus",
        "flac" => "FLAC",
        _ => return None,
    };
    Some(label.to_string())
}

static SEEDER_FACE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:👤|👥)\u{fe0f}?\s*(?:seeders?\s*[:=]?\s*)?(\d[\d,]*)")
        .expect("static seeder emoji regex is valid")
});
static SEEDER_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bseeders?\s*[:=]?\s*(\d[\d,]*)").expect("static seeder label regex is valid")
});
static SEEDER_SUFFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\d[\d,]*)\s+seeders?\b").expect("static seeder suffix regex is valid")
});

fn parse_grouped_u32(raw: &str) -> Option<u32> {
    let mut digits_seen = false;
    // Accumulate with saturation so arbitrarily long digit runs clamp to
    // u32::MAX instead of overflowing the integer parser and reading as None.
    let mut value: u64 = 0;
    for ch in raw.chars() {
        if let Some(digit) = ch.to_digit(10) {
            digits_seen = true;
            value = (value * 10 + u64::from(digit)).min(u64::from(u32::MAX));
        }
    }
    digits_seen.then_some(value as u32)
}

/// Parse a seeder count from Stremio-style text: `👤 123`, `seeders: 12`,
/// `1500 seeders`. Clamped to `u32::MAX`.
pub(crate) fn parse_seeders(text: &str) -> Option<u32> {
    if text.is_empty() {
        return None;
    }
    for regex in [&*SEEDER_FACE_RE, &*SEEDER_LABEL_RE, &*SEEDER_SUFFIX_RE] {
        if let Some(caps) = regex.captures(text) {
            if let Some(count) = caps.get(1).and_then(|m| parse_grouped_u32(m.as_str())) {
                return Some(count);
            }
        }
    }
    None
}

static SIZE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)💾\u{fe0f}?\s*(\d+(?:\.\d+)?)\s*(TiB|TB|GiB|GB|MiB|MB|KiB|KB|B)\b")
        .expect("static size regex is valid")
});

/// Parse `💾 1.4 GB` (and binary-unit / TB / KB / B variants) from stream text.
/// Returns the byte count and the matched numeric+unit text verbatim.
pub(crate) fn parse_size_hint(text: &str) -> Option<(u64, String)> {
    let caps = SIZE_RE.captures(text)?;
    let number = caps.get(1)?.as_str();
    let unit = caps.get(2)?.as_str();
    let value: f64 = number.parse().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let multiplier: u64 = match unit.to_ascii_lowercase().as_str() {
        "tib" | "tb" => 1u64 << 40,
        "gib" | "gb" => 1u64 << 30,
        "mib" | "mb" => 1u64 << 20,
        "kib" | "kb" => 1u64 << 10,
        _ => 1,
    };
    let capped = (value * multiplier as f64).min(u64::MAX as f64);
    let bytes = capped.round() as u64;
    Some((bytes, format!("{number} {unit}")))
}

/// Human readable size, binary units (1024): `B`, `KB`, `MB`, `GB`, `TB` with
/// one decimal for everything above bytes.
pub(crate) fn format_size(bytes: u64) -> String {
    const UNITS: [(&str, u64); 4] = [
        ("TB", 1u64 << 40),
        ("GB", 1u64 << 30),
        ("MB", 1u64 << 20),
        ("KB", 1u64 << 10),
    ];
    for (unit, factor) in UNITS {
        if bytes >= factor {
            return format!("{:.1} {}", bytes as f64 / factor as f64, unit);
        }
    }
    format!("{bytes} B")
}

/// Extract the `btih` info hash from a magnet URI, lowercased.
pub(crate) fn extract_btih(magnet: &str) -> Option<String> {
    const NEEDLE: &str = "urn:btih:";
    // ASCII lowercase keeps byte offsets identical, so slicing `magnet` with
    // offsets found in `lower` is safe.
    let lower = magnet.to_ascii_lowercase();
    let start = lower.find(NEEDLE)? + NEEDLE.len();
    let rest = magnet.get(start..)?;
    let end = rest
        .find(|c: char| c == '&' || c == '?' || c.is_whitespace())
        .unwrap_or(rest.len());
    let hash = rest[..end].trim();
    if hash.is_empty() {
        None
    } else {
        Some(hash.to_lowercase())
    }
}

/// Lowercased path component of an HTTP(S) URL, ignoring query and fragment.
fn url_path_lowercase(url: &str) -> String {
    if let Ok(parsed) = Url::parse(url) {
        return parsed.path().to_ascii_lowercase();
    }
    let without_fragment = url.split('#').next().unwrap_or(url);
    let without_query = without_fragment.split('?').next().unwrap_or(without_fragment);
    match without_query.find("://") {
        Some(idx) => {
            let rest = &without_query[idx + 3..];
            match rest.find('/') {
                Some(slash) => rest[slash..].to_ascii_lowercase(),
                None => String::new(),
            }
        }
        None => without_query.to_ascii_lowercase(),
    }
}

fn is_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn is_magnet(url: &str) -> bool {
    url.to_ascii_lowercase().starts_with("magnet:")
}

/// Classify an http(s) URL as Torrent (`.torrent`), Hls (`.m3u8`), Dash
/// (`.mpd`) or Http, based on the lowercased URL path without query/fragment.
pub(crate) fn classify_http_source(url: &str) -> SourceType {
    let path = url_path_lowercase(url);
    if path.ends_with(".torrent") {
        SourceType::Torrent
    } else if path.ends_with(".m3u8") {
        SourceType::Hls
    } else if path.ends_with(".mpd") {
        SourceType::Dash
    } else {
        SourceType::Http
    }
}

struct ResolvedTarget {
    source_type: SourceType,
    url: Option<String>,
    info_hash: Option<String>,
}

fn youtube_url(yt_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={yt_id}")
}

fn resolve_target(
    url: Option<&str>,
    info_hash: Option<&str>,
    yt_id: Option<&str>,
) -> ResolvedTarget {
    if let Some(hash) = info_hash {
        let lower_hash = hash.to_lowercase();
        if let Some(raw_url) = url {
            if is_magnet(raw_url) {
                let extracted = extract_btih(raw_url).unwrap_or_else(|| lower_hash.clone());
                return ResolvedTarget {
                    source_type: SourceType::Magnet,
                    url: Some(raw_url.to_string()),
                    info_hash: Some(extracted),
                };
            }
            if is_http_url(raw_url) && url_path_lowercase(raw_url).ends_with(".torrent") {
                return ResolvedTarget {
                    source_type: SourceType::Torrent,
                    url: Some(raw_url.to_string()),
                    info_hash: Some(lower_hash),
                };
            }
        }
        // Hash without a magnet URL: build one, keeping the hash exactly as
        // the add-on supplied it (hex or base32).
        return ResolvedTarget {
            source_type: SourceType::Magnet,
            url: Some(format!("magnet:?xt=urn:btih:{hash}")),
            info_hash: Some(lower_hash),
        };
    }

    if let Some(raw_url) = url {
        if is_magnet(raw_url) {
            return ResolvedTarget {
                source_type: SourceType::Magnet,
                url: Some(raw_url.to_string()),
                info_hash: extract_btih(raw_url),
            };
        }
        if is_http_url(raw_url) {
            return ResolvedTarget {
                source_type: classify_http_source(raw_url),
                url: Some(raw_url.to_string()),
                info_hash: None,
            };
        }
        if let Some(yt) = yt_id {
            return ResolvedTarget {
                source_type: SourceType::External,
                url: Some(youtube_url(yt)),
                info_hash: None,
            };
        }
        // Unsupported scheme (ftp/rtmp/...) with no fallback target: there is
        // nothing LAFLIX can play, so it is reported as Unknown.
        return ResolvedTarget {
            source_type: SourceType::Unknown,
            url: None,
            info_hash: None,
        };
    }

    if let Some(yt) = yt_id {
        return ResolvedTarget {
            source_type: SourceType::External,
            url: Some(youtube_url(yt)),
            info_hash: None,
        };
    }

    ResolvedTarget {
        source_type: SourceType::Unknown,
        url: None,
        info_hash: None,
    }
}

/// Normalize one raw Stremio stream into a [`StreamCandidate`].
///
/// Rules:
/// - `infoHash` (hex or base32) or a `magnet:` URL → `Magnet`; an http(s)
///   `.torrent` URL → `Torrent`; other http(s) URLs → `Hls` (`.m3u8`),
///   `Dash` (`.mpd`) or `Http`; `ytId` only → `External` on YouTube; nothing
///   playable → `Unknown` (availability `Unavailable`).
/// - `info_hash` is lowercased (extracted from the magnet's `xt=urn:btih:`
///   when a magnet URL is present); a constructed magnet keeps the original
///   hash spelling.
/// - Quality/resolution, codecs, language, seeders and size are parsed from
///   `name`, `title`, `description` and `behaviorHints.filename`.
/// - Remote and external candidates are `Unverified`; nothing is probed here.
///   `compatibility` stays `Unknown` and `score` stays `0.0` for the resolver.
/// - `id` = `addon:{addon.id}:{index}:{short_hash}` where the hash is the
///   first 8 hex chars of FNV-1a 64 over `url|info_hash|name|title`.
pub fn normalize_stremio_stream(
    addon: &InstalledAddon,
    stream: &StremioStream,
    index: usize,
) -> StreamCandidate {
    let name = non_empty_trimmed(stream.name.as_deref());
    let raw_title = non_empty_trimmed(stream.title.as_deref());
    let description = non_empty_trimmed(stream.description.as_deref());
    let raw_url = non_empty_trimmed(stream.url.as_deref());
    let raw_hash = non_empty_trimmed(stream.info_hash.as_deref());
    let yt_id = non_empty_trimmed(stream.yt_id.as_deref());
    let filename = non_empty_trimmed(stream.behavior_hints.filename.as_deref());

    let target = resolve_target(raw_url, raw_hash, yt_id);

    let title = raw_title
        .or(name)
        .unwrap_or("Untitled source")
        .to_string();

    let parse_text = [name, raw_title, description, filename]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n");

    let resolution = parse_resolution(&parse_text);
    let (quality, resolution) = match resolution {
        Some(label) => (
            Some(label.quality.to_string()),
            Some(label.resolution.to_string()),
        ),
        None => (None, None),
    };

    // `videoSize` (bytes) wins over an emoji size in the text.
    let (size_bytes, size_text) = match stream.behavior_hints.video_size {
        Some(bytes) => (Some(bytes), Some(format_size(bytes))),
        None => match parse_size_hint(&parse_text) {
            Some((bytes, text)) => (Some(bytes), Some(text)),
            None => (None, None),
        },
    };

    let seeder_text = [name, raw_title, description]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n");

    let availability = match target.source_type {
        SourceType::Http
        | SourceType::Hls
        | SourceType::Dash
        | SourceType::Magnet
        | SourceType::Torrent
        | SourceType::External => SourceAvailability::Unverified,
        SourceType::Local | SourceType::PersonalMedia | SourceType::Unknown => {
            SourceAvailability::Unavailable
        }
    };

    let hash_input = format!(
        "{}|{}|{}|{}",
        raw_url.unwrap_or(""),
        raw_hash.unwrap_or(""),
        name.unwrap_or(""),
        raw_title.unwrap_or("")
    );

    let behavior_hints = StreamBehaviorHints {
        filename: filename.map(str::to_string),
        binge_group: non_empty_trimmed(stream.behavior_hints.binge_group.as_deref())
            .map(str::to_string),
        video_size: size_bytes,
        video_hash: non_empty_trimmed(stream.behavior_hints.video_hash.as_deref())
            .map(str::to_string),
    };

    StreamCandidate {
        id: format!("addon:{}:{}:{}", addon.id, index, short_hash(&hash_input)),
        provider_id: format!("addon:{}", addon.id),
        provider_name: addon.name.clone(),
        addon_id: Some(addon.id.clone()),
        title,
        description: description.map(str::to_string),
        source_type: target.source_type,
        url: target.url,
        info_hash: target.info_hash,
        quality,
        resolution,
        video_codec: parse_video_codec(&parse_text),
        audio_codec: parse_audio_codec(&parse_text),
        language: detect_language(&parse_text),
        size_bytes,
        size_text,
        seeders: parse_seeders(&seeder_text),
        subtitles: stream.subtitles.clone(),
        availability,
        compatibility: PlaybackCompatibility::Unknown,
        compatibility_note: None,
        score: 0.0,
        behavior_hints,
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use laflix_core::{
        AddonManifest, AddonPermissions, AddonStatus, ManifestResource, SubtitleRef,
    };

    use super::*;

    fn test_addon(id: &str, name: &str) -> InstalledAddon {
        InstalledAddon {
            id: id.to_string(),
            name: name.to_string(),
            version: "1.0.0".to_string(),
            description: None,
            logo: None,
            background: None,
            url: "https://addon.example".to_string(),
            manifest_url: "https://addon.example/manifest.json".to_string(),
            manifest: AddonManifest {
                id: id.to_string(),
                version: "1.0.0".to_string(),
                name: name.to_string(),
                description: None,
                logo: None,
                background: None,
                resources: vec![ManifestResource::Name("stream".to_string())],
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

    fn stream() -> StremioStream {
        StremioStream::default()
    }

    #[test]
    fn magnet_stream_parses_quality_codecs_language_seeders_and_size() {
        let addon = test_addon("com.example.torrents", "Example Torrents");
        let s = StremioStream {
            name: Some("Torrentio".into()),
            title: Some(
                "Movie.2020.1080p.BluRay.x265.DD+5.1.English\n👤 123 💾 1.4 GB".into(),
            ),
            description: Some("  A great source  ".into()),
            info_hash: Some("ABC123DEF456".into()),
            ..stream()
        };

        let c = normalize_stremio_stream(&addon, &s, 3);

        assert_eq!(c.provider_id, "addon:com.example.torrents");
        assert_eq!(c.provider_name, "Example Torrents");
        assert_eq!(c.addon_id.as_deref(), Some("com.example.torrents"));
        assert!(c.id.starts_with("addon:com.example.torrents:3:"));
        assert_eq!(c.id.len(), "addon:com.example.torrents:3:".len() + 8);
        assert_eq!(
            c.title,
            "Movie.2020.1080p.BluRay.x265.DD+5.1.English\n👤 123 💾 1.4 GB"
        );
        assert_eq!(c.description.as_deref(), Some("A great source"));
        assert_eq!(c.source_type, SourceType::Magnet);
        // Hash spelling is preserved in the constructed magnet ...
        assert_eq!(c.url.as_deref(), Some("magnet:?xt=urn:btih:ABC123DEF456"));
        // ... and lowercased in the normalized info_hash field.
        assert_eq!(c.info_hash.as_deref(), Some("abc123def456"));
        assert_eq!(c.quality.as_deref(), Some("1080p"));
        assert_eq!(c.resolution.as_deref(), Some("1080p"));
        assert_eq!(c.video_codec.as_deref(), Some("HEVC"));
        assert_eq!(c.audio_codec.as_deref(), Some("E-AC-3"));
        assert_eq!(c.language.as_deref(), Some("English"));
        assert_eq!(c.seeders, Some(123));
        let expected_bytes = (1.4_f64 * (1u64 << 30) as f64).round() as u64;
        assert_eq!(c.size_bytes, Some(expected_bytes));
        assert_eq!(c.size_text.as_deref(), Some("1.4 GB"));
        assert_eq!(c.availability, SourceAvailability::Unverified);
        assert_eq!(c.compatibility, PlaybackCompatibility::Unknown);
        assert_eq!(c.compatibility_note, None);
        assert_eq!(c.score, 0.0);
        assert!(c.subtitles.is_empty());
        assert_eq!(c.behavior_hints.video_size, Some(expected_bytes));
        // Deterministic across calls.
        assert_eq!(c, normalize_stremio_stream(&addon, &s, 3));
        // Different index → different id.
        assert_ne!(c.id, normalize_stremio_stream(&addon, &s, 4).id);
    }

    #[test]
    fn magnet_url_keeps_url_and_extracts_btih_lowercase() {
        let addon = test_addon("a", "Addon A");
        let magnet =
            "magnet:?xt=urn:btih:ABCDEF0123456789ABCDEF0123456789ABCDEF01&dn=Movie&tr=udp://x";
        let s = StremioStream {
            title: Some("Movie 1080p".into()),
            url: Some(magnet.into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.source_type, SourceType::Magnet);
        assert_eq!(c.url.as_deref(), Some(magnet));
        assert_eq!(
            c.info_hash.as_deref(),
            Some("abcdef0123456789abcdef0123456789abcdef01")
        );
        assert_eq!(c.availability, SourceAvailability::Unverified);
    }

    #[test]
    fn magnet_url_without_btih_still_magnet_with_no_info_hash() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            url: Some("magnet:?xt=urn:btmh:1220abcd".into()),
            name: Some("Hash v2".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.source_type, SourceType::Magnet);
        assert_eq!(c.url.as_deref(), Some("magnet:?xt=urn:btmh:1220abcd"));
        assert_eq!(c.info_hash, None);
        assert_eq!(c.title, "Hash v2");
        assert_eq!(c.description, None);
    }

    #[test]
    fn info_hash_with_magnet_url_prefers_url_hash() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            url: Some("magnet:?xt=urn:btih:AAAABBBBCCCCDDDDEEEEFFFF0000111122223333".into()),
            info_hash: Some("ffffffffffffffffffffffffffffffffffffffff".into()),
            file_idx: Some(2),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.source_type, SourceType::Magnet);
        assert_eq!(
            c.info_hash.as_deref(),
            Some("aaaabbbbccccddddeeeeffff0000111122223333")
        );
        assert_eq!(c.url.as_deref().map(|u| u.starts_with("magnet:?xt=urn:btih:AAAA")), Some(true));
    }

    #[test]
    fn http_torrent_url_with_hash_is_torrent() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            url: Some("https://cdn.example/files/Movie.2020.torrent?token=1".into()),
            info_hash: Some("ABCDEF".into()),
            title: Some("Torrent file".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.source_type, SourceType::Torrent);
        assert_eq!(
            c.url.as_deref(),
            Some("https://cdn.example/files/Movie.2020.torrent?token=1")
        );
        assert_eq!(c.info_hash.as_deref(), Some("abcdef"));
        assert_eq!(c.availability, SourceAvailability::Unverified);
    }

    #[test]
    fn http_torrent_url_without_hash_is_torrent_with_no_info_hash() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            url: Some("https://cdn.example/files/Movie.2020.TORRENT".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.source_type, SourceType::Torrent);
        assert_eq!(c.info_hash, None);
    }

    #[test]
    fn hls_and_dash_detection_ignores_query_and_fragment_and_case() {
        let addon = test_addon("a", "Addon A");
        let hls = StremioStream {
            url: Some("https://cdn.example/live/MASTER.M3U8?token=abc#frag".into()),
            title: None,
            name: Some("HLS Source".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &hls, 0);
        assert_eq!(c.source_type, SourceType::Hls);
        assert_eq!(
            c.url.as_deref(),
            Some("https://cdn.example/live/MASTER.M3U8?token=abc#frag")
        );
        assert_eq!(c.title, "HLS Source");
        assert_eq!(c.availability, SourceAvailability::Unverified);

        let dash = StremioStream {
            url: Some("https://cdn.example/vod/manifest.mpd?x=1".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &dash, 0);
        assert_eq!(c.source_type, SourceType::Dash);
        assert_eq!(c.title, "Untitled source");

        let http = StremioStream {
            url: Some("https://cdn.example/vod/movie.mp4".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &http, 0);
        assert_eq!(c.source_type, SourceType::Http);
    }

    #[test]
    fn yt_id_only_is_external_youtube() {
        let addon = test_addon("yt", "YouTube");
        let s = StremioStream {
            yt_id: Some("dQw4w9WgXcQ".into()),
            name: Some("Trailer".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 1);
        assert_eq!(c.source_type, SourceType::External);
        assert_eq!(
            c.url.as_deref(),
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        );
        assert_eq!(c.info_hash, None);
        assert_eq!(c.availability, SourceAvailability::Unverified);
        assert_eq!(c.title, "Trailer");
    }

    #[test]
    fn no_playable_target_is_unknown_unavailable() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            name: Some("   ".into()),
            title: Some("  ".into()),
            description: Some("  ".into()),
            url: Some("   ".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.source_type, SourceType::Unknown);
        assert_eq!(c.url, None);
        assert_eq!(c.info_hash, None);
        assert_eq!(c.title, "Untitled source");
        assert_eq!(c.description, None);
        assert_eq!(c.availability, SourceAvailability::Unavailable);
        assert_eq!(c.compatibility, PlaybackCompatibility::Unknown);
        assert_eq!(c.score, 0.0);
    }

    #[test]
    fn unsupported_scheme_is_unknown() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            url: Some("rtmp://stream.example/live/1".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.source_type, SourceType::Unknown);
        assert_eq!(c.url, None);
        assert_eq!(c.availability, SourceAvailability::Unavailable);
    }

    #[test]
    fn title_falls_back_to_name_then_untitled() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            url: Some("https://cdn.example/a.mp4".into()),
            name: Some("  Name Only  ".into()),
            title: None,
            ..stream()
        };
        assert_eq!(normalize_stremio_stream(&addon, &s, 0).title, "Name Only");

        let s = StremioStream {
            url: Some("https://cdn.example/a.mp4".into()),
            name: None,
            title: Some("Title Only".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.title, "Title Only");
        // Name is never prefixed into the title.
        assert!(!c.title.contains("Addon A"));
    }

    #[test]
    fn video_size_hint_wins_over_emoji_size() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            title: Some("Movie 1080p 💾 1.0 GB".into()),
            url: Some("https://cdn.example/a.mp4".into()),
            behavior_hints: StreamBehaviorHints {
                video_size: Some(2 * (1u64 << 30)),
                ..Default::default()
            },
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.size_bytes, Some(2_147_483_648));
        assert_eq!(c.size_text.as_deref(), Some("2.0 GB"));
        assert_eq!(c.behavior_hints.video_size, Some(2_147_483_648));
    }

    #[test]
    fn behavior_hints_are_copied_and_blank_strings_dropped() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            url: Some("https://cdn.example/a.mp4".into()),
            behavior_hints: StreamBehaviorHints {
                filename: Some("  Movie.2020.720p.mkv  ".into()),
                binge_group: Some("  group-a  ".into()),
                video_size: None,
                video_hash: Some("  deadbeef  ".into()),
            },
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(
            c.behavior_hints.filename.as_deref(),
            Some("Movie.2020.720p.mkv")
        );
        assert_eq!(c.behavior_hints.binge_group.as_deref(), Some("group-a"));
        assert_eq!(c.behavior_hints.video_hash.as_deref(), Some("deadbeef"));
        // Filename participates in parsing even when title/name are absent.
        assert_eq!(c.resolution.as_deref(), Some("720p"));

        let s = StremioStream {
            url: Some("https://cdn.example/a.mp4".into()),
            behavior_hints: StreamBehaviorHints {
                filename: Some("   ".into()),
                binge_group: Some("".into()),
                video_size: None,
                video_hash: Some("".into()),
            },
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.behavior_hints, StreamBehaviorHints::default());
    }

    #[test]
    fn resolution_tiers_and_quality_labels() {
        let cases: &[(&str, Option<(&str, &str)>)] = &[
            ("Movie 2160p HDR", Some(("2160p", "4K"))),
            ("Movie 4K HDR", Some(("2160p", "4K"))),
            ("Movie UHD", Some(("2160p", "4K"))),
            ("Movie 1440p", Some(("1440p", "1440p"))),
            ("Movie 1080p", Some(("1080p", "1080p"))),
            ("Movie FHD", Some(("1080p", "1080p"))),
            ("Movie 720p", Some(("720p", "720p"))),
            ("Movie 480p", Some(("480p", "480p"))),
            ("Movie 360p", Some(("360p", "360p"))),
            ("Movie 64kbps", None),
            ("Movie 1440 pixel", None),
            ("Movie no quality", None),
        ];
        for (text, expected) in cases {
            let parsed = parse_resolution(text);
            match expected {
                Some((resolution, quality)) => {
                    let label = parsed.unwrap_or_else(|| panic!("expected resolution for {text:?}"));
                    assert_eq!(label.resolution, *resolution, "text {text:?}");
                    assert_eq!(label.quality, *quality, "text {text:?}");
                }
                None => assert!(parsed.is_none(), "expected none for {text:?}"),
            }
        }
    }

    #[test]
    fn resolution_priority_prefers_higher_tier_and_sees_filename() {
        assert_eq!(
            parse_resolution("1080p version with 4K hint").map(|r| r.resolution),
            Some("2160p")
        );
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            title: Some("Movie".into()),
            url: Some("https://cdn.example/a.mp4".into()),
            behavior_hints: StreamBehaviorHints {
                filename: Some("Movie.2021.2160p.WEB-DL.mkv".into()),
                ..Default::default()
            },
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.resolution.as_deref(), Some("2160p"));
        assert_eq!(c.quality.as_deref(), Some("4K"));
    }

    #[test]
    fn video_and_audio_codec_detection() {
        let video_cases = [
            ("x265", "HEVC"),
            ("HEVC", "HEVC"),
            ("H.265", "HEVC"),
            ("x264", "H.264"),
            ("H.264", "H.264"),
            ("AVC1", "H.264"),
            ("AV1", "AV1"),
            ("XviD", "XviD"),
            ("x26510bit", "HEVC"),
        ];
        for (text, expected) in video_cases {
            assert_eq!(
                parse_video_codec(&format!("Movie {text} 1080p")).as_deref(),
                Some(expected),
                "video {text}"
            );
        }
        assert_eq!(parse_video_codec("Movie 1080p"), None);

        let audio_cases = [
            ("DD+", "E-AC-3"),
            ("EAC3", "E-AC-3"),
            ("DDP5.1", "E-AC-3"),
            ("DTS-HD", "DTS"),
            ("TrueHD", "TrueHD"),
            ("AC3", "AC-3"),
            ("DD5.1", "AC-3"),
            ("AAC", "AAC"),
            ("Opus", "Opus"),
            ("FLAC", "FLAC"),
        ];
        for (text, expected) in audio_cases {
            assert_eq!(
                parse_audio_codec(&format!("Movie {text} 1080p")).as_deref(),
                Some(expected),
                "audio {text}"
            );
        }
        assert_eq!(parse_audio_codec("Movie 1080p"), None);
    }

    #[test]
    fn full_codec_matrix_through_normalizer() {
        let addon = test_addon("a", "Addon A");
        let s = StremioStream {
            title: Some("Movie.2020.2160p.HEVC.AAC.Russian".into()),
            url: Some("https://cdn.example/a.mkv".into()),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.video_codec.as_deref(), Some("HEVC"));
        assert_eq!(c.audio_codec.as_deref(), Some("AAC"));
        assert_eq!(c.language.as_deref(), Some("Russian"));
        assert_eq!(c.quality.as_deref(), Some("4K"));
        assert_eq!(c.resolution.as_deref(), Some("2160p"));
    }

    #[test]
    fn language_detection_cases() {
        let addon = test_addon("a", "Addon A");
        let mk = |title: &str| StremioStream {
            title: Some(title.into()),
            url: Some("https://cdn.example/a.mp4".into()),
            ..stream()
        };
        assert_eq!(
            normalize_stremio_stream(&addon, &mk("Movie Spanish 1080p"), 0)
                .language
                .as_deref(),
            Some("Spanish")
        );
        assert_eq!(
            normalize_stremio_stream(&addon, &mk("Movie Dual Audio"), 0)
                .language
                .as_deref(),
            Some("Multi")
        );
        assert_eq!(
            normalize_stremio_stream(&addon, &mk("Movie Nordic"), 0)
                .language
                .as_deref(),
            Some("Nordic")
        );
        assert_eq!(
            normalize_stremio_stream(&addon, &mk("German / Italian"), 0)
                .language
                .as_deref(),
            Some("German")
        );
        // "It" is a movie title, not Italian.
        assert_eq!(
            normalize_stremio_stream(&addon, &mk("It.2017.1080p"), 0).language,
            None
        );
    }

    #[test]
    fn seeder_patterns_and_clamping() {
        assert_eq!(parse_seeders("👤 123"), Some(123));
        assert_eq!(parse_seeders("title\n👤 42 💾 1 GB"), Some(42));
        assert_eq!(parse_seeders("👥 7"), Some(7));
        assert_eq!(parse_seeders("seeders: 1234"), Some(1234));
        assert_eq!(parse_seeders("Seeders 55"), Some(55));
        assert_eq!(parse_seeders("seeder: 9"), Some(9));
        assert_eq!(parse_seeders("1500 seeders"), Some(1500));
        assert_eq!(parse_seeders("1 seeder"), Some(1));
        assert_eq!(parse_seeders("👤 1,234"), Some(1234));
        assert_eq!(
            parse_seeders("👤 999999999999999999999"),
            Some(u32::MAX)
        );
        assert_eq!(parse_seeders("no numbers here"), None);
        assert_eq!(parse_seeders(""), None);
    }

    #[test]
    fn size_parsing_variants_and_formatting() {
        assert_eq!(
            parse_size_hint("💾 700 MB"),
            Some((700 * (1u64 << 20), "700 MB".to_string()))
        );
        assert_eq!(
            parse_size_hint("💾2.5GB"),
            Some((((2.5_f64) * (1u64 << 30) as f64).round() as u64, "2.5 GB".to_string()))
        );
        assert_eq!(
            parse_size_hint("💾 1.5 GiB"),
            Some((((1.5_f64) * (1u64 << 30) as f64).round() as u64, "1.5 GiB".to_string()))
        );
        assert_eq!(parse_size_hint("💾 10 KB"), Some((10 * 1024, "10 KB".to_string())));
        assert_eq!(parse_size_hint("1.4 GB without emoji"), None);
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1_073_741_824), "1.0 GB");
        assert_eq!(format_size(2_199_023_255_552), "2.0 TB");
    }

    #[test]
    fn btih_extraction_cases() {
        assert_eq!(
            extract_btih("magnet:?xt=urn:btih:ABCdef0123&dn=x").as_deref(),
            Some("abcdef0123")
        );
        assert_eq!(
            extract_btih("magnet:?dn=first&xt=URN:BTIH:0123456789abcdef").as_deref(),
            Some("0123456789abcdef")
        );
        assert_eq!(extract_btih("magnet:?xt=urn:btih:&dn=x"), None);
        assert_eq!(extract_btih("magnet:?xt=urn:btmh:1220ff"), None);
    }

    #[test]
    fn subtitles_are_mapped() {
        let addon = test_addon("a", "Addon A");
        let subs = vec![
            SubtitleRef {
                id: "sub-1".into(),
                url: "https://subs.example/en.vtt".into(),
                lang: "en".into(),
                label: Some("English".into()),
                format: Some("vtt".into()),
            },
            SubtitleRef {
                id: "sub-2".into(),
                url: "https://subs.example/ru.srt".into(),
                lang: "ru".into(),
                label: None,
                format: Some("srt".into()),
            },
        ];
        let s = StremioStream {
            url: Some("https://cdn.example/a.mp4".into()),
            subtitles: subs.clone(),
            ..stream()
        };
        let c = normalize_stremio_stream(&addon, &s, 0);
        assert_eq!(c.subtitles, subs);
    }

    #[test]
    fn candidate_id_changes_with_url_and_name() {
        let addon = test_addon("addon-1", "Addon One");
        let s1 = StremioStream {
            url: Some("https://cdn.example/a.mp4".into()),
            name: Some("Source A".into()),
            ..stream()
        };
        let s2 = StremioStream {
            url: Some("https://cdn.example/b.mp4".into()),
            name: Some("Source A".into()),
            ..stream()
        };
        let c1 = normalize_stremio_stream(&addon, &s1, 0);
        let c2 = normalize_stremio_stream(&addon, &s2, 0);
        assert_ne!(c1.id, c2.id);
        assert_eq!(c1.provider_id, c2.provider_id);
    }
}
