//! Media file classification, selection, and Content-Type mapping.

use laflix_core::models::{TorrentFileInfo, TorrentState};
use laflix_core::{LaflixError, Result};

/// Video container extensions recognized for automatic file selection.
pub(crate) const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "m4v", "ts", "m2ts", "flv", "wmv", "mpg", "mpeg", "ogv",
    "3gp",
];

/// Extract the lowercase extension from a torrent file name (POSIX or Windows path).
pub(crate) fn file_extension_lower(name: &str) -> Option<String> {
    let leaf = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let (_, ext) = leaf.rsplit_once('.')?;
    if ext.is_empty() {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

/// Whether the file name ends in a recognized video container extension.
pub(crate) fn is_video_file_name(name: &str) -> bool {
    file_extension_lower(name)
        .map(|ext| VIDEO_EXTENSIONS.contains(&ext.as_str()))
        .unwrap_or(false)
}

/// Content-Type served by the bridge for a file name. Defaults to
/// `application/octet-stream` for unknown extensions.
pub(crate) fn content_type_for_name(name: &str) -> &'static str {
    match file_extension_lower(name).as_deref() {
        Some("mp4") | Some("m4v") => "video/mp4",
        Some("mkv") => "video/x-matroska",
        Some("webm") => "video/webm",
        Some("avi") => "video/x-msvideo",
        Some("mov") => "video/quicktime",
        Some("ts") | Some("m2ts") => "video/mp2t",
        Some("flv") => "video/x-flv",
        Some("wmv") => "video/x-ms-wmv",
        Some("mpg") | Some("mpeg") => "video/mpeg",
        Some("ogv") => "video/ogg",
        Some("3gp") => "video/3gpp",
        _ => "application/octet-stream",
    }
}

/// Choose the file to stream.
///
/// An explicit `file_index` is honored when in range. Otherwise the largest
/// video file wins; ties go to the earliest index. With no video file this
/// returns `Unsupported`.
pub(crate) fn select_file_index(files: &[TorrentFileInfo], explicit: Option<usize>) -> Result<usize> {
    if let Some(idx) = explicit {
        if idx >= files.len() {
            return Err(LaflixError::InvalidInput(format!(
                "file_index {idx} is out of range; torrent has {} file(s)",
                files.len()
            )));
        }
        return Ok(idx);
    }

    let mut best: Option<&TorrentFileInfo> = None;
    for file in files {
        if !file.is_media {
            continue;
        }
        if best.map(|b| file.length > b.length).unwrap_or(true) {
            best = Some(file);
        }
    }

    match best {
        Some(file) => Ok(file.index),
        None => Err(LaflixError::Unsupported(format!(
            "torrent contains no video file (supported extensions: {})",
            VIDEO_EXTENSIONS.join(", ")
        ))),
    }
}

/// Derived view of a torrent's state used by status reporting. Kept pure so
/// state transitions can be unit tested without a live session.
pub(crate) fn derive_state(
    stats_state: &librqbit::TorrentStatsState,
    complete: bool,
) -> TorrentState {
    match stats_state {
        librqbit::TorrentStatsState::Error => TorrentState::Error,
        _ if complete => TorrentState::Completed,
        librqbit::TorrentStatsState::Paused => TorrentState::Stopped,
        librqbit::TorrentStatsState::Initializing { paused: true } => TorrentState::Stopped,
        librqbit::TorrentStatsState::Initializing { paused: false }
        | librqbit::TorrentStatsState::Live => TorrentState::Downloading,
    }
}

/// Progress in `0.0..=1.0` for the selected file.
pub(crate) fn progress_fraction(downloaded: u64, total: u64) -> f32 {
    if total == 0 {
        return 1.0;
    }
    (downloaded.min(total) as f64 / total as f64).clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(index: usize, name: &str, length: u64) -> TorrentFileInfo {
        TorrentFileInfo {
            index,
            name: name.to_string(),
            length,
            is_media: is_video_file_name(name),
            selected: false,
        }
    }

    #[test]
    fn classifies_all_video_extensions_case_insensitively() {
        for ext in VIDEO_EXTENSIONS {
            let name = format!("Movie.{ext}");
            assert!(is_video_file_name(&name), "{name} should be video");
            let upper = format!("Movie.{}", ext.to_ascii_uppercase());
            assert!(is_video_file_name(&upper), "{upper} should be video");
        }
        assert!(is_video_file_name("dir/sub/Movie.MP4"));
        assert!(is_video_file_name("dir\\sub\\Movie.mkv"));
        assert!(is_video_file_name(".ts"));
    }

    #[test]
    fn rejects_non_video_names() {
        for name in [
            "readme.txt",
            "movie.srt",
            "cover.jpg",
            "noextension",
            "movie.",
            "movie.mp4.part",
        ] {
            assert!(!is_video_file_name(name), "{name} should not be video");
        }
    }

    #[test]
    fn content_types_cover_common_video_formats() {
        assert_eq!(content_type_for_name("a.mp4"), "video/mp4");
        assert_eq!(content_type_for_name("a.M4V"), "video/mp4");
        assert_eq!(content_type_for_name("a.mkv"), "video/x-matroska");
        assert_eq!(content_type_for_name("a.webm"), "video/webm");
        assert_eq!(content_type_for_name("a.avi"), "video/x-msvideo");
        assert_eq!(content_type_for_name("a.mov"), "video/quicktime");
        assert_eq!(content_type_for_name("a.ts"), "video/mp2t");
        assert_eq!(content_type_for_name("a.m2ts"), "video/mp2t");
        assert_eq!(content_type_for_name("a.flv"), "video/x-flv");
        assert_eq!(content_type_for_name("a.wmv"), "video/x-ms-wmv");
        assert_eq!(content_type_for_name("a.mpg"), "video/mpeg");
        assert_eq!(content_type_for_name("a.mpeg"), "video/mpeg");
        assert_eq!(content_type_for_name("a.ogv"), "video/ogg");
        assert_eq!(content_type_for_name("a.3gp"), "video/3gpp");
        assert_eq!(content_type_for_name("a.txt"), "application/octet-stream");
        assert_eq!(content_type_for_name("noext"), "application/octet-stream");
    }

    #[test]
    fn selects_largest_video_file() {
        let files = vec![
            file(0, "readme.nfo", 9_000),
            file(1, "sample.mp4", 10_000),
            file(2, "feature.mkv", 50_000),
            file(3, "feature.srt", 2_000),
        ];
        assert_eq!(select_file_index(&files, None).unwrap(), 2);
    }

    #[test]
    fn tie_breaks_to_earliest_video() {
        let files = vec![file(0, "a.mp4", 5_000), file(1, "b.mkv", 5_000)];
        assert_eq!(select_file_index(&files, None).unwrap(), 0);
    }

    #[test]
    fn explicit_index_overrides_media_preference() {
        let files = vec![
            file(0, "readme.txt", 1),
            file(1, "feature.mkv", 50_000),
        ];
        assert_eq!(select_file_index(&files, Some(0)).unwrap(), 0);
        let err = select_file_index(&files, Some(2)).unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));
    }

    #[test]
    fn fails_when_no_video_file_exists() {
        let files = vec![file(0, "readme.txt", 100), file(1, "subs.srt", 50)];
        let err = select_file_index(&files, None).unwrap_err();
        assert!(matches!(err, LaflixError::Unsupported(_)));
        let err = select_file_index(&[], None).unwrap_err();
        assert!(matches!(err, LaflixError::Unsupported(_)));
    }

    #[test]
    fn progress_and_state_derivation() {
        use librqbit::TorrentStatsState as S;
        assert_eq!(progress_fraction(0, 100), 0.0);
        assert_eq!(progress_fraction(50, 100), 0.5);
        assert_eq!(progress_fraction(150, 100), 1.0);
        assert_eq!(progress_fraction(0, 0), 1.0);

        assert_eq!(derive_state(&S::Live, false), TorrentState::Downloading);
        assert_eq!(derive_state(&S::Live, true), TorrentState::Completed);
        assert_eq!(
            derive_state(&S::Initializing { paused: false }, false),
            TorrentState::Downloading
        );
        assert_eq!(
            derive_state(&S::Initializing { paused: true }, false),
            TorrentState::Stopped
        );
        assert_eq!(derive_state(&S::Paused, false), TorrentState::Stopped);
        assert_eq!(derive_state(&S::Paused, true), TorrentState::Completed);
        assert_eq!(derive_state(&S::Error, false), TorrentState::Error);
        assert_eq!(derive_state(&S::Error, true), TorrentState::Error);
    }
}
