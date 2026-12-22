//! Normalization between Stremio JSON payloads and `laflix-core` models.
//!
//! Add-on payloads are untrusted JSON: every helper here extracts fields
//! defensively, ignores unknown shapes, drops records without an id or name,
//! and clamps list sizes so one hostile add-on cannot exhaust memory.

use std::sync::OnceLock;

use laflix_core::{
    AddonManifest, CatalogExtra, CatalogPage, LaflixError, ManifestCatalog, ManifestResource,
    MediaSummary, MediaType, MetaDetail, Result, Video,
};
use regex::Regex;
use serde_json::Value;
use url::Url;

/// Maximum manifest display name length, in characters.
pub const MAX_MANIFEST_NAME_CHARS: usize = 120;
/// Maximum manifest description length, in characters (truncated, not rejected).
pub const MAX_MANIFEST_DESCRIPTION_CHARS: usize = 4096;
/// Maximum catalog items kept from one catalog page.
pub const MAX_CATALOG_ITEMS: usize = 500;
/// Maximum episode entries kept from one meta payload.
pub const MAX_VIDEOS: usize = 5000;
/// Maximum similar-title entries kept from one meta payload.
pub const MAX_SIMILAR: usize = 50;
/// Maximum trailer ids kept from one meta payload.
pub const MAX_TRAILERS: usize = 50;
const MAX_MANIFEST_CATALOGS: usize = 100;
const MAX_MANIFEST_ADDON_CATALOGS: usize = 50;
const MAX_URL_CHARS: usize = 2048;

fn manifest_id_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9._-]{1,128}$").expect("static manifest id regex"))
}

fn manifest_version_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\d+(\.\d+){0,3}([-+][A-Za-z0-9.-]+)?$").expect("static version regex")
    })
}

// ---------------------------------------------------------------------------
// Primitive extraction helpers
// ---------------------------------------------------------------------------

fn non_empty_str(value: &Value) -> Option<String> {
    let s = value.as_str()?.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

fn str_or_number(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn obj_str(obj: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    obj.get(key).and_then(non_empty_str)
}

fn obj_str_or_number(obj: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    obj.get(key).and_then(str_or_number)
}

fn parse_f32_value(value: &Value) -> Option<f32> {
    let parsed = match value {
        Value::Number(n) => n.as_f64().map(|f| f as f32),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                t.parse::<f32>().ok()
            }
        }
        _ => None,
    }?;
    parsed.is_finite().then_some(parsed)
}

fn obj_f32(obj: &serde_json::Map<String, Value>, key: &str) -> Option<f32> {
    obj.get(key).and_then(parse_f32_value)
}

fn obj_u32(obj: &serde_json::Map<String, Value>, key: &str) -> Option<u32> {
    match obj.get(key)? {
        Value::Number(n) => n.as_u64().and_then(|v| u32::try_from(v).ok()),
        Value::String(s) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

/// String-or-array-of-strings (also accepts `{ "name": "..." }` objects).
fn string_list(value: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    match value {
        Some(Value::String(s)) => {
            let t = s.trim();
            if !t.is_empty() {
                push(t.to_string());
            }
        }
        Some(Value::Array(items)) => {
            for item in items {
                match item {
                    Value::String(s) => {
                        let t = s.trim();
                        if !t.is_empty() {
                            push(t.to_string());
                        }
                    }
                    Value::Object(o) => {
                        if let Some(name) = obj_str(o, "name") {
                            push(name);
                        }
                    }
                    _ => {}
                }
            }
        }
        Some(Value::Object(o)) => {
            if let Some(name) = obj_str(o, "name") {
                push(name);
            }
        }
        _ => {}
    }
    out
}

/// First maximal 4-digit run in `1850..=2100`, e.g. `"2011–2019"` → `Some("2011")`.
pub fn extract_year(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i - start == 4 {
            let candidate = &text[start..i];
            if let Ok(year) = candidate.parse::<u32>() {
                if (1850..=2100).contains(&year) {
                    return Some(candidate.to_string());
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Image URL upgrade
// ---------------------------------------------------------------------------

/// Upgrade metahub image size tokens: `/poster/small/` → `/poster/medium/`,
/// `/background/medium/` → `/background/large/`. Other hosts are untouched.
pub fn upgrade_image_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return trimmed.to_string();
    };
    let host = parsed.host_str().unwrap_or_default();
    if host != "metahub.space" && !host.ends_with(".metahub.space") {
        return trimmed.to_string();
    }
    let mut out = trimmed.to_string();
    if parsed.path().contains("/poster/small/") {
        out = out.replacen("/poster/small/", "/poster/medium/", 1);
    }
    if parsed.path().contains("/background/medium/") {
        out = out.replacen("/background/medium/", "/background/large/", 1);
    }
    out
}

// ---------------------------------------------------------------------------
// Summary + detail normalization
// ---------------------------------------------------------------------------

/// Normalize one Stremio meta/catalog record into a `MediaSummary`.
///
/// `fallback_type` is used when the record has no `type` field (catalog pages
/// pass the catalog's declared media type).
pub fn summary_from_value_typed(
    value: &Value,
    addon_id: Option<&str>,
    catalog_id: Option<&str>,
    fallback_type: &str,
) -> Option<MediaSummary> {
    let obj = value.as_object()?;
    let id = obj_str_or_number(obj, "id")?;
    let name = obj_str(obj, "name").or_else(|| obj_str(obj, "title"))?;

    let media_type = match obj_str(obj, "type") {
        Some(t) => MediaType::parse(&t),
        None => {
            let fallback = fallback_type.trim();
            if fallback.is_empty() {
                MediaType::Other
            } else {
                MediaType::parse(fallback)
            }
        }
    };

    let poster = obj_str(obj, "poster").map(|u| upgrade_image_url(&u));
    let background = obj_str(obj, "background").map(|u| upgrade_image_url(&u));
    let logo = obj_str(obj, "logo");

    let raw_release_info = obj_str(obj, "releaseInfo");
    let raw_released = obj_str(obj, "released");
    let raw_year = obj_str_or_number(obj, "year");

    let year = raw_release_info
        .as_deref()
        .and_then(extract_year)
        .or_else(|| raw_year.as_deref().and_then(extract_year))
        .or_else(|| raw_released.as_deref().and_then(extract_year));
    let release_info = raw_release_info.or(raw_released);

    let imdb_rating = obj_f32(obj, "imdbRating");

    let mut genres = string_list(obj.get("genres"));
    for g in string_list(obj.get("genre")) {
        if !genres.contains(&g) {
            genres.push(g);
        }
    }

    let description = obj_str(obj, "description").or_else(|| obj_str(obj, "overview"));
    let runtime = obj_str_or_number(obj, "runtime").map(|r| {
        // Runtime given as bare seconds/minutes number: keep it readable.
        if r.chars().all(|c| c.is_ascii_digit()) {
            format!("{r} min")
        } else {
            r
        }
    });

    let clean_id = |s: &str| -> Option<String> {
        let t = s.trim();
        (!t.is_empty()).then(|| t.to_string())
    };

    Some(MediaSummary {
        id,
        media_type,
        name,
        poster,
        background,
        logo,
        year,
        release_info,
        imdb_rating,
        genres,
        description,
        runtime,
        addon_id: addon_id.and_then(clean_id),
        catalog_id: catalog_id.and_then(clean_id),
        in_watchlist: false,
        is_favorite: false,
        watched: false,
        progress: None,
    })
}

/// Normalize one Stremio meta/catalog record using only its own `type` field.
pub fn summary_from_value(
    value: &Value,
    addon_id: Option<&str>,
    catalog_id: Option<&str>,
) -> Option<MediaSummary> {
    summary_from_value_typed(value, addon_id, catalog_id, "")
}

fn parse_video(value: &Value) -> Option<Video> {
    let obj = value.as_object()?;
    let id = obj_str_or_number(obj, "id")?;
    let title = obj_str(obj, "title")
        .or_else(|| obj_str(obj, "name"))
        .unwrap_or_else(|| id.clone());

    let season = obj_u32(obj, "season");
    let episode = obj_u32(obj, "episode").or_else(|| obj_u32(obj, "number"));
    let released = obj_str(obj, "released").or_else(|| obj_str(obj, "firstAired"));
    let overview = obj_str(obj, "overview").or_else(|| obj_str(obj, "description"));
    let thumbnail = obj_str(obj, "thumbnail");
    let rating = obj_f32(obj, "rating");

    Some(Video {
        id,
        title,
        season,
        episode,
        released,
        overview,
        thumbnail,
        rating,
    })
}

/// Normalize a Stremio `meta` object (or `{ "meta": { ... } }`) into a
/// `MetaDetail`. Returns `None` when the record lacks a usable id or name.
pub fn detail_from_value(value: &Value, addon_id: Option<&str>) -> Option<MetaDetail> {
    let source = if value.get("id").is_none()
        && value.get("meta").map(Value::is_object).unwrap_or(false)
    {
        &value["meta"]
    } else {
        value
    };
    let obj = source.as_object()?;

    let mut media = summary_from_value(source, addon_id, None)?;

    // Prefer year-style `releaseInfo` when both a release date and a year exist.
    if media.release_info.is_none() {
        if let Some(year) = obj_str_or_number(obj, "year") {
            media.release_info = Some(year);
        }
    }
    if media.year.is_none() {
        media.year = media.release_info.as_deref().and_then(extract_year);
    }

    let cast = string_list(obj.get("cast"));
    let director = string_list(obj.get("director"));
    let writer = string_list(obj.get("writer"));

    let country = match obj.get("country") {
        Some(Value::String(s)) => non_empty_str(&Value::String(s.clone())),
        Some(Value::Array(items)) => {
            let joined: Vec<String> = items.iter().filter_map(non_empty_str).collect();
            (!joined.is_empty()).then(|| joined.join(", "))
        }
        _ => None,
    };

    let awards = obj_str(obj, "awards");
    let website = obj_str(obj, "website");

    let mut videos = Vec::new();
    if let Some(Value::Array(items)) = obj.get("videos") {
        for item in items.iter().take(MAX_VIDEOS) {
            if let Some(v) = parse_video(item) {
                videos.push(v);
            }
        }
    }

    let mut similar = Vec::new();
    if let Some(Value::Array(items)) = obj.get("similar") {
        let fallback = media.media_type.as_str();
        for item in items.iter().take(MAX_SIMILAR) {
            if let Some(s) = summary_from_value_typed(item, addon_id, None, fallback) {
                similar.push(s);
            }
        }
    }

    let mut trailer_youtube_ids: Vec<String> = Vec::new();
    let mut push_trailer = |id: String| {
        if !id.is_empty() && !trailer_youtube_ids.contains(&id) && trailer_youtube_ids.len() < MAX_TRAILERS {
            trailer_youtube_ids.push(id);
        }
    };
    if let Some(Value::Array(items)) = obj.get("trailers") {
        for item in items {
            let Some(o) = item.as_object() else { continue };
            if let Some(yt) = obj_str(o, "ytId") {
                push_trailer(yt);
                continue;
            }
            let kind = obj_str(o, "type").unwrap_or_else(|| "Trailer".to_string());
            if kind.eq_ignore_ascii_case("trailer") {
                if let Some(src) = obj_str(o, "source") {
                    push_trailer(src);
                }
            }
        }
    }
    if let Some(Value::Array(items)) = obj.get("trailerStreams") {
        for item in items {
            let Some(o) = item.as_object() else { continue };
            if let Some(yt) = obj_str(o, "ytId").or_else(|| obj_str(o, "source")) {
                push_trailer(yt);
            }
        }
    }

    Some(MetaDetail {
        media,
        cast,
        director,
        writer,
        country,
        awards,
        website,
        videos,
        similar,
        trailer_youtube_ids,
        sources: Vec::new(),
    })
}

// ---------------------------------------------------------------------------
// URL handling
// ---------------------------------------------------------------------------

/// Percent-encode one path segment / extra key / extra value per RFC 3986
/// (unreserved characters pass through; spaces become `%20`, never `+`).
pub fn encode_component(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

/// Encode `extra` pairs as `key=value&key2=value2` with both sides
/// percent-encoded. Pairs with an empty key are skipped.
pub fn encode_extra(extra: &[(String, String)]) -> String {
    let mut parts = Vec::with_capacity(extra.len());
    for (k, v) in extra {
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        parts.push(format!("{}={}", encode_component(key), encode_component(v)));
    }
    parts.join("&")
}

/// Build `{base}/{resource}/{type}/{id}.json` or, with extras,
/// `{base}/{resource}/{type}/{id}/{encoded-extra}.json`.
pub fn build_resource_url(
    base_url: &str,
    resource: &str,
    media_type: &str,
    id: &str,
    extra: &[(String, String)],
) -> String {
    let base = base_url.trim_end_matches('/');
    let type_seg = encode_component(media_type.trim());
    let id_seg = encode_component(id.trim());
    let extra_seg = encode_extra(extra);
    if extra_seg.is_empty() {
        format!("{base}/{resource}/{type_seg}/{id_seg}.json")
    } else {
        format!("{base}/{resource}/{type_seg}/{id_seg}/{extra_seg}.json")
    }
}

/// Accept `https://host`, `https://host/`, `https://host/manifest.json`,
/// `https://host/some/path/manifest.json` (and path-prefix bases such as
/// `https://host/abc123`) and return the canonical manifest URL.
///
/// Rejects non-http(s) schemes, embedded credentials and fragments. A query
/// string on the manifest URL is preserved (many hosted add-ons carry their
/// config there), but never copied onto resource requests.
pub fn normalize_manifest_url(input: &str) -> Result<String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(LaflixError::InvalidInput("manifest URL is empty".into()));
    }
    let mut url = Url::parse(raw)
        .map_err(|e| LaflixError::InvalidInput(format!("invalid manifest URL: {e}")))?;
    let scheme = url.scheme().to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(LaflixError::InvalidInput(format!(
            "unsupported URL scheme '{scheme}': add-on URLs must use http or https"
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(LaflixError::InvalidInput(
            "manifest URL must not contain credentials".into(),
        ));
    }
    if url.fragment().is_some() {
        return Err(LaflixError::InvalidInput(
            "manifest URL must not contain a fragment".into(),
        ));
    }
    if url.host_str().map(str::is_empty).unwrap_or(true) {
        return Err(LaflixError::InvalidInput(
            "manifest URL is missing a host".into(),
        ));
    }

    let path = url.path().to_string();
    let new_path = if path.ends_with("/manifest.json") {
        path
    } else if path.ends_with('/') || path.is_empty() {
        format!("{path}manifest.json")
    } else {
        format!("{path}/manifest.json")
    };
    url.set_path(&new_path);
    Ok(url.to_string())
}

/// Base URL for an add-on: the manifest URL with `/manifest.json` and the
/// query string stripped, e.g. `https://example.com/addon/manifest.json` →
/// `https://example.com/addon`.
pub fn derive_base_url(manifest_url: &str) -> Result<String> {
    let normalized = normalize_manifest_url(manifest_url)?;
    let url = Url::parse(&normalized)
        .map_err(|e| LaflixError::InvalidInput(format!("invalid manifest URL: {e}")))?;
    let path = url.path().to_string();
    let stripped = path.strip_suffix("/manifest.json").unwrap_or(&path);
    let trimmed = stripped.trim_end_matches('/');
    let origin = url.origin().ascii_serialization();
    if trimmed.is_empty() {
        return Ok(origin);
    }
    Ok(format!("{origin}{trimmed}"))
}

// ---------------------------------------------------------------------------
// Manifest parsing + validation
// ---------------------------------------------------------------------------

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect()
    }
}

fn sanitize_url_field(value: Option<&str>) -> Option<String> {
    let s = value?.trim();
    if s.is_empty() {
        return None;
    }
    (s.chars().count() <= MAX_URL_CHARS).then(|| s.to_string())
}

fn sanitize_catalog(cat: &ManifestCatalog) -> Option<ManifestCatalog> {
    let media_type = cat.media_type.trim().to_string();
    let id = cat.id.trim().to_string();
    if media_type.is_empty() || id.is_empty() {
        return None;
    }
    let name = cat
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| truncate_chars(s, MAX_MANIFEST_NAME_CHARS));
    let genres = cat
        .genres
        .as_ref()
        .map(|g| {
            let mut out: Vec<String> = Vec::new();
            for item in g {
                let t = item.trim();
                if !t.is_empty() && !out.iter().any(|x| x == t) {
                    out.push(t.to_string());
                }
            }
            out
        })
        .filter(|g| !g.is_empty());

    let mut extra: Vec<CatalogExtra> = Vec::new();
    let mut seen_extra: Vec<String> = Vec::new();
    for e in &cat.extra {
        let raw_name = e.name().trim().to_string();
        if raw_name.is_empty() || seen_extra.contains(&raw_name) {
            continue;
        }
        seen_extra.push(raw_name.clone());
        match e {
            CatalogExtra::Name(_) => extra.push(CatalogExtra::Name(raw_name)),
            CatalogExtra::Full {
                options,
                is_required,
                options_limit,
                ..
            } => {
                let clean_options = options.as_ref().map(|opts| {
                    let mut out: Vec<String> = Vec::new();
                    for o in opts {
                        let t = o.trim();
                        if !t.is_empty() && !out.iter().any(|x| x == t) {
                            out.push(t.to_string());
                        }
                    }
                    out
                });
                extra.push(CatalogExtra::Full {
                    name: raw_name,
                    options: clean_options,
                    is_required: *is_required,
                    options_limit: *options_limit,
                });
            }
        }
    }

    let mut extra_supported: Vec<String> = Vec::new();
    for name in &cat.extra_supported {
        let t = name.trim();
        if !t.is_empty() && !extra_supported.iter().any(|x| x == t) {
            extra_supported.push(t.to_string());
        }
    }
    let mut extra_required: Vec<String> = Vec::new();
    for name in &cat.extra_required {
        let t = name.trim();
        if !t.is_empty() && !extra_required.iter().any(|x| x == t) {
            extra_required.push(t.to_string());
        }
    }

    Some(ManifestCatalog {
        media_type,
        id,
        name,
        genres,
        extra,
        extra_supported,
        extra_required,
    })
}

fn sanitize_manifest(mut manifest: AddonManifest) -> AddonManifest {
    manifest.id = manifest.id.trim().to_string();
    manifest.name = manifest.name.trim().to_string();
    manifest.version = manifest.version.trim().to_string();
    manifest.description = manifest
        .description
        .map(|d| truncate_chars(d.trim(), MAX_MANIFEST_DESCRIPTION_CHARS))
        .filter(|d| !d.is_empty());
    manifest.logo = sanitize_url_field(manifest.logo.as_deref());
    manifest.background = sanitize_url_field(manifest.background.as_deref());

    // Resources: trim names, drop empties, dedupe bare duplicates.
    let mut resources: Vec<ManifestResource> = Vec::new();
    for r in manifest.resources.into_iter() {
        match r {
            ManifestResource::Name(n) => {
                let t = n.trim();
                if !t.is_empty() && !resources.iter().any(|x| x == &ManifestResource::Name(t.to_string())) {
                    resources.push(ManifestResource::Name(t.to_string()));
                }
            }
            ManifestResource::Full {
                name,
                types,
                id_prefixes,
            } => {
                let t = name.trim();
                if t.is_empty() {
                    continue;
                }
                let types = clean_string_vec(types);
                let id_prefixes = clean_string_vec(id_prefixes);
                let entry = ManifestResource::Full {
                    name: t.to_string(),
                    types: types.clone(),
                    id_prefixes: id_prefixes.clone(),
                };
                if !resources.contains(&entry) {
                    resources.push(entry);
                }
            }
        }
    }
    manifest.resources = resources;

    manifest.types = clean_string_vec(manifest.types);
    manifest.id_prefixes = clean_string_vec(manifest.id_prefixes);
    manifest.catalogs = manifest
        .catalogs
        .iter()
        .filter_map(sanitize_catalog)
        .take(MAX_MANIFEST_CATALOGS)
        .collect();
    manifest.addon_catalogs = manifest
        .addon_catalogs
        .iter()
        .filter_map(sanitize_catalog)
        .take(MAX_MANIFEST_ADDON_CATALOGS)
        .collect();
    manifest.contact_email = manifest
        .contact_email
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty());
    manifest
}

fn clean_string_vec(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let t = item.trim();
        if !t.is_empty() && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    out
}

/// Validate the semantic manifest rules from the contract. Assumes
/// `sanitize_manifest` already ran.
pub fn validate_manifest_rules(manifest: &AddonManifest) -> Result<()> {
    if manifest.id.is_empty() {
        return Err(LaflixError::Validation("manifest id is empty".into()));
    }
    if !manifest_id_regex().is_match(&manifest.id) {
        return Err(LaflixError::Validation(format!(
            "manifest id '{}' is invalid: expected 1-128 characters from [A-Za-z0-9._-]",
            manifest.id
        )));
    }
    if manifest.name.is_empty() {
        return Err(LaflixError::Validation("manifest name is empty".into()));
    }
    if manifest.name.chars().count() > MAX_MANIFEST_NAME_CHARS {
        return Err(LaflixError::Validation(format!(
            "manifest name exceeds {MAX_MANIFEST_NAME_CHARS} characters"
        )));
    }
    if manifest.name.chars().any(|c| c.is_control()) {
        return Err(LaflixError::Validation(
            "manifest name contains control characters".into(),
        ));
    }
    if manifest.version.is_empty() {
        return Err(LaflixError::Validation("manifest version is empty".into()));
    }
    if !manifest_version_regex().is_match(&manifest.version) {
        return Err(LaflixError::Validation(format!(
            "manifest version '{}' is invalid",
            manifest.version
        )));
    }
    if manifest.resources.is_empty() {
        return Err(LaflixError::Validation(
            "manifest must declare at least one resource".into(),
        ));
    }
    if !manifest.catalogs.is_empty() && manifest.types.is_empty() {
        return Err(LaflixError::Validation(
            "manifest declares catalogs but no types".into(),
        ));
    }
    Ok(())
}

/// Parse + sanitize + validate a Stremio manifest. Malformed JSON shapes are
/// `Upstream`; rule violations are `Validation`.
pub fn parse_manifest(value: &Value) -> Result<AddonManifest> {
    if !value.is_object() {
        return Err(LaflixError::Upstream(
            "manifest payload is not a JSON object".into(),
        ));
    }
    let manifest: AddonManifest = serde_json::from_value(value.clone())
        .map_err(|e| LaflixError::Upstream(format!("malformed manifest: {e}")))?;
    let manifest = sanitize_manifest(manifest);
    validate_manifest_rules(&manifest)?;
    Ok(manifest)
}

/// Lenient manifest parse for third-party `addon_catalog` listing entries:
/// keeps the listed shape (id/name/version non-empty) without the strict
/// install-time regex rules. Entries are re-verified live before being
/// presented as reachable.
pub fn parse_listing_manifest(value: &Value) -> Option<AddonManifest> {
    if !value.is_object() {
        return None;
    }
    let manifest: AddonManifest = serde_json::from_value(value.clone()).ok()?;
    let manifest = sanitize_manifest(manifest);
    if manifest.id.is_empty()
        || manifest.id.chars().count() > 128
        || manifest.name.is_empty()
        || manifest.version.is_empty()
    {
        return None;
    }
    Some(manifest)
}

// ---------------------------------------------------------------------------
// Catalog page parsing
// ---------------------------------------------------------------------------

/// Parse `{ "metas": [...] }` into a normalized `CatalogPage`.
pub fn catalog_page_from_value(
    value: &Value,
    addon_id: &str,
    catalog: &ManifestCatalog,
    skip: u32,
) -> Result<CatalogPage> {
    let metas = value
        .get("metas")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            LaflixError::Upstream(format!(
                "catalog response from add-on '{addon_id}' is missing the 'metas' array"
            ))
        })?;

    let mut items = Vec::new();
    for raw in metas.iter().take(MAX_CATALOG_ITEMS) {
        if let Some(summary) = summary_from_value_typed(
            raw,
            Some(addon_id),
            Some(&catalog.id),
            &catalog.media_type,
        ) {
            items.push(summary);
        }
    }
    let has_more = !items.is_empty();
    Ok(CatalogPage {
        addon_id: addon_id.to_string(),
        catalog_id: catalog.id.clone(),
        media_type: MediaType::parse(&catalog.media_type),
        name: catalog.display_name(),
        items,
        has_more,
        skip,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn upgrade_image_url_only_rewrites_metahub_tokens() {
        assert_eq!(
            upgrade_image_url("https://images.metahub.space/poster/small/tt0133093/img"),
            "https://images.metahub.space/poster/medium/tt0133093/img"
        );
        assert_eq!(
            upgrade_image_url("https://images.metahub.space/background/medium/tt0133093/img"),
            "https://images.metahub.space/background/large/tt0133093/img"
        );
        // Already-large tokens stay put.
        let poster_large = "https://images.metahub.space/poster/large/tt0133093/img";
        assert_eq!(upgrade_image_url(poster_large), poster_large);
        // Other hosts are never rewritten.
        let other = "https://cdn.example.com/poster/small/x.jpg";
        assert_eq!(upgrade_image_url(other), other);
        assert_eq!(upgrade_image_url(""), "");
    }

    #[test]
    fn normalize_manifest_url_accepts_documented_forms() {
        assert_eq!(
            normalize_manifest_url("https://example.com").unwrap(),
            "https://example.com/manifest.json"
        );
        assert_eq!(
            normalize_manifest_url("https://example.com/").unwrap(),
            "https://example.com/manifest.json"
        );
        assert_eq!(
            normalize_manifest_url("https://example.com/manifest.json").unwrap(),
            "https://example.com/manifest.json"
        );
        assert_eq!(
            normalize_manifest_url("https://example.com/abc123/manifest.json").unwrap(),
            "https://example.com/abc123/manifest.json"
        );
        assert_eq!(
            normalize_manifest_url("  https://example.com/abc123  ").unwrap(),
            "https://example.com/abc123/manifest.json"
        );
        assert_eq!(
            normalize_manifest_url("https://example.com/manifest.json?token=abc").unwrap(),
            "https://example.com/manifest.json?token=abc"
        );
        // Percent-encoded path segments must survive normalization unchanged.
        assert_eq!(
            normalize_manifest_url("https://example.com/abc%20def/manifest.json").unwrap(),
            "https://example.com/abc%20def/manifest.json"
        );
        assert_eq!(
            normalize_manifest_url("https://example.com/abc%20def").unwrap(),
            "https://example.com/abc%20def/manifest.json"
        );
    }

    #[test]
    fn normalize_manifest_url_rejects_bad_input() {
        assert!(normalize_manifest_url("").is_err());
        assert!(normalize_manifest_url("ftp://example.com/manifest.json").is_err());
        assert!(normalize_manifest_url("file:///etc/passwd").is_err());
        assert!(normalize_manifest_url("https://user:pass@example.com/manifest.json").is_err());
        assert!(normalize_manifest_url("https://example.com/manifest.json#frag").is_err());
        assert!(normalize_manifest_url("not a url").is_err());
    }

    #[test]
    fn derive_base_url_strips_manifest_and_query() {
        assert_eq!(
            derive_base_url("https://v3-cinemeta.strem.io/manifest.json").unwrap(),
            "https://v3-cinemeta.strem.io"
        );
        assert_eq!(
            derive_base_url("https://example.com/abc123/manifest.json").unwrap(),
            "https://example.com/abc123"
        );
        assert_eq!(
            derive_base_url("https://example.com/abc123/").unwrap(),
            "https://example.com/abc123"
        );
        assert_eq!(
            derive_base_url("https://example.com/manifest.json?token=a%20b").unwrap(),
            "https://example.com"
        );
        assert_eq!(
            derive_base_url("https://example.com/a/b/manifest.json").unwrap(),
            "https://example.com/a/b"
        );
    }

    #[test]
    fn extra_and_resource_url_encoding() {
        let extra = vec![
            ("search".to_string(), "the matrix".to_string()),
            ("genre".to_string(), "Sci-Fi & Fantasy".to_string()),
        ];
        assert_eq!(encode_extra(&extra), "search=the%20matrix&genre=Sci-Fi%20%26%20Fantasy");
        assert_eq!(
            build_resource_url("https://example.com/abc123", "catalog", "movie", "top", &extra),
            "https://example.com/abc123/catalog/movie/top/search=the%20matrix&genre=Sci-Fi%20%26%20Fantasy.json"
        );
        assert_eq!(
            build_resource_url("https://example.com/abc123/", "catalog", "movie", "top", &[]),
            "https://example.com/abc123/catalog/movie/top.json"
        );
        assert_eq!(
            build_resource_url("https://example.com", "meta", "series", "tt 094/4947", &[]),
            "https://example.com/meta/series/tt%20094%2F4947.json"
        );
    }

    #[test]
    fn summary_normalizes_strings_arrays_and_ratings() {
        let v = json!({
            "id": "tt0133093",
            "type": "movie",
            "name": "The Matrix",
            "poster": "https://images.metahub.space/poster/small/tt0133093/img",
            "background": "https://images.metahub.space/background/medium/tt0133093/img",
            "releaseInfo": "1999–2003",
            "imdbRating": "8.7",
            "genre": "Action",
            "genres": ["Sci-Fi", "Action"],
            "description": "A hacker learns the truth.",
            "runtime": "136 min"
        });
        let s = summary_from_value(&v, Some("addon.x"), Some("top")).unwrap();
        assert_eq!(s.media_type, MediaType::Movie);
        assert_eq!(s.year.as_deref(), Some("1999"));
        assert_eq!(s.release_info.as_deref(), Some("1999–2003"));
        assert_eq!(s.imdb_rating, Some(8.7));
        assert_eq!(s.genres, vec!["Sci-Fi", "Action"]);
        assert_eq!(s.addon_id.as_deref(), Some("addon.x"));
        assert_eq!(s.catalog_id.as_deref(), Some("top"));
        assert!(s.poster.as_deref().unwrap().contains("/poster/medium/"));
        assert!(s.background.as_deref().unwrap().contains("/background/large/"));

        // Numeric rating, empty string rating, missing type fallback.
        let v2 = json!({"id": 42, "name": "Numeric", "imdbRating": 7, "type": ""});
        let s2 = summary_from_value_typed(&v2, None, None, "series").unwrap();
        assert_eq!(s2.id, "42");
        assert_eq!(s2.media_type, MediaType::Series);
        assert_eq!(s2.imdb_rating, Some(7.0));
        let v3 = json!({"id": "x", "name": "Empty rating", "imdbRating": ""});
        assert_eq!(summary_from_value(&v3, None, None).unwrap().imdb_rating, None);

        // Records without id or name are dropped.
        assert!(summary_from_value(&json!({"name": "No id"}), None, None).is_none());
        assert!(summary_from_value(&json!({"id": "tt1", "name": "  "}), None, None).is_none());
        assert!(summary_from_value(&json!("not an object"), None, None).is_none());
    }

    #[test]
    fn detail_normalizes_cinemeta_series_shape() {
        let v = json!({
            "id": "tt0944947",
            "type": "series",
            "name": "Game of Thrones",
            "poster": "https://images.metahub.space/poster/small/tt0944947/img",
            "background": "https://images.metahub.space/background/medium/tt0944947/img",
            "logo": "https://images.metahub.space/logo/medium/tt0944947/img",
            "description": "Nine noble families.",
            "cast": ["Emilia Clarke", "Kit Harington"],
            "director": null,
            "writer": ["David Benioff", "D.B. Weiss"],
            "country": "United States, United Kingdom",
            "awards": "Won 59 Emmys",
            "genre": ["Drama", "Fantasy"],
            "imdbRating": "9.2",
            "runtime": "57 min",
            "year": "2011–2019",
            "releaseInfo": "2011–2019",
            "trailers": [{"source": "KPLWWIOCOOQ", "type": "Trailer"}],
            "trailerStreams": [{"title": "T", "ytId": "BpJYNVhGf1s"}],
            "videos": [
                {"id": "tt0944947:1:1", "name": "Winter Is Coming", "season": 1, "number": 1,
                 "firstAired": "2011-04-17T00:00:00.000Z", "overview": "Eddard Stark.",
                 "thumbnail": "https://episodes.metahub.space/x.jpg", "rating": "8.9",
                 "description": "dup", "episode": 1, "released": "2011-04-17T00:00:00.000Z"},
                {"id": "tt0944947:1:2", "name": "The Kingsroad", "season": 1, "episode": 2,
                 "released": "2011-04-24", "rating": 8.4}
            ]
        });
        let d = detail_from_value(&v, Some("com.linvo.cinemeta")).unwrap();
        assert_eq!(d.media.id, "tt0944947");
        assert_eq!(d.media.media_type, MediaType::Series);
        assert_eq!(d.media.year.as_deref(), Some("2011"));
        assert_eq!(d.cast, vec!["Emilia Clarke", "Kit Harington"]);
        assert!(d.director.is_empty());
        assert_eq!(d.writer.len(), 2);
        assert_eq!(d.country.as_deref(), Some("United States, United Kingdom"));
        assert_eq!(d.videos.len(), 2);
        assert_eq!(d.videos[0].title, "Winter Is Coming");
        assert_eq!(d.videos[0].season, Some(1));
        assert_eq!(d.videos[0].episode, Some(1));
        assert_eq!(d.videos[0].rating, Some(8.9));
        assert_eq!(d.videos[1].rating, Some(8.4));
        assert_eq!(
            d.trailer_youtube_ids,
            vec!["KPLWWIOCOOQ".to_string(), "BpJYNVhGf1s".to_string()]
        );
    }

    #[test]
    fn manifest_validation_rules() {
        let good = json!({
            "id": "com.test.addon",
            "version": "1.2.3-beta.1",
            "name": "Test",
            "resources": ["catalog", {"name": "meta", "types": ["movie"], "idPrefixes": ["tt"]}],
            "types": ["movie"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Top", "extra": [{"name": "search"}, "skip"]}]
        });
        let m = parse_manifest(&good).unwrap();
        assert_eq!(m.id, "com.test.addon");
        assert_eq!(m.catalogs.len(), 1);
        assert!(m.supports_resource("meta", "movie", "tt123"));
        assert!(!m.supports_resource("meta", "series", "tt123"));

        for (field, bad) in [
            ("id", json!("com.test addon")),
            ("version", json!("v1.0")),
            ("name", json!("")),
            ("resources", json!([])),
        ] {
            let mut v = good.clone();
            v[field] = bad;
            let err = parse_manifest(&v).unwrap_err();
            assert!(matches!(err, LaflixError::Validation(_)), "field {field}: {err:?}");
        }
        // Missing fields.
        for field in ["id", "name", "version", "resources"] {
            let mut v = good.clone();
            v.as_object_mut().unwrap().remove(field);
            assert!(parse_manifest(&v).is_err(), "missing {field} should fail");
        }
        // Catalogs require at least one type.
        let mut v = good.clone();
        v["types"] = json!([]);
        assert!(matches!(parse_manifest(&v).unwrap_err(), LaflixError::Validation(_)));
        // Over-long name is rejected; over-long description is truncated.
        let mut v = good.clone();
        v["name"] = json!("x".repeat(121));
        assert!(matches!(parse_manifest(&v).unwrap_err(), LaflixError::Validation(_)));
        let mut v = good.clone();
        v["description"] = json!("d".repeat(10_000));
        assert_eq!(parse_manifest(&v).unwrap().description.unwrap().chars().count(), 4096);
        assert!(parse_manifest(&json!([1, 2, 3])).is_err());
    }

    #[test]
    fn catalog_page_uses_fallback_type_and_clamps() {
        let cat = ManifestCatalog {
            media_type: "series".into(),
            id: "top".into(),
            name: Some("Popular".into()),
            genres: None,
            extra: vec![],
            extra_supported: vec![],
            extra_required: vec![],
        };
        let mut metas = Vec::new();
        for i in 0..620 {
            metas.push(json!({"id": format!("tt{i}"), "name": format!("Show {i}")}));
        }
        let page = catalog_page_from_value(&json!({"metas": metas}), "addon.a", &cat, 100).unwrap();
        assert_eq!(page.items.len(), MAX_CATALOG_ITEMS);
        assert!(page.has_more);
        assert_eq!(page.media_type, MediaType::Series);
        assert_eq!(page.items[0].media_type, MediaType::Series);
        assert_eq!(page.name, "Popular");
        assert_eq!(page.skip, 100);
        assert!(catalog_page_from_value(&json!({"stale": []}), "a", &cat, 0).is_err());
    }

    #[test]
    fn extract_year_scans_first_four_digit_run() {
        assert_eq!(extract_year("2011–2019").as_deref(), Some("2011"));
        assert_eq!(extract_year("1999-03-31T00:00:00Z").as_deref(), Some("1999"));
        assert_eq!(extract_year("S01E02"), None);
        assert_eq!(extract_year("169 min"), None);
        assert_eq!(extract_year("(2008)").as_deref(), Some("2008"));
        assert_eq!(extract_year("12345"), None);
    }
}
