//! Pure mpv JSON IPC protocol helpers.
//!
//! Everything in this module is deterministic and free of I/O so the wire
//! shapes, track parsing and state transitions can be unit tested without an
//! mpv binary.

use laflix_core::models::{MediaTrack, PlaybackStats, TrackKind};
use serde_json::{json, Value};

use crate::types::{MpvLoadOptions, MpvSnapshot};

/// mpv rejects IPC lines larger than this; a single newline-delimited message
/// is refused once it would cross this boundary.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

/// Format a finite `f64` without a trailing `.0` and without scientific
/// notation for ordinary values.
pub fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// mpv's `loadfile` options argument: one comma-separated `key=value` string.
pub fn build_load_options(opts: &MpvLoadOptions) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(start) = opts.start_seconds {
        if start.is_finite() && start > 0.0 {
            parts.push(format!("start={}", format_number(start)));
        }
    }
    parts.push("pause=no".to_string());
    parts.join(",")
}

/// Full mpv `loadfile` command array.
///
/// `loadfile <url> replace -1 <options>` — the `-1` playlist index is required
/// by mpv 0.38+ whenever the options argument is present. Headers, languages
/// and external subtitles are applied after this command returns.
pub fn build_load_args(url: &str, opts: &MpvLoadOptions) -> Vec<Value> {
    vec![
        json!("loadfile"),
        json!(url),
        json!("replace"),
        json!(-1),
        json!(build_load_options(opts)),
    ]
}

/// Format `(name, value)` header pairs into the string list accepted by mpv's
/// `http-header-fields` property. Entries whose name is empty or contains a
/// colon/control character are dropped; CR/LF/NUL inside values become spaces
/// so a header value cannot smuggle a second header line.
pub fn format_http_headers(headers: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (name, value) in headers {
        let name = name.trim();
        if name.is_empty()
            || name.contains(':')
            || name.chars().any(|c| c.is_control())
        {
            continue;
        }
        let value: String = value
            .chars()
            .map(|c| if c == '\r' || c == '\n' || c == '\0' { ' ' } else { c })
            .collect();
        let value = value.trim();
        if value.is_empty() {
            out.push(format!("{name}:"));
        } else {
            out.push(format!("{name}: {value}"));
        }
    }
    out
}

fn opt_nonempty_str(value: Option<&Value>) -> Option<String> {
    let text = value?.as_str()?.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn value_as_f64(value: &Value) -> Option<f64> {
    if let Some(number) = value.as_f64() {
        return Some(number);
    }
    value.as_str().and_then(|text| text.trim().parse::<f64>().ok())
}

fn value_as_u64(value: &Value) -> Option<u64> {
    if let Some(number) = value.as_u64() {
        return Some(number);
    }
    if let Some(number) = value.as_i64() {
        return u64::try_from(number).ok();
    }
    value_as_f64(value)
        .filter(|number| number.is_finite() && *number >= 0.0)
        .map(|number| number as u64)
}

/// Convert an mpv track identifier (number or string such as `"no"`/`"auto"`)
/// into its canonical string form.
fn value_to_track_id(value: &Value) -> Option<String> {
    match value {
        Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                Some(int.to_string())
            } else if let Some(uint) = number.as_u64() {
                Some(uint.to_string())
            } else {
                number.as_f64().map(format_number)
            }
        }
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        _ => None,
    }
}

fn parse_track(item: &Value) -> Option<MediaTrack> {
    let object = item.as_object()?;
    let kind = match object.get("type").and_then(Value::as_str)? {
        "video" => TrackKind::Video,
        "audio" => TrackKind::Audio,
        "sub" => TrackKind::Subtitle,
        _ => return None,
    };
    let id = value_to_track_id(object.get("id")?)?;
    let flag = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    Some(MediaTrack {
        id,
        kind,
        title: opt_nonempty_str(object.get("title")),
        lang: opt_nonempty_str(object.get("lang")),
        codec: opt_nonempty_str(object.get("codec")),
        selected: flag("selected"),
        external: flag("external"),
        default: flag("default"),
    })
}

/// Parse mpv's `track-list` property value into core [`MediaTrack`]s.
/// Unknown track types and entries without a usable id are skipped.
pub fn parse_track_list(value: &Value) -> Vec<MediaTrack> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    items.iter().filter_map(parse_track).collect()
}

/// Parse a `current-tracks/<type>` property value into the selected track id.
/// Accepts the track object (`{"id": ...}`), a bare number/string, or null /
/// missing data (returns `None`).
pub fn parse_current_track(data: &Value) -> Option<String> {
    match data {
        Value::Null => None,
        Value::Object(object) => object.get("id").and_then(value_to_track_id),
        other => value_to_track_id(other),
    }
}

/// Snapshot state immediately after a successful mpv IPC handshake: mpv runs
/// idle with default volume and playback speed.
pub fn initial_snapshot() -> MpvSnapshot {
    MpvSnapshot {
        alive: true,
        idle: true,
        paused: false,
        position_seconds: 0.0,
        duration_seconds: 0.0,
        volume: 100.0,
        muted: false,
        speed: 1.0,
        fullscreen: false,
        tracks: Vec::new(),
        current_audio_id: None,
        current_subtitle_id: None,
        current_video_id: None,
        video_width: None,
        video_height: None,
        dropped_frames: None,
        cache_seconds: None,
        aspect_ratio: None,
        ended: false,
        last_error: None,
        stats: PlaybackStats::default(),
    }
}

fn selected_track_id(tracks: &[MediaTrack], kind: TrackKind) -> Option<String> {
    tracks
        .iter()
        .find(|track| track.kind == kind && track.selected)
        .map(|track| track.id.clone())
}

/// Apply one mpv property change (`property-change` event or observed value)
/// to a snapshot. `data` is `None` when mpv reports the property unavailable.
pub fn apply_property_change(snapshot: &mut MpvSnapshot, name: &str, data: Option<&Value>) {
    let value = data.filter(|value| !value.is_null());
    match name {
        "time-pos" => {
            snapshot.position_seconds = value
                .and_then(value_as_f64)
                .filter(|seconds| seconds.is_finite())
                .unwrap_or(0.0);
        }
        "duration" => {
            snapshot.duration_seconds = value
                .and_then(value_as_f64)
                .filter(|seconds| seconds.is_finite())
                .unwrap_or(0.0);
        }
        "pause" => {
            if let Some(paused) = value.and_then(Value::as_bool) {
                snapshot.paused = paused;
            }
        }
        "volume" => {
            if let Some(volume) = value.and_then(value_as_f64).filter(|v| v.is_finite()) {
                snapshot.volume = volume;
            }
        }
        "mute" => {
            if let Some(muted) = value.and_then(Value::as_bool) {
                snapshot.muted = muted;
            }
        }
        "speed" => {
            if let Some(speed) = value.and_then(value_as_f64).filter(|v| v.is_finite()) {
                snapshot.speed = speed;
            }
        }
        "fullscreen" => {
            if let Some(fullscreen) = value.and_then(Value::as_bool) {
                snapshot.fullscreen = fullscreen;
            }
        }
        "track-list" => match value {
            Some(list) if list.is_array() => {
                snapshot.tracks = parse_track_list(list);
                // Fallback for mpv builds where current-tracks/* is not
                // observable: the selected flag identifies the active tracks.
                snapshot.current_audio_id = selected_track_id(&snapshot.tracks, TrackKind::Audio);
                snapshot.current_subtitle_id =
                    selected_track_id(&snapshot.tracks, TrackKind::Subtitle);
                snapshot.current_video_id = selected_track_id(&snapshot.tracks, TrackKind::Video);
            }
            _ => {
                snapshot.tracks.clear();
                snapshot.current_audio_id = None;
                snapshot.current_subtitle_id = None;
                snapshot.current_video_id = None;
            }
        },
        "current-tracks/audio" => {
            snapshot.current_audio_id = parse_current_track(value.unwrap_or(&Value::Null));
        }
        "current-tracks/sub" => {
            snapshot.current_subtitle_id = parse_current_track(value.unwrap_or(&Value::Null));
        }
        "current-tracks/video" => {
            snapshot.current_video_id = parse_current_track(value.unwrap_or(&Value::Null));
        }
        "width" => {
            let width = value.and_then(value_as_u64);
            snapshot.video_width = width;
            snapshot.stats.video_width = width;
        }
        "height" => {
            let height = value.and_then(value_as_u64);
            snapshot.video_height = height;
            snapshot.stats.video_height = height;
        }
        "demuxer-cache-time" => {
            let seconds = value
                .and_then(value_as_f64)
                .filter(|seconds| seconds.is_finite());
            snapshot.cache_seconds = seconds;
            snapshot.stats.cache_seconds = seconds;
        }
        "frame-drop-count" => {
            let dropped = value.and_then(value_as_u64);
            snapshot.dropped_frames = dropped;
            snapshot.stats.dropped_frames = dropped;
        }
        "video-aspect-override" => {
            snapshot.aspect_ratio = value
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty() && !text.eq_ignore_ascii_case("no"))
                .map(str::to_string);
        }
        "eof-reached" => {
            if value.and_then(Value::as_bool) == Some(true) {
                snapshot.ended = true;
            }
        }
        "idle-active" => {
            if let Some(idle) = value.and_then(Value::as_bool) {
                snapshot.idle = idle;
            }
        }
        "video-format" => {
            snapshot.stats.video_codec = opt_nonempty_str(value);
        }
        "audio-codec-name" => {
            snapshot.stats.audio_codec = opt_nonempty_str(value);
        }
        "container-fps" => {
            snapshot.stats.container_fps = value
                .and_then(value_as_f64)
                .filter(|fps| fps.is_finite() && *fps > 0.0);
        }
        "estimated-vf-fps" => {
            snapshot.stats.estimated_fps = value
                .and_then(value_as_f64)
                .filter(|fps| fps.is_finite() && *fps > 0.0);
        }
        "display-sync-active" => {
            snapshot.stats.display_sync_active = value.and_then(Value::as_bool);
        }
        "audio-params" => match value.and_then(Value::as_object) {
            Some(params) => {
                snapshot.stats.audio_channels = opt_nonempty_str(params.get("channels"))
                    .or_else(|| opt_nonempty_str(params.get("hr-channels")));
                snapshot.stats.audio_sample_rate =
                    params.get("samplerate").and_then(value_as_u64).filter(|rate| *rate > 0);
            }
            None => {
                snapshot.stats.audio_channels = None;
                snapshot.stats.audio_sample_rate = None;
            }
        },
        "video-params" => {
            if let Some(params) = value.and_then(Value::as_object) {
                if let Some(width) = params.get("w").and_then(value_as_u64) {
                    snapshot.stats.video_width = Some(width);
                    snapshot.video_width.get_or_insert(width);
                }
                if let Some(height) = params.get("h").and_then(value_as_u64) {
                    snapshot.stats.video_height = Some(height);
                    snapshot.video_height.get_or_insert(height);
                }
            }
        }
        "file-size" => {
            snapshot.stats.file_size = value.and_then(value_as_u64);
        }
        "hwdec-current" => {
            snapshot.stats.hardware_decoding = value
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty() && !text.eq_ignore_ascii_case("no"))
                .map(str::to_string);
        }
        _ => {}
    }
}

/// Apply an mpv `end-file` event. Returns the error detail when `reason` is
/// `"error"` so the caller can broadcast [`crate::MpvEvent::Error`].
///
/// `redirect` does not end playback (mpv continues with the redirected entry);
/// every other reason marks the snapshot as ended.
pub fn apply_end_file(
    snapshot: &mut MpvSnapshot,
    reason: &str,
    file_error: Option<&str>,
) -> Option<String> {
    match reason {
        "redirect" => None,
        "error" => {
            let message = file_error
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .unwrap_or("mpv playback error")
                .to_string();
            snapshot.ended = true;
            snapshot.last_error = Some(message.clone());
            Some(message)
        }
        _ => {
            snapshot.ended = true;
            None
        }
    }
}

/// Reset per-file state when a new `loadfile` command succeeds. Global player
/// settings (volume, mute, speed, fullscreen, aspect override) are preserved.
pub fn reset_for_load(snapshot: &mut MpvSnapshot, start_seconds: Option<f64>) {
    let start = start_seconds
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .unwrap_or(0.0);
    snapshot.idle = false;
    snapshot.paused = false;
    snapshot.position_seconds = start;
    snapshot.duration_seconds = 0.0;
    snapshot.tracks.clear();
    snapshot.current_audio_id = None;
    snapshot.current_subtitle_id = None;
    snapshot.current_video_id = None;
    snapshot.video_width = None;
    snapshot.video_height = None;
    snapshot.dropped_frames = None;
    snapshot.cache_seconds = None;
    snapshot.ended = false;
    snapshot.last_error = None;
    snapshot.stats = PlaybackStats::default();
}

/// Apply an mpv `demuxer-cache-state` value (from `get_property`) to a
/// snapshot: `fw-bytes` → `demuxer_cache_bytes`, `cache-duration` →
/// `cache_seconds`.
pub fn apply_demuxer_cache_state(snapshot: &mut MpvSnapshot, data: &Value) {
    let Some(params) = data.as_object() else {
        if data.is_null() {
            snapshot.stats.demuxer_cache_bytes = None;
        }
        return;
    };
    if let Some(bytes) = params.get("fw-bytes").and_then(value_as_u64) {
        snapshot.stats.demuxer_cache_bytes = Some(bytes);
    }
    if let Some(seconds) = params
        .get("cache-duration")
        .and_then(value_as_f64)
        .filter(|seconds| seconds.is_finite())
    {
        snapshot.cache_seconds = Some(seconds);
        snapshot.stats.cache_seconds = Some(seconds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use laflix_core::models::TrackKind;
    use serde_json::json;

    fn sample_track_list() -> Value {
        json!([
            {
                "id": 1,
                "type": "video",
                "title": "Main Video",
                "lang": "en",
                "codec": "hevc",
                "selected": true,
                "external": false,
                "default": true
            },
            {
                "id": 2,
                "type": "audio",
                "title": "Japanese 5.1",
                "lang": "jpn",
                "codec": "eac3",
                "selected": false,
                "external": false,
                "default": false
            },
            {
                "id": 3,
                "type": "audio",
                "title": "",
                "lang": "eng",
                "codec": "aac",
                "selected": true,
                "external": false,
                "default": true
            },
            {
                "id": "4",
                "type": "sub",
                "title": "English SDH",
                "lang": "eng",
                "codec": "subrip",
                "selected": true,
                "external": true,
                "default": false
            },
            {
                "id": "auto",
                "type": "sub",
                "selected": false
            },
            {
                "id": 7,
                "type": "attachment",
                "title": "font"
            },
            {
                "type": "video"
            }
        ])
    }

    #[test]
    fn load_args_without_start_has_pause_no() {
        let opts = MpvLoadOptions::default();
        let args = build_load_args("https://example.com/movie.mkv", &opts);
        assert_eq!(
            args,
            vec![
                json!("loadfile"),
                json!("https://example.com/movie.mkv"),
                json!("replace"),
                json!(-1),
                json!("pause=no")
            ]
        );
    }

    #[test]
    fn load_args_include_start_only_when_positive_and_finite() {
        let url = "https://example.com/movie.mkv";
        let opts = MpvLoadOptions {
            start_seconds: Some(12.5),
            ..Default::default()
        };
        let args = build_load_args(url, &opts);
        assert_eq!(args[4], json!("start=12.5,pause=no"));
        assert_eq!(args[3], json!(-1));

        let opts = MpvLoadOptions {
            start_seconds: Some(90.0),
            ..Default::default()
        };
        assert_eq!(build_load_args(url, &opts)[4], json!("start=90,pause=no"));

        for bad in [Some(0.0), Some(-5.0), Some(f64::NAN), Some(f64::INFINITY), None] {
            let opts = MpvLoadOptions {
                start_seconds: bad,
                ..Default::default()
            };
            assert_eq!(build_load_args(url, &opts)[4], json!("pause=no"));
        }
    }

    #[test]
    fn http_headers_are_trimmed_and_injection_safe() {
        let headers = vec![
            ("Authorization".to_string(), "Bearer abc".to_string()),
            ("X-Trim".to_string(), "  value  ".to_string()),
            ("X-Injected".to_string(), "a\r\nX-Evil: 1".to_string()),
            ("Bad:Name".to_string(), "v".to_string()),
            ("   ".to_string(), "ignored".to_string()),
            ("X-Empty".to_string(), "   ".to_string()),
        ];
        let formatted = format_http_headers(&headers);
        assert_eq!(
            formatted,
            vec![
                "Authorization: Bearer abc",
                "X-Trim: value",
                "X-Injected: a  X-Evil: 1",
                "X-Empty:",
            ]
        );
        assert!(formatted.iter().all(|h| !h.contains('\r') && !h.contains('\n')));
    }

    #[test]
    fn track_list_parses_full_sample() {
        let tracks = parse_track_list(&sample_track_list());
        assert_eq!(tracks.len(), 5);
        assert_eq!(
            tracks[0],
            MediaTrack {
                id: "1".into(),
                kind: TrackKind::Video,
                title: Some("Main Video".into()),
                lang: Some("en".into()),
                codec: Some("hevc".into()),
                selected: true,
                external: false,
                default: true,
            }
        );
        assert_eq!(tracks[1].id, "2");
        assert_eq!(tracks[1].kind, TrackKind::Audio);
        assert!(!tracks[1].selected);
        assert_eq!(tracks[2].id, "3");
        assert_eq!(tracks[2].title, None, "empty title maps to None");
        assert!(tracks[2].selected);
        assert_eq!(tracks[3].id, "4");
        assert_eq!(tracks[3].kind, TrackKind::Subtitle);
        assert!(tracks[3].external);
        assert_eq!(tracks[4].id, "auto");
        assert_eq!(tracks[4].title, None);
        assert_eq!(tracks[4].lang, None);
        assert_eq!(tracks[4].codec, None);
    }

    #[test]
    fn track_list_handles_non_array_and_numeric_ids() {
        assert!(parse_track_list(&Value::Null).is_empty());
        assert!(parse_track_list(&json!({"id": 1})).is_empty());
        let tracks = parse_track_list(&json!([
            {"id": 2.0, "type": "audio"},
            {"id": 5, "type": "sub", "selected": true}
        ]));
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].id, "2");
        assert_eq!(tracks[1].id, "5");
        assert!(tracks[1].selected);
    }

    #[test]
    fn current_track_parses_objects_strings_and_null() {
        assert_eq!(parse_current_track(&json!({"id": 2, "type": "audio"})), Some("2".into()));
        assert_eq!(parse_current_track(&json!({"id": "3", "type": "audio"})), Some("3".into()));
        assert_eq!(parse_current_track(&json!({"id": "no", "type": "no"})), Some("no".into()));
        assert_eq!(parse_current_track(&json!("no")), Some("no".into()));
        assert_eq!(parse_current_track(&json!(4)), Some("4".into()));
        assert_eq!(parse_current_track(&Value::Null), None);
        assert_eq!(parse_current_track(&json!({"id": null})), None);
        assert_eq!(parse_current_track(&json!({})), None);
        assert_eq!(parse_current_track(&json!({"id": ""})), None);
    }

    #[test]
    fn initial_snapshot_matches_idle_mpv_defaults() {
        let snap = initial_snapshot();
        assert!(snap.alive);
        assert!(snap.idle);
        assert!(!snap.paused);
        assert_eq!(snap.volume, 100.0);
        assert!(!snap.muted);
        assert_eq!(snap.speed, 1.0);
        assert!(!snap.fullscreen);
        assert_eq!(snap.position_seconds, 0.0);
        assert_eq!(snap.duration_seconds, 0.0);
        assert!(snap.tracks.is_empty());
        assert_eq!(snap.current_audio_id, None);
        assert_eq!(snap.current_subtitle_id, None);
        assert_eq!(snap.current_video_id, None);
        assert_eq!(snap.video_width, None);
        assert_eq!(snap.video_height, None);
        assert_eq!(snap.dropped_frames, None);
        assert_eq!(snap.cache_seconds, None);
        assert_eq!(snap.aspect_ratio, None);
        assert!(!snap.ended);
        assert_eq!(snap.last_error, None);
        assert_eq!(snap.stats, PlaybackStats::default());
    }

    #[test]
    fn derived_default_snapshot_is_zeroed() {
        let snap = MpvSnapshot::default();
        assert!(!snap.alive);
        assert_eq!(snap.volume, 0.0);
        assert_eq!(snap.speed, 0.0);
        assert_eq!(snap.stats, PlaybackStats::default());
    }

    #[test]
    fn basic_playback_properties_update_snapshot() {
        let mut snap = initial_snapshot();
        apply_property_change(&mut snap, "time-pos", Some(&json!(42.5)));
        apply_property_change(&mut snap, "duration", Some(&json!(5400.0)));
        apply_property_change(&mut snap, "pause", Some(&json!(true)));
        apply_property_change(&mut snap, "volume", Some(&json!(65.0)));
        apply_property_change(&mut snap, "mute", Some(&json!(true)));
        apply_property_change(&mut snap, "speed", Some(&json!(1.25)));
        apply_property_change(&mut snap, "fullscreen", Some(&json!(true)));
        apply_property_change(&mut snap, "idle-active", Some(&json!(false)));
        apply_property_change(&mut snap, "video-aspect-override", Some(&json!("16:9")));

        assert_eq!(snap.position_seconds, 42.5);
        assert_eq!(snap.duration_seconds, 5400.0);
        assert!(snap.paused);
        assert_eq!(snap.volume, 65.0);
        assert!(snap.muted);
        assert_eq!(snap.speed, 1.25);
        assert!(snap.fullscreen);
        assert!(!snap.idle);
        assert_eq!(snap.aspect_ratio.as_deref(), Some("16:9"));

        // Null reports property unavailable; persistent toggles keep last value.
        apply_property_change(&mut snap, "pause", None);
        apply_property_change(&mut snap, "time-pos", Some(&Value::Null));
        apply_property_change(&mut snap, "video-aspect-override", Some(&json!("no")));
        assert!(snap.paused);
        assert_eq!(snap.position_seconds, 0.0);
        assert_eq!(snap.aspect_ratio, None);
    }

    #[test]
    fn track_list_updates_tracks_and_selected_ids() {
        let mut snap = initial_snapshot();
        apply_property_change(&mut snap, "track-list", Some(&sample_track_list()));
        assert_eq!(snap.tracks.len(), 5);
        assert_eq!(snap.current_video_id.as_deref(), Some("1"));
        assert_eq!(snap.current_audio_id.as_deref(), Some("3"));
        assert_eq!(snap.current_subtitle_id.as_deref(), Some("4"));

        // Explicit current-tracks properties override the fallback.
        apply_property_change(
            &mut snap,
            "current-tracks/audio",
            Some(&json!({"id": 2, "type": "audio"})),
        );
        assert_eq!(snap.current_audio_id.as_deref(), Some("2"));
        apply_property_change(&mut snap, "current-tracks/sub", None);
        assert_eq!(snap.current_subtitle_id, None);
        apply_property_change(
            &mut snap,
            "current-tracks/video",
            Some(&json!({"id": "no"})),
        );
        assert_eq!(snap.current_video_id.as_deref(), Some("no"));

        // Unloading the file clears everything track related.
        apply_property_change(&mut snap, "track-list", Some(&Value::Null));
        assert!(snap.tracks.is_empty());
        assert_eq!(snap.current_audio_id, None);
        assert_eq!(snap.current_subtitle_id, None);
        assert_eq!(snap.current_video_id, None);
    }

    #[test]
    fn video_and_stats_properties_update_snapshot() {
        let mut snap = initial_snapshot();
        apply_property_change(&mut snap, "width", Some(&json!(1920)));
        apply_property_change(&mut snap, "height", Some(&json!(1080)));
        apply_property_change(&mut snap, "demuxer-cache-time", Some(&json!(8.5)));
        apply_property_change(&mut snap, "frame-drop-count", Some(&json!(3)));
        apply_property_change(&mut snap, "video-format", Some(&json!("hevc")));
        apply_property_change(&mut snap, "audio-codec-name", Some(&json!("eac3")));
        apply_property_change(&mut snap, "container-fps", Some(&json!(23.976)));
        apply_property_change(&mut snap, "estimated-vf-fps", Some(&json!(24.0)));
        apply_property_change(&mut snap, "display-sync-active", Some(&json!(true)));
        apply_property_change(
            &mut snap,
            "audio-params",
            Some(&json!({"format": "floatp", "samplerate": 48000, "channels": "stereo", "channel-count": 2})),
        );
        apply_property_change(
            &mut snap,
            "video-params",
            Some(&json!({"w": 1920, "h": 1080, "pixelformat": "yuv420p10"})),
        );
        apply_property_change(&mut snap, "file-size", Some(&json!(1_234_567_890u64)));
        apply_property_change(&mut snap, "hwdec-current", Some(&json!("d3d11va")));

        assert_eq!(snap.video_width, Some(1920));
        assert_eq!(snap.video_height, Some(1080));
        assert_eq!(snap.cache_seconds, Some(8.5));
        assert_eq!(snap.dropped_frames, Some(3));
        assert_eq!(snap.stats.video_codec.as_deref(), Some("hevc"));
        assert_eq!(snap.stats.audio_codec.as_deref(), Some("eac3"));
        assert_eq!(snap.stats.video_width, Some(1920));
        assert_eq!(snap.stats.video_height, Some(1080));
        assert_eq!(snap.stats.container_fps, Some(23.976));
        assert_eq!(snap.stats.estimated_fps, Some(24.0));
        assert_eq!(snap.stats.display_sync_active, Some(true));
        assert_eq!(snap.stats.cache_seconds, Some(8.5));
        assert_eq!(snap.stats.dropped_frames, Some(3));
        assert_eq!(snap.stats.audio_channels.as_deref(), Some("stereo"));
        assert_eq!(snap.stats.audio_sample_rate, Some(48000));
        assert_eq!(snap.stats.file_size, Some(1_234_567_890));
        assert_eq!(snap.stats.hardware_decoding.as_deref(), Some("d3d11va"));

        // Unavailability clears optional fields; "no" means software decoding.
        apply_property_change(&mut snap, "width", None);
        apply_property_change(&mut snap, "demuxer-cache-time", Some(&Value::Null));
        apply_property_change(&mut snap, "frame-drop-count", None);
        apply_property_change(&mut snap, "video-format", Some(&Value::Null));
        apply_property_change(&mut snap, "audio-params", Some(&Value::Null));
        apply_property_change(&mut snap, "hwdec-current", Some(&json!("no")));
        assert_eq!(snap.video_width, None);
        assert_eq!(snap.stats.video_width, None);
        assert_eq!(snap.cache_seconds, None);
        assert_eq!(snap.stats.cache_seconds, None);
        assert_eq!(snap.dropped_frames, None);
        assert_eq!(snap.stats.video_codec, None);
        assert_eq!(snap.stats.audio_channels, None);
        assert_eq!(snap.stats.audio_sample_rate, None);
        assert_eq!(snap.stats.hardware_decoding, None);
    }

    #[test]
    fn eof_and_end_file_transitions() {
        let mut snap = initial_snapshot();
        apply_property_change(&mut snap, "eof-reached", Some(&json!(true)));
        assert!(snap.ended);
        apply_property_change(&mut snap, "eof-reached", Some(&json!(false)));
        assert!(snap.ended, "ended stays until a new load or file-loaded reset");

        let mut snap = initial_snapshot();
        assert_eq!(apply_end_file(&mut snap, "redirect", None), None);
        assert!(!snap.ended);
        assert_eq!(apply_end_file(&mut snap, "eof", None), None);
        assert!(snap.ended);
        assert_eq!(snap.last_error, None);

        let mut snap = initial_snapshot();
        let err = apply_end_file(&mut snap, "error", Some("Failed to open https://x"));
        assert_eq!(err.as_deref(), Some("Failed to open https://x"));
        assert!(snap.ended);
        assert_eq!(snap.last_error.as_deref(), Some("Failed to open https://x"));

        let mut snap = initial_snapshot();
        let err = apply_end_file(&mut snap, "error", None);
        assert_eq!(err.as_deref(), Some("mpv playback error"));
        assert_eq!(snap.last_error.as_deref(), Some("mpv playback error"));

        let mut snap = initial_snapshot();
        assert_eq!(apply_end_file(&mut snap, "stop", None), None);
        assert!(snap.ended);
        assert_eq!(snap.last_error, None);
    }

    #[test]
    fn reset_for_load_clears_per_file_state_and_keeps_global_settings() {
        let mut snap = initial_snapshot();
        apply_property_change(&mut snap, "volume", Some(&json!(55.0)));
        apply_property_change(&mut snap, "mute", Some(&json!(true)));
        apply_property_change(&mut snap, "speed", Some(&json!(1.5)));
        apply_property_change(&mut snap, "fullscreen", Some(&json!(true)));
        apply_property_change(&mut snap, "video-aspect-override", Some(&json!("4:3")));
        apply_property_change(&mut snap, "track-list", Some(&sample_track_list()));
        apply_property_change(&mut snap, "width", Some(&json!(1280)));
        apply_property_change(&mut snap, "height", Some(&json!(720)));
        apply_property_change(&mut snap, "video-format", Some(&json!("h264")));
        apply_property_change(&mut snap, "pause", Some(&json!(true)));
        apply_end_file(&mut snap, "error", Some("boom"));

        reset_for_load(&mut snap, Some(30.5));
        assert!(snap.alive);
        assert!(!snap.idle);
        assert!(!snap.paused);
        assert_eq!(snap.position_seconds, 30.5);
        assert_eq!(snap.duration_seconds, 0.0);
        assert!(snap.tracks.is_empty());
        assert_eq!(snap.current_audio_id, None);
        assert_eq!(snap.current_subtitle_id, None);
        assert_eq!(snap.current_video_id, None);
        assert_eq!(snap.video_width, None);
        assert_eq!(snap.video_height, None);
        assert_eq!(snap.dropped_frames, None);
        assert_eq!(snap.cache_seconds, None);
        assert!(!snap.ended);
        assert_eq!(snap.last_error, None);
        assert_eq!(snap.stats, PlaybackStats::default());
        // Global settings survive.
        assert_eq!(snap.volume, 55.0);
        assert!(snap.muted);
        assert_eq!(snap.speed, 1.5);
        assert!(snap.fullscreen);
        assert_eq!(snap.aspect_ratio.as_deref(), Some("4:3"));

        reset_for_load(&mut snap, Some(-2.0));
        assert_eq!(snap.position_seconds, 0.0);
        reset_for_load(&mut snap, Some(f64::NAN));
        assert_eq!(snap.position_seconds, 0.0);
        reset_for_load(&mut snap, None);
        assert_eq!(snap.position_seconds, 0.0);
    }

    #[test]
    fn demuxer_cache_state_updates_cache_fields() {
        let mut snap = initial_snapshot();
        apply_demuxer_cache_state(
            &mut snap,
            &json!({
                "fw-bytes": 5242880,
                "cache-duration": 12.25,
                "raw-input-rate": 900000,
                "debug": "bytes"
            }),
        );
        assert_eq!(snap.stats.demuxer_cache_bytes, Some(5_242_880));
        assert_eq!(snap.stats.cache_seconds, Some(12.25));
        assert_eq!(snap.cache_seconds, Some(12.25));

        // Missing fields leave existing values untouched.
        apply_demuxer_cache_state(&mut snap, &json!({"fw-bytes": 1024}));
        assert_eq!(snap.stats.demuxer_cache_bytes, Some(1024));
        assert_eq!(snap.stats.cache_seconds, Some(12.25));

        apply_demuxer_cache_state(&mut snap, &Value::Null);
        assert_eq!(snap.stats.demuxer_cache_bytes, None);
    }
}
