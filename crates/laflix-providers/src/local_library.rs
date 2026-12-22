//! Local folder provider: scans configured roots for media files whose
//! filename matches the requested title, year and episode.
//!
//! Scanning runs on a blocking worker (`tokio::task::spawn_blocking`) and is
//! bounded: recursion depth 6, at most 20 000 files inspected across all roots,
//! symlinks skipped, unreadable entries skipped, and at most 50 matches
//! returned sorted by filename.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use async_trait::async_trait;
use laflix_core::{
    LaflixError, LocalLibraryProviderConfig, MediaType, PlaybackCompatibility, ProviderKind,
    ProviderRecord, Result, SourceAvailability, SourceType, StreamBehaviorHints, StreamCandidate,
};
use regex::Regex;

use crate::fnv::short_hash;
use crate::normalize::{format_size, parse_resolution, parse_video_codec};
use crate::request::{ProviderRequest, StreamProvider};

/// `StreamProvider::kind()` value for local library providers.
pub const LOCAL_LIBRARY_KIND: &str = "local_library";

/// Maximum directory nesting explored below each root.
pub const MAX_SCAN_DEPTH: usize = 6;
/// Maximum filesystem entries (files) inspected across all roots per request.
pub const MAX_SCAN_FILES: usize = 20_000;
/// Maximum candidates returned for one request.
pub const MAX_LOCAL_RESULTS: usize = 50;

/// Lowercase media extensions accepted by the local library (with leading dot).
pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "m4v", "ts", "m2ts", "flv", "wmv", "mpg", "mpeg", "ogv",
    "3gp",
];

const TITLE_STOPWORDS: &[&str] = &[
    "the", "a", "an", "of", "and", "or", "to", "in", "on", "for", "with", "at", "by", "from",
];

/// Provider for `ProviderKind::LocalLibrary` records. Construct with
/// [`LocalLibraryProvider::new`], which validates the record's config.
#[derive(Debug, Clone)]
pub struct LocalLibraryProvider {
    record_id: String,
    record_name: String,
    roots: Vec<PathBuf>,
    recursive: bool,
}

impl LocalLibraryProvider {
    /// Parse and validate a `LocalLibrary` [`ProviderRecord`]. The root list
    /// must contain at least one non-empty path; roots are not required to
    /// exist yet (missing roots are skipped with a warning during resolve).
    pub fn new(record: &ProviderRecord) -> Result<Self> {
        if record.kind != ProviderKind::LocalLibrary {
            return Err(LaflixError::InvalidInput(format!(
                "provider '{}' is not a local library provider",
                record.id
            )));
        }
        let config: LocalLibraryProviderConfig = serde_json::from_value(record.config.clone())
            .map_err(|err| {
                LaflixError::InvalidInput(format!("invalid local library provider config: {err}"))
            })?;

        let mut roots: Vec<PathBuf> = Vec::new();
        for (index, raw) in config.roots.iter().enumerate() {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(LaflixError::InvalidInput(format!(
                    "local library root {index} is empty"
                )));
            }
            let path = PathBuf::from(trimmed);
            if !roots.contains(&path) {
                roots.push(path);
            }
        }
        if roots.is_empty() {
            return Err(LaflixError::InvalidInput(
                "local library provider requires at least one root directory".to_string(),
            ));
        }

        Ok(Self {
            record_id: record.id.clone(),
            record_name: record.name.clone(),
            roots,
            recursive: config.recursive,
        })
    }
}

#[async_trait]
impl StreamProvider for LocalLibraryProvider {
    fn id(&self) -> &str {
        &self.record_id
    }

    fn name(&self) -> &str {
        &self.record_name
    }

    fn kind(&self) -> &str {
        LOCAL_LIBRARY_KIND
    }

    async fn resolve(&self, req: &ProviderRequest) -> Result<Vec<StreamCandidate>> {
        let ctx = ScanContext {
            record_id: self.record_id.clone(),
            record_name: self.record_name.clone(),
            roots: self.roots.clone(),
            recursive: self.recursive,
            request: req.clone(),
        };
        tokio::task::spawn_blocking(move || ctx.scan())
            .await
            .map_err(|err| LaflixError::Other(format!("local library scan task failed: {err}")))
    }
}

struct ScanContext {
    record_id: String,
    record_name: String,
    roots: Vec<PathBuf>,
    recursive: bool,
    request: ProviderRequest,
}

struct FoundFile {
    path: PathBuf,
    filename: String,
    size: u64,
}

struct FileBudget {
    seen: usize,
    limit: usize,
}

impl FileBudget {
    fn new(limit: usize) -> Self {
        Self { seen: 0, limit }
    }

    fn exhausted(&self) -> bool {
        self.seen >= self.limit
    }

    /// Count one inspected regular file; false once the limit is reached.
    fn take(&mut self) -> bool {
        if self.exhausted() {
            false
        } else {
            self.seen += 1;
            true
        }
    }
}

impl ScanContext {
    fn scan(self) -> Vec<StreamCandidate> {
        let mut budget = FileBudget::new(MAX_SCAN_FILES);
        let mut found: Vec<FoundFile> = Vec::new();
        for root in &self.roots {
            if budget.exhausted() {
                break;
            }
            self.scan_root(root, &mut budget, &mut found);
        }

        found.sort_by(|a, b| {
            a.filename
                .to_lowercase()
                .cmp(&b.filename.to_lowercase())
                .then_with(|| a.filename.cmp(&b.filename))
                .then_with(|| a.path.cmp(&b.path))
        });
        found.truncate(MAX_LOCAL_RESULTS);

        found
            .into_iter()
            .map(|file| build_local_candidate(&self.record_id, &self.record_name, file))
            .collect()
    }

    fn scan_root(&self, root: &Path, budget: &mut FileBudget, out: &mut Vec<FoundFile>) {
        let metadata = match std::fs::metadata(root) {
            Ok(metadata) => metadata,
            Err(err) => {
                tracing::warn!(
                    provider = %self.record_id,
                    root = %root.display(),
                    error = %err,
                    "skipping unreadable local library root"
                );
                return;
            }
        };
        if !metadata.is_dir() {
            tracing::warn!(
                provider = %self.record_id,
                root = %root.display(),
                "skipping local library root: not a directory"
            );
            return;
        }

        // Iterative DFS: (directory, depth relative to root).
        let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
        while let Some((dir, depth)) = stack.pop() {
            if budget.exhausted() {
                break;
            }
            let read_dir = match std::fs::read_dir(&dir) {
                Ok(read_dir) => read_dir,
                Err(err) => {
                    tracing::debug!(
                        provider = %self.record_id,
                        dir = %dir.display(),
                        error = %err,
                        "skipping unreadable local library directory"
                    );
                    continue;
                }
            };

            let mut files: Vec<PathBuf> = Vec::new();
            let mut subdirs: Vec<PathBuf> = Vec::new();
            for entry in read_dir {
                if budget.exhausted() {
                    break;
                }
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(err) => {
                        tracing::debug!(
                            provider = %self.record_id,
                            dir = %dir.display(),
                            error = %err,
                            "skipping unreadable directory entry"
                        );
                        continue;
                    }
                };
                // `DirEntry::file_type` does not follow symlinks; skipping
                // every symlink (files and directories) prevents loops.
                let file_type = match entry.file_type() {
                    Ok(file_type) => file_type,
                    Err(err) => {
                        tracing::debug!(
                            provider = %self.record_id,
                            path = %entry.path().display(),
                            error = %err,
                            "skipping entry with unreadable file type"
                        );
                        continue;
                    }
                };
                if file_type.is_symlink() {
                    continue;
                }
                if file_type.is_dir() {
                    if self.recursive && depth < MAX_SCAN_DEPTH {
                        subdirs.push(entry.path());
                    }
                } else if file_type.is_file() {
                    if !budget.take() {
                        break;
                    }
                    let path = entry.path();
                    if is_media_file(&path) {
                        files.push(path);
                    }
                }
            }

            // Stable, deterministic traversal order.
            files.sort();
            for path in files {
                if let Some(found) = match_file(&path, &self.request) {
                    out.push(found);
                }
            }
            subdirs.sort();
            for subdir in subdirs.into_iter().rev() {
                stack.push((subdir, depth + 1));
            }
        }
    }
}

fn is_media_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            let lower = ext.to_ascii_lowercase();
            MEDIA_EXTENSIONS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

fn match_file(path: &Path, req: &ProviderRequest) -> Option<FoundFile> {
    let filename = path.file_name()?.to_string_lossy().into_owned();
    if filename.is_empty() {
        return None;
    }
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| filename.clone());
    if !filename_matches(&stem, req) {
        return None;
    }
    // Metadata failure means the entry vanished or is unreadable; skip it.
    let metadata = std::fs::metadata(path).ok()?;
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    Some(FoundFile {
        path: absolute,
        filename,
        size: metadata.len(),
    })
}

fn build_local_candidate(
    record_id: &str,
    record_name: &str,
    file: FoundFile,
) -> StreamCandidate {
    let url = file.path.to_string_lossy().into_owned();
    let resolution = parse_resolution(&file.filename);
    let (quality, resolution) = match resolution {
        Some(label) => (
            Some(label.quality.to_string()),
            Some(label.resolution.to_string()),
        ),
        None => (None, None),
    };
    StreamCandidate {
        id: format!("{}:{}", record_id, short_hash(&url)),
        provider_id: record_id.to_string(),
        provider_name: record_name.to_string(),
        addon_id: None,
        title: file.filename.clone(),
        description: None,
        source_type: SourceType::Local,
        url: Some(url),
        info_hash: None,
        quality,
        resolution,
        video_codec: parse_video_codec(&file.filename),
        audio_codec: None,
        language: None,
        size_bytes: Some(file.size),
        size_text: Some(format_size(file.size)),
        seeders: None,
        subtitles: Vec::new(),
        availability: SourceAvailability::Available,
        compatibility: PlaybackCompatibility::Unknown,
        compatibility_note: None,
        score: 0.0,
        behavior_hints: StreamBehaviorHints {
            filename: Some(file.filename),
            ..Default::default()
        },
    }
}

// ---------------------------------------------------------------------------
// Filename matching
// ---------------------------------------------------------------------------

fn tokenize_lower(lower: &str) -> Vec<String> {
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

fn title_tokens(title: &str) -> Vec<String> {
    let lower = title.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    for token in lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
    {
        if token.chars().count() < 2 {
            continue;
        }
        if TITLE_STOPWORDS.contains(&token) {
            continue;
        }
        if !out.iter().any(|existing| existing == token) {
            out.push(token.to_string());
        }
    }
    out
}

fn compact_alnum(lower: &str) -> String {
    lower.chars().filter(|c| c.is_alphanumeric()).collect()
}

fn is_episodic_media_type(media_type: &str) -> bool {
    MediaType::parse(media_type).is_episodic()
}

/// Four-digit years 1900–2099 that appear as standalone numeric tokens.
/// Resolution-like tokens ("1920x1080", "1080p") are not pure 4-digit tokens
/// and therefore never count as years.
fn extract_years(tokens: &[String]) -> Vec<u32> {
    tokens
        .iter()
        .filter_map(|token| {
            if token.len() != 4 || !token.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let year: u32 = token.parse().ok()?;
            (1900..=2099).contains(&year).then_some(year)
        })
        .collect()
}

fn requested_year(year: Option<&str>) -> Option<u32> {
    let raw = year?.trim();
    if raw.is_empty() {
        return None;
    }
    let tokens = tokenize_lower(&raw.to_lowercase());
    extract_years(&tokens).into_iter().next()
}

fn year_matches(stem_tokens: &[String], year: Option<&str>) -> bool {
    let Some(wanted) = requested_year(year) else {
        return true;
    };
    let found = extract_years(stem_tokens);
    found.is_empty() || found.contains(&wanted)
}

static SXXEXX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[^a-z0-9])s(\d{1,2})e(\d{1,3})").expect("static SxxExx regex is valid")
});
static X_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[^a-z0-9])(\d{1,2})x(\d{1,3})").expect("static NxNN regex is valid")
});
static SEASON_WORD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bseason[\s._-]*0*(\d{1,3})\b").expect("static season word regex is valid")
});
static EPISODE_WORD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bepisode[\s._-]*0*(\d{1,3})\b").expect("static episode word regex is valid")
});

fn trailing_boundary_ok(text: &str, end: usize) -> bool {
    text.get(end..)
        .and_then(|rest| rest.chars().next())
        .map(|c| !c.is_alphanumeric())
        .unwrap_or(true)
}

fn parse_num(text: &str) -> Option<u32> {
    text.parse::<u32>().ok()
}

/// True when the lowercased filename stem carries an episode marker of any
/// supported shape (`S01E02`, `1x02`, `Season 1 Episode 2`). Used to reject
/// episode files for series-like requests that do not specify an episode.
fn has_episode_marker(stem_lower: &str) -> bool {
    if SXXEXX_RE.is_match(stem_lower) {
        return true;
    }
    let has_nxnn = X_RE.captures_iter(stem_lower).any(|caps| {
        caps.get(0)
            .map(|m| trailing_boundary_ok(stem_lower, m.end()))
            .unwrap_or(false)
    });
    if has_nxnn {
        return true;
    }
    SEASON_WORD_RE.is_match(stem_lower) && EPISODE_WORD_RE.is_match(stem_lower)
}

/// True when the lowercased filename stem encodes exactly `season`/`episode`
/// as `s01e02`/`S1E2`, `1x02`/`01x2` or `Season 1 ... Episode 2`.
fn episodes_match(stem_lower: &str, season: u32, episode: u32) -> bool {
    for caps in SXXEXX_RE.captures_iter(stem_lower) {
        let s = caps.get(1).and_then(|m| parse_num(m.as_str()));
        let e = caps.get(2).and_then(|m| parse_num(m.as_str()));
        if s == Some(season) && e == Some(episode) {
            return true;
        }
    }
    for caps in X_RE.captures_iter(stem_lower) {
        let Some(whole) = caps.get(0) else { continue };
        if !trailing_boundary_ok(stem_lower, whole.end()) {
            continue;
        }
        let s = caps.get(1).and_then(|m| parse_num(m.as_str()));
        let e = caps.get(2).and_then(|m| parse_num(m.as_str()));
        if s == Some(season) && e == Some(episode) {
            return true;
        }
    }
    let season_word = SEASON_WORD_RE
        .captures_iter(stem_lower)
        .filter_map(|caps| caps.get(1).and_then(|m| parse_num(m.as_str())))
        .any(|value| value == season);
    let episode_word = EPISODE_WORD_RE
        .captures_iter(stem_lower)
        .filter_map(|caps| caps.get(1).and_then(|m| parse_num(m.as_str())))
        .any(|value| value == episode);
    season_word && episode_word
}

/// Decide whether a media filename stem matches the request.
fn filename_matches(stem: &str, req: &ProviderRequest) -> bool {
    let stem_lower = stem.to_lowercase();
    let stem_tokens = tokenize_lower(&stem_lower);
    let stem_compact = compact_alnum(&stem_lower);

    let wanted_tokens = title_tokens(&req.title);
    let title_compact = compact_alnum(&req.title.to_lowercase());
    let title_compact_len = title_compact.chars().count();

    let title_matched = if wanted_tokens.is_empty() {
        // Degenerate titles ("A", "The", punctuation only). Require at least
        // two compact characters so an empty or one-letter title cannot match
        // every file in the library.
        title_compact_len >= 2 && stem_compact.contains(&title_compact)
    } else {
        let all_tokens_present = wanted_tokens
            .iter()
            .all(|wanted| stem_tokens.iter().any(|token| token == wanted));
        // Substring fallback handles "Spider-Man" vs "SpiderMan" and similar
        // punctuation/spacing differences. Guarded by compact length so short
        // titles like "It" or "Up" only match as whole tokens.
        all_tokens_present
            || (title_compact_len >= 4 && !title_compact.is_empty() && stem_compact.contains(&title_compact))
    };
    if !title_matched {
        return false;
    }

    if !year_matches(&stem_tokens, req.year.as_deref()) {
        return false;
    }

    match (req.season, req.episode) {
        (Some(season), Some(episode)) => episodes_match(&stem_lower, season, episode),
        _ => {
            if is_episodic_media_type(&req.media_type) {
                !has_episode_marker(&stem_lower)
            } else {
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use chrono::Utc;
    use laflix_core::{ProviderKind, ProviderRecord};
    use serde_json::json;

    use super::*;

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempTree {
        root: PathBuf,
    }

    impl TempTree {
        fn new(tag: &str) -> Self {
            let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
            let mut root = std::env::temp_dir();
            root.push(format!(
                "laflix-providers-local-{tag}-{}-{n}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("create temp tree");
            Self { root }
        }

        fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
            let path = self.root.join(relative);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("create parent dir");
            }
            std::fs::write(&path, bytes).expect("write file");
            path
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn record_with_roots(id: &str, roots: &[&Path], recursive: bool) -> ProviderRecord {
        ProviderRecord {
            id: id.to_string(),
            kind: ProviderKind::LocalLibrary,
            name: "My Local Library".to_string(),
            config: json!({
                "roots": roots.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
                "recursive": recursive,
            }),
            enabled: true,
            priority: 0,
            created_at: Utc::now(),
        }
    }

    fn request(media_type: &str, title: &str) -> ProviderRequest {
        ProviderRequest {
            media_type: media_type.to_string(),
            media_id: "tt0000000".to_string(),
            title: title.to_string(),
            year: None,
            season: None,
            episode: None,
            imdb_id: None,
        }
    }

    #[test]
    fn new_validates_kind_config_and_roots() {
        let mut wrong = record_with_roots("p", &[Path::new("C:/tmp")], true);
        wrong.kind = ProviderKind::DirectUrl;
        assert!(matches!(
            LocalLibraryProvider::new(&wrong),
            Err(LaflixError::InvalidInput(_))
        ));

        let mut malformed = record_with_roots("p", &[Path::new("C:/tmp")], true);
        malformed.config = json!({ "roots": "not-an-array" });
        assert!(matches!(
            LocalLibraryProvider::new(&malformed),
            Err(LaflixError::InvalidInput(_))
        ));

        let empty_roots = record_with_roots("p", &[], true);
        let err = LocalLibraryProvider::new(&empty_roots).unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));
        assert!(err.to_string().contains("root"));

        let blank_root = ProviderRecord {
            id: "p".into(),
            kind: ProviderKind::LocalLibrary,
            name: "L".into(),
            config: json!({ "roots": ["   "] }),
            enabled: true,
            priority: 0,
            created_at: Utc::now(),
        };
        assert!(matches!(
            LocalLibraryProvider::new(&blank_root),
            Err(LaflixError::InvalidInput(_))
        ));

        // Missing config object entirely → serde error → InvalidInput.
        let no_config = ProviderRecord {
            id: "p".into(),
            kind: ProviderKind::LocalLibrary,
            name: "L".into(),
            config: json!("nope"),
            enabled: true,
            priority: 0,
            created_at: Utc::now(),
        };
        assert!(matches!(
            LocalLibraryProvider::new(&no_config),
            Err(LaflixError::InvalidInput(_))
        ));

        let ok = LocalLibraryProvider::new(&record_with_roots(
            "p",
            &[Path::new("C:/does/not/exist/yet")],
            true,
        ))
        .unwrap();
        assert_eq!(ok.id(), "p");
        assert_eq!(ok.name(), "My Local Library");
        assert_eq!(ok.kind(), "local_library");
    }

    #[tokio::test]
    async fn movie_matches_with_year_and_parses_metadata() {
        let tree = TempTree::new("movie");
        let bytes = b"0123456789";
        let path = tree.write("Inception.2010.1080p.x264.mp4", bytes);
        let record = record_with_roots("local-1", &[&tree.root], true);
        let provider = LocalLibraryProvider::new(&record).unwrap();

        let mut req = request("movie", "Inception");
        req.year = Some("2010".into());
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        let c = &out[0];
        assert_eq!(c.provider_id, "local-1");
        assert_eq!(c.provider_name, "My Local Library");
        assert_eq!(c.addon_id, None);
        assert_eq!(c.title, "Inception.2010.1080p.x264.mp4");
        assert_eq!(c.source_type, SourceType::Local);
        let url = c.url.as_deref().unwrap();
        assert_eq!(PathBuf::from(url), path);
        assert!(Path::new(url).is_absolute());
        assert!(Path::new(url).is_file());
        assert_eq!(c.resolution.as_deref(), Some("1080p"));
        assert_eq!(c.quality.as_deref(), Some("1080p"));
        assert_eq!(c.video_codec.as_deref(), Some("H.264"));
        assert_eq!(c.availability, SourceAvailability::Available);
        assert_eq!(c.compatibility, PlaybackCompatibility::Unknown);
        assert_eq!(c.compatibility_note, None);
        assert_eq!(c.score, 0.0);
        assert_eq!(c.size_bytes, Some(bytes.len() as u64));
        assert_eq!(c.size_text.as_deref(), Some("10 B"));
        assert_eq!(
            c.behavior_hints.filename.as_deref(),
            Some("Inception.2010.1080p.x264.mp4")
        );
        assert_eq!(c.id, format!("local-1:{}", short_hash(url)));
        assert_eq!(c.id.len(), "local-1:".len() + 8);
        assert_eq!(c.info_hash, None);
        assert!(c.subtitles.is_empty());

        // Deterministic across calls.
        assert_eq!(provider.resolve(&req).await.unwrap(), out);
    }

    #[tokio::test]
    async fn year_mismatch_is_rejected_and_missing_year_is_allowed() {
        let tree = TempTree::new("year");
        tree.write("Dune.1984.1080p.mkv", b"a");
        tree.write("Dune.1080p.mkv", b"b");
        let provider = LocalLibraryProvider::new(&record_with_roots("loc", &[&tree.root], true)).unwrap();

        let mut req = request("movie", "Dune");
        req.year = Some("2021".into());
        let out = provider.resolve(&req).await.unwrap();
        // 1984 file rejected (different year); the year-less file is accepted.
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Dune.1080p.mkv");

        tree.write("Dune.2021.2160p.4K.mkv", b"c");
        let out = provider.resolve(&req).await.unwrap();
        let titles: Vec<&str> = out.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, vec!["Dune.1080p.mkv", "Dune.2021.2160p.4K.mkv"]);
        assert_eq!(out[1].resolution.as_deref(), Some("2160p"));
        assert_eq!(out[1].quality.as_deref(), Some("4K"));

        // Year range string from metadata ("2010–2014") uses the first year:
        // only the year-less file survives.
        let mut range_req = request("movie", "Dune");
        range_req.year = Some("2010-2014".into());
        let out = provider.resolve(&range_req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Dune.1080p.mkv");

        // Unparseable year disables the year check.
        let mut weird = request("movie", "Dune");
        weird.year = Some("unknown".into());
        let out = weird_year_count(&provider, weird).await;
        assert_eq!(out, 3);

        // A file with a different year next to a matching years token passes.
        tree.write("Dune.2021.1984.1080p.mkv", b"d");
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 3);
    }

    async fn weird_year_count(
        provider: &LocalLibraryProvider,
        req: ProviderRequest,
    ) -> usize {
        provider.resolve(&req).await.unwrap().len()
    }

    #[test]
    fn resolution_tokens_are_not_mistaken_for_years() {
        let stem = "Movie.1920x1080.1080p";
        let tokens = tokenize_lower(stem);
        assert!(extract_years(&tokens).is_empty());
        let req = ProviderRequest {
            media_type: "movie".into(),
            media_id: "tt1".into(),
            title: "Movie".into(),
            year: Some("2020".into()),
            season: None,
            episode: None,
            imdb_id: None,
        };
        assert!(filename_matches(stem, &req));
    }

    #[tokio::test]
    async fn title_tokens_and_compact_fallback() {
        let tree = TempTree::new("title");
        tree.write("Matrix.Reloaded.2003.mkv", b"1");
        tree.write("SpiderMan.No.Way.Home.2021.mkv", b"22");
        tree.write("The.Matrix.1999.mkv", b"333");
        tree.write("It.2017.mkv", b"4444");
        tree.write("Little.Women.2019.mkv", b"55555");
        let provider = LocalLibraryProvider::new(&record_with_roots("loc", &[&tree.root], true)).unwrap();

        // "The" and punctuation are ignored; "resurrections" is missing → no match.
        let req = request("movie", "Matrix Resurrections");
        assert!(provider.resolve(&req).await.unwrap().is_empty());

        // All meaningful tokens present; extra filename tokens are fine.
        let req = request("movie", "The Matrix");
        let out = provider.resolve(&req).await.unwrap();
        let titles: Vec<&str> = out.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, vec!["Matrix.Reloaded.2003.mkv", "The.Matrix.1999.mkv"]);

        // Punctuation/spacing differences fall back to the compact title.
        let req = request("movie", "Spider-Man: No Way Home");
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "SpiderMan.No.Way.Home.2021.mkv");

        // Short title "It" matches only as a whole token, never inside "Little".
        let req = request("movie", "It");
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "It.2017.mkv");

        // A title that appears nowhere yields nothing.
        assert!(provider
            .resolve(&request("movie", "Nonexistent Film"))
            .await
            .unwrap()
            .is_empty());

        // Empty title matches nothing (no accidental match-all).
        assert!(provider
            .resolve(&request("movie", "   "))
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn episodic_patterns_match_exact_episode_only() {
        let tree = TempTree::new("episodes");
        tree.write("Show.Name.S01E02.720p.mkv", b"a");
        tree.write("Show.Name.S01E03.720p.mkv", b"b");
        tree.write("Show.Name.1x05.720p.mkv", b"c");
        tree.write("Show Name Season 1 Episode 6.mp4", b"d");
        tree.write("Show.Name.S02E01.720p.mkv", b"e");
        let provider = LocalLibraryProvider::new(&record_with_roots("loc", &[&tree.root], true)).unwrap();

        let mut req = request("series", "Show Name");
        req.season = Some(1);
        req.episode = Some(2);
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Show.Name.S01E02.720p.mkv");
        assert_eq!(out[0].resolution.as_deref(), Some("720p"));

        // Wrong episode of the same season is not matched.
        req.episode = Some(4);
        assert!(provider.resolve(&req).await.unwrap().is_empty());

        // 1x05 pattern.
        req.episode = Some(5);
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Show.Name.1x05.720p.mkv");

        // "Season 1 Episode 6" pattern.
        req.episode = Some(6);
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Show Name Season 1 Episode 6.mp4");

        // Different season.
        req.season = Some(2);
        req.episode = Some(1);
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Show.Name.S02E01.720p.mkv");

        // S1E2 (no zero padding) also matches.
        assert!(episodes_match("show.s1e2.mkv", 1, 2));
        assert!(episodes_match("show.1x2.mkv", 1, 2));
        assert!(!episodes_match("show.s01e020.mkv", 1, 2));
        assert!(!episodes_match("show.1920x1080.mkv", 19, 20));
        assert!(!has_episode_marker("show.1920x1080.mkv"));
        assert!(has_episode_marker("show.s01e02.mkv"));
        assert!(has_episode_marker("show.1x02.mkv"));
        assert!(has_episode_marker("show.season.1.episode.2.mkv"));
        assert!(!has_episode_marker("show.x264.1080p.mkv"));
    }

    #[tokio::test]
    async fn series_without_episode_rejects_episode_files_but_accepts_plain_files() {
        let tree = TempTree::new("series-plain");
        tree.write("Show.Name.S01E02.mkv", b"a");
        tree.write("Show.Name.1x02.mkv", b"b");
        tree.write("Show.Name.Season.1.Episode.2.mkv", b"c");
        tree.write("Show.Name.Complete.mkv", b"d");
        let provider = LocalLibraryProvider::new(&record_with_roots("loc", &[&tree.root], true)).unwrap();

        let out = provider.resolve(&request("series", "Show Name")).await.unwrap();
        let titles: Vec<&str> = out.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, vec!["Show.Name.Complete.mkv"]);

        // Season known but episode missing → still treated as "episode unknown".
        let mut season_only = request("series", "Show Name");
        season_only.season = Some(1);
        let out = provider.resolve(&season_only).await.unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Show.Name.Complete.mkv");

        // Movies are not filtered on episode markers.
        let out = provider.resolve(&request("movie", "Show Name")).await.unwrap();
        assert_eq!(out.len(), 4);
    }

    #[tokio::test]
    async fn non_media_files_are_ignored_and_extensions_are_case_insensitive() {
        let tree = TempTree::new("ext");
        tree.write("Inception.2010.1080p.jpg", b"a");
        tree.write("Inception.2010.1080p.nfo", b"b");
        tree.write("Inception.2010.1080p.srt", b"c");
        tree.write("Inception.2010.1080p.txt", b"d");
        tree.write("Inception.2010.1080p.MKV", b"e");
        tree.write("Inception.2010.1080p.mp4", b"f");
        tree.write("Inception.2010.1080p.ts", b"g");
        tree.write("Inception.2010.1080p.m2ts", b"h");
        tree.write("Inception.2010.1080p.ogv", b"i");
        tree.write("Inception.2010.1080p.3gp", b"j");
        tree.write("Inception.2010.1080p.webm", b"k");
        let provider = LocalLibraryProvider::new(&record_with_roots("loc", &[&tree.root], true)).unwrap();

        let out = provider
            .resolve(&request("movie", "Inception"))
            .await
            .unwrap();
        let mut titles: Vec<&str> = out.iter().map(|c| c.title.as_str()).collect();
        titles.sort_unstable();
        assert_eq!(
            titles,
            vec![
                "Inception.2010.1080p.3gp",
                "Inception.2010.1080p.MKV",
                "Inception.2010.1080p.m2ts",
                "Inception.2010.1080p.mp4",
                "Inception.2010.1080p.ogv",
                "Inception.2010.1080p.ts",
                "Inception.2010.1080p.webm",
            ]
        );
        assert_eq!(out.len(), 7);
    }

    #[tokio::test]
    async fn traversal_honours_depth_cap_and_recursive_flag() {
        let tree = TempTree::new("depth");
        // Depth 6 below root: included.
        tree.write("a/b/c/d/e/f/Deep Movie.2020.mkv", b"deep6");
        // Depth 7 below root: not descended into, so the second file with
        // the same title must not show up.
        tree.write("a/b/c/d/e/f/g/Deep Movie.2020.extra.mkv", b"deep7");
        tree.write("Top Movie.2020.mkv", b"top");

        let provider = LocalLibraryProvider::new(&record_with_roots("loc", &[&tree.root], true)).unwrap();
        let out = provider
            .resolve(&request("movie", "Deep Movie"))
            .await
            .unwrap();
        assert_eq!(out.len(), 1, "depth 6 should be found, depth 7 skipped");
        assert_eq!(out[0].title, "Deep Movie.2020.mkv");

        // Non-recursive provider only sees files directly inside the root.
        let flat = LocalLibraryProvider::new(&record_with_roots(
            "flat",
            &[&tree.root],
            false,
        ))
        .unwrap();
        let out = flat
            .resolve(&request("movie", "Top Movie"))
            .await
            .unwrap();
        assert_eq!(out.len(), 1);
        assert!(flat
            .resolve(&request("movie", "Deep Movie"))
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn missing_and_non_directory_roots_are_skipped() {
        let tree = TempTree::new("roots");
        tree.write("Found.Movie.2020.mkv", b"x");
        let missing = tree.root.join("does-not-exist");
        let file_root = tree.root.join("Found.Movie.2020.mkv");
        let provider = LocalLibraryProvider::new(&record_with_roots(
            "loc",
            &[&missing, &file_root, &tree.root],
            true,
        ))
        .unwrap();
        let out = provider
            .resolve(&request("movie", "Found Movie"))
            .await
            .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Found.Movie.2020.mkv");

        // Only missing roots → empty Ok, not an error.
        let only_missing =
            LocalLibraryProvider::new(&record_with_roots("loc", &[&missing], true)).unwrap();
        assert!(only_missing
            .resolve(&request("movie", "Found Movie"))
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn multiple_roots_are_merged_and_deduplicated_roots_scanned_once() {
        let tree = TempTree::new("multi");
        tree.write("root1/Alpha.Movie.2020.mkv", b"1");
        tree.write("root2/Alpha.Movie.2021.mkv", b"2");
        let r1 = tree.root.join("root1");
        let r2 = tree.root.join("root2");
        let provider =
            LocalLibraryProvider::new(&record_with_roots("loc", &[&r1, &r2, &r1], true)).unwrap();
        let out = provider
            .resolve(&request("movie", "Alpha Movie"))
            .await
            .unwrap();
        let titles: Vec<&str> = out.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            vec!["Alpha.Movie.2020.mkv", "Alpha.Movie.2021.mkv"]
        );
        // Two roots scanned → 2 candidates, duplicated root entry ignored.
        assert_eq!(out.len(), 2);
    }

    #[tokio::test]
    async fn results_capped_at_fifty_sorted_by_filename() {
        let tree = TempTree::new("cap");
        for i in 1..=60 {
            tree.write(
                &format!("Bulk.Movie.2021.{i:02}.mkv"),
                format!("file-{i}").as_bytes(),
            );
        }
        let provider = LocalLibraryProvider::new(&record_with_roots("loc", &[&tree.root], true)).unwrap();
        let mut req = request("movie", "Bulk Movie");
        req.year = Some("2021".into());
        let out = provider.resolve(&req).await.unwrap();
        assert_eq!(out.len(), 50);
        let titles: Vec<&str> = out.iter().map(|c| c.title.as_str()).collect();
        let mut sorted = titles.clone();
        sorted.sort();
        assert_eq!(titles, sorted);
        assert_eq!(titles.first().copied(), Some("Bulk.Movie.2021.01.mkv"));
        assert_eq!(titles.last().copied(), Some("Bulk.Movie.2021.50.mkv"));

        // Deterministic across runs.
        assert_eq!(provider.resolve(&req).await.unwrap(), out);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlinks_are_not_followed() {
        use std::os::unix::fs::symlink;

        let tree = TempTree::new("symlink");
        let outside = TempTree::new("symlink-outside");
        outside.write("Linked Movie.2020.mkv", b"x");
        tree.write("Real Movie.2020.mkv", b"y");
        symlink(&tree.root, tree.root.join("loop")).unwrap();
        symlink(&outside.root, tree.root.join("linked-dir")).unwrap();
        symlink(
            outside.root.join("Linked Movie.2020.mkv"),
            tree.root.join("linked-file.mkv"),
        )
        .unwrap();

        let provider = LocalLibraryProvider::new(&record_with_roots("loc", &[&tree.root], true)).unwrap();
        let out = provider.resolve(&request("movie", "Real Movie")).await.unwrap();
        assert_eq!(out.len(), 1);
        let out = provider
            .resolve(&request("movie", "Linked Movie"))
            .await
            .unwrap();
        assert!(out.is_empty());
    }

    #[tokio::test]
    async fn generate_blocking_scan_inside_runtime() {
        // Sanity: calling resolve from inside a tokio runtime works even
        // though the scan itself is synchronous (spawn_blocking).
        let tree = TempTree::new("rt");
        tree.write("Runtime.Movie.2020.mkv", b"x");
        let provider = LocalLibraryProvider::new(&record_with_roots("loc", &[&tree.root], true)).unwrap();
        let out = provider.resolve(&request("movie", "Runtime Movie")).await.unwrap();
        assert_eq!(out.len(), 1);
    }
}
