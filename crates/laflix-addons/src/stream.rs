//! Raw Stremio stream object + defensive parsers for stream and subtitle
//! lists. The providers crate normalizes `StremioStream` into playable
//! candidates; this crate only guarantees the wire shape.

use laflix_core::{StreamBehaviorHints, SubtitleRef};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Maximum streams kept from one `/stream` response.
pub const MAX_STREAMS: usize = 200;
/// Maximum subtitle references kept from one response.
pub const MAX_SUBTITLE_REFS: usize = 2000;

/// Raw Stremio stream object (normalized later by laflix-providers).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StremioStream {
    #[serde(default, deserialize_with = "de_opt_string")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub url: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub yt_id: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub info_hash: Option<String>,
    #[serde(default, deserialize_with = "de_opt_u32")]
    pub file_idx: Option<u32>,
    #[serde(default, deserialize_with = "de_behavior_hints")]
    pub behavior_hints: StreamBehaviorHints,
    #[serde(default, deserialize_with = "de_subtitles")]
    pub subtitles: Vec<SubtitleRef>,
}

impl StremioStream {
    /// Minimal stream pointing at a single URL.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: Some(url.into()),
            ..Self::default()
        }
    }

    /// True when the stream carries at least one playable target (`url`,
    /// `ytId` or `infoHash`). Entries without any are dropped by the client.
    pub fn has_target(&self) -> bool {
        self.url.as_deref().map(str::trim).is_some_and(|s| !s.is_empty())
            || self
                .yt_id
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty())
            || self
                .info_hash
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty())
    }

    /// Tolerant parse of one raw stream object. Returns `None` for non-objects
    /// and for entries without `url`, `ytId` or `infoHash`.
    pub fn from_value(value: &Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        let stream: Self = serde_json::from_value(value.clone()).ok()?;
        stream.has_target().then_some(stream)
    }
}

// ---------------------------------------------------------------------------
// Field parsers shared by stream + subtitle parsing
// ---------------------------------------------------------------------------

fn trim_to_option(raw: &str) -> Option<String> {
    let t = raw.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn value_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => trim_to_option(s),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn de_opt_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value_to_string(&value))
}

fn parse_u32(value: &Value) -> Option<u32> {
    match value {
        Value::Number(n) => n.as_u64().and_then(|v| u32::try_from(v).ok()),
        Value::String(s) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

fn de_opt_u32<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_u32(&value))
}

fn parse_u64(value: &Value) -> Option<u64> {
    match value {
        Value::Number(n) => n.as_u64().or_else(|| {
            n.as_f64()
                .filter(|f| f.is_finite() && *f >= 0.0)
                .map(|f| f as u64)
        }),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn parse_behavior_hints(value: &Value) -> StreamBehaviorHints {
    let Some(obj) = value.as_object() else {
        return StreamBehaviorHints::default();
    };
    StreamBehaviorHints {
        filename: obj.get("filename").and_then(value_to_string),
        binge_group: obj.get("bingeGroup").and_then(value_to_string),
        video_size: obj.get("videoSize").and_then(parse_u64),
        video_hash: obj.get("videoHash").and_then(value_to_string),
    }
}

fn de_behavior_hints<'de, D>(deserializer: D) -> Result<StreamBehaviorHints, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_behavior_hints(&value))
}

fn de_subtitles<'de, D>(deserializer: D) -> Result<Vec<SubtitleRef>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_subtitle_refs(Some(&value)))
}

fn truncate_label(s: &str) -> String {
    const MAX_LABEL_CHARS: usize = 200;
    if s.chars().count() <= MAX_LABEL_CHARS {
        s.to_string()
    } else {
        s.chars().take(MAX_LABEL_CHARS).collect()
    }
}

fn format_from_url(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or(path);
    let (_, ext) = last.rsplit_once('.')?;
    let ext = ext.trim().to_ascii_lowercase();
    if (2..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        Some(ext)
    } else {
        None
    }
}

/// Parse one subtitle object (`{id, url, lang, ...}`) into a `SubtitleRef`.
/// Requires a non-empty `url`; drops entries without one.
pub fn subtitle_ref_from_value(value: &Value) -> Option<SubtitleRef> {
    let obj = value.as_object()?;
    let url = obj.get("url").and_then(value_to_string)?;
    let id = obj
        .get("id")
        .and_then(value_to_string)
        .unwrap_or_else(|| url.clone());
    let lang = obj
        .get("lang")
        .and_then(value_to_string)
        .map(|l| l.to_ascii_lowercase())
        .unwrap_or_else(|| "und".to_string());

    let explicit_label = obj
        .get("subtitleFileName")
        .and_then(value_to_string)
        .or_else(|| obj.get("label").and_then(value_to_string))
        .or_else(|| obj.get("title").and_then(value_to_string))
        .or_else(|| obj.get("SubFileName").and_then(value_to_string));
    let filename_for_format = obj
        .get("subtitleFileName")
        .and_then(value_to_string)
        .or_else(|| obj.get("SubFileName").and_then(value_to_string));
    let label = match explicit_label {
        Some(l) => Some(truncate_label(&l)),
        None if lang != "und" => Some(lang.clone()),
        None => None,
    };

    let format = obj
        .get("format")
        .and_then(value_to_string)
        .or_else(|| obj.get("SubFormat").and_then(value_to_string))
        .map(|f| f.to_ascii_lowercase())
        .or_else(|| format_from_url(&url))
        .or_else(|| filename_for_format.as_deref().and_then(format_from_url));

    Some(SubtitleRef {
        id,
        url,
        lang,
        label,
        format,
    })
}

/// Parse a `subtitles` array (or a`{ "subtitles": [...] }` wrapper) into
/// normalized subtitle references, clamped to [`MAX_SUBTITLE_REFS`].
pub fn parse_subtitle_refs(value: Option<&Value>) -> Vec<SubtitleRef> {
    let Some(value) = value else {
        return Vec::new();
    };
    let array = if let Some(arr) = value.as_array() {
        arr
    } else if let Some(arr) = value.get("subtitles").and_then(Value::as_array) {
        arr
    } else {
        return Vec::new();
    };
    array
        .iter()
        .take(MAX_SUBTITLE_REFS)
        .filter_map(subtitle_ref_from_value)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stream_parses_full_stremio_shape() {
        let raw = json!({
            "name": "Torrentio\n4K",
            "title": "Movie 2020 2160p",
            "description": "Seeders: 12",
            "url": "https://example.com/stream",
            "ytId": "dQw4w9WgXcQ",
            "infoHash": "ABCDEF0123456789",
            "fileIdx": 1,
            "behaviorHints": {
                "filename": "movie.mkv",
                "bingeGroup": "grp",
                "videoSize": 12345678901u64,
                "videoHash": "deadbeef"
            },
            "subtitles": [
                {"id": "1", "url": "https://subs.example/1.srt", "lang": "eng"},
                {"url": "https://subs.example/2.vtt", "lang": "spa", "subtitleFileName": "Spanish.vtt"}
            ],
            "unknownField": {"ignored": true}
        });
        let s = StremioStream::from_value(&raw).unwrap();
        assert_eq!(s.name.as_deref(), Some("Torrentio\n4K"));
        assert_eq!(s.yt_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(s.info_hash.as_deref(), Some("ABCDEF0123456789"));
        assert_eq!(s.file_idx, Some(1));
        assert_eq!(s.behavior_hints.filename.as_deref(), Some("movie.mkv"));
        assert_eq!(s.behavior_hints.video_size, Some(12345678901));
        assert_eq!(s.behavior_hints.video_hash.as_deref(), Some("deadbeef"));
        assert_eq!(s.subtitles.len(), 2);
        assert_eq!(s.subtitles[0].id, "1");
        assert_eq!(s.subtitles[0].lang, "eng");
        assert_eq!(s.subtitles[0].label.as_deref(), Some("eng"));
        assert_eq!(s.subtitles[0].format.as_deref(), Some("srt"));
        assert_eq!(s.subtitles[1].id, "https://subs.example/2.vtt");
        assert_eq!(s.subtitles[1].label.as_deref(), Some("Spanish.vtt"));
    }

    #[test]
    fn stream_tolerates_string_numbers_and_missing_fields() {
        let raw = json!({
            "url": "https://example.com/a.m3u8",
            "fileIdx": "2",
            "behaviorHints": {"videoSize": "999", "videoHash": 42},
            "subtitles": "not-an-array"
        });
        let s = StremioStream::from_value(&raw).unwrap();
        assert_eq!(s.file_idx, Some(2));
        assert_eq!(s.behavior_hints.video_size, Some(999));
        assert!(s.subtitles.is_empty());
        assert!(s.behavior_hints.binge_group.is_none());
        // Also deserializes via serde with a non-numeric fileIdx.
        let s2: StremioStream = serde_json::from_value(json!({"infoHash": "abc", "fileIdx": "x"})).unwrap();
        assert_eq!(s2.file_idx, None);
        assert_eq!(s2.info_hash.as_deref(), Some("abc"));
    }

    #[test]
    fn stream_without_any_target_is_skipped() {
        for raw in [
            json!({"name": "No link"}),
            json!({"url": "  ", "ytId": "", "infoHash": null}),
            json!("garbage"),
            json!([]),
        ] {
            assert!(StremioStream::from_value(&raw).is_none(), "{raw}");
        }
        let s = StremioStream::new("https://example.com/x.mp4");
        assert!(s.has_target());
        assert_eq!(s.url.as_deref(), Some("https://example.com/x.mp4"));
    }

    #[test]
    fn subtitles_parse_opensubtitles_shape() {
        let v = json!({
            "subtitles": [
                {"id": "3372882", "url": "https://subs5.strem.io/x", "SubEncoding": "CP1252", "lang": "eng",
                 "subtitleFileName": "The.Matrix.1999.720p.HDDVD.DTS.x264-ESiR.ENG.srt"},
                {"id": "2", "url": "https://subs.example/file.SRT?token=1", "lang": "POR"},
                {"url": ""},
                {"id": "3"}
            ],
            "cacheMaxAge": 600
        });
        let refs = parse_subtitle_refs(Some(&v));
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].id, "3372882");
        assert_eq!(refs[0].format.as_deref(), Some("srt"));
        assert_eq!(
            refs[0].label.as_deref(),
            Some("The.Matrix.1999.720p.HDDVD.DTS.x264-ESiR.ENG.srt")
        );
        assert_eq!(refs[1].lang, "por");
        assert_eq!(refs[1].format.as_deref(), Some("srt"));
        assert_eq!(refs[1].label.as_deref(), Some("por"));
    }
}
