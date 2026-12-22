# LAFLIX — Internal crate contracts

This file pins the public API between crates so parallel work integrates without
mismatches. **If a crate needs a different shape, implement the contract as
written here and report the suggested change; do not edit another crate's files
or `laflix-core`.**

All crates use `laflix_core::{LaflixError, Result}` (alias `Result<T> = std::result::Result<T, LaflixError>`).
`laflix-core` models are re-exported from the crate root.

Conventions:

- Async trait objects use `#[async_trait::async_trait]` (`async-trait` is a workspace dep).
- Errors are `LaflixError`; map foreign errors into the closest variant
  (`Network`, `Timeout`, `Upstream`, `BlockedUrl`, `PermissionDenied`,
  `InvalidInput`, `NotFound`, `Unavailable`, `Database`, `Io`, `Other`).
- Never `unwrap()` on network, database or user input.
- Every crate compiles with `cargo check -p <crate>` and has unit tests.
  On this machine add cargo to PATH first:
  `$env:Path = "C:\Users\laplace\.cargo\bin;$env:Path"`.

---

## laflix-addons

```rust
#[async_trait]
pub trait AddonStore: Send + Sync {
    async fn list_addons(&self) -> Result<Vec<InstalledAddon>>;
    async fn save_addon(&self, addon: &InstalledAddon) -> Result<()>;
    async fn delete_addon(&self, id: &str) -> Result<()>;
}

#[derive(Clone)]
pub struct StremioClient { /* reqwest::Client, timeouts, allow_local_network */ }

impl StremioClient {
    /// `timeout` applies per request. `allow_local_network = false` blocks
    /// loopback/private/link-local targets via `laflix_security`.
    pub fn new(timeout: std::time::Duration, allow_local_network: bool) -> Result<Self>;

    /// GET + parse + validate a manifest. Size cap 512 KiB.
    pub async fn fetch_manifest(&self, url: &str) -> Result<AddonManifest>;

    /// Fetch one catalog page. `extra` pairs are appended in order as
    /// `key=value&key2=value2` after URL-encoding, e.g. `search=the%20matrix`.
    /// Enforces `addon.enabled`, `addon.permissions.permits_resource("catalog")`,
    /// manifest `catalog` resource support for `(media_type, catalog_id)`.
    pub async fn fetch_catalog(
        &self,
        addon: &InstalledAddon,
        catalog_id: &str,
        media_type: &str,
        extra: &[(String, String)],
    ) -> Result<CatalogPage>;

    /// `/meta/{type}/{id}.json`. Enforces permission `"meta"` and manifest support.
    pub async fn fetch_meta(&self, addon: &InstalledAddon, media_type: &str, id: &str)
        -> Result<MetaDetail>;

    /// `/stream/{type}/{id}.json`. Enforces permission `"stream"` and manifest support.
    pub async fn fetch_streams(&self, addon: &InstalledAddon, media_type: &str, id: &str)
        -> Result<Vec<StremioStream>>;

    /// `/subtitles/{type}/{id}/{extra}.json`. Enforces permission `"subtitles"`.
    pub async fn fetch_subtitles(
        &self,
        addon: &InstalledAddon,
        media_type: &str,
        id: &str,
        extra: &[(String, String)],
    ) -> Result<Vec<SubtitleRef>>;

    /// `/addon_catalog/{type}/{id}.json` — registry listings from this add-on.
    pub async fn fetch_addon_catalog(&self, addon: &InstalledAddon, media_type: &str, id: &str)
        -> Result<Vec<RegistryAddon>>;

    /// Live registry for the Add-on Store "Browse" tab: the curated verified
    /// public manifests plus `addon_catalog` listings from installed add-ons.
    /// Every entry is checked by fetching its manifest (concurrently, bounded);
    /// `reachable` is true only when that fetch succeeded. No fabricated entries.
    pub async fn registry(&self, installed: &[InstalledAddon]) -> Result<Vec<RegistryAddon>>;
}

/// Raw Stremio stream object (normalized later by laflix-providers).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StremioStream {
    pub name: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    pub yt_id: Option<String>,
    pub info_hash: Option<String>,
    pub file_idx: Option<u32>,
    pub behavior_hints: StreamBehaviorHints, // laflix_core::StreamBehaviorHints
    pub subtitles: Vec<SubtitleRef>,
}

pub struct AddonManager { /* store, client, RwLock<HashMap<String, InstalledAddon>> */ }

impl AddonManager {
    /// Load persisted add-ons from the store into the in-memory cache.
    pub async fn load(store: Arc<dyn AddonStore>, client: StremioClient) -> Result<Self>;
    pub fn client(&self) -> &StremioClient;
    pub fn store(&self) -> Arc<dyn AddonStore>;
    /// Snapshot sorted by name.
    pub fn list(&self) -> Vec<InstalledAddon>;
    pub fn get(&self, id: &str) -> Option<InstalledAddon>;

    /// Accepts `https://host/manifest.json`, `https://host` or `https://host/`.
    /// Fetches + validates manifest, upserts by manifest id, persists.
    pub async fn install(&self, manifest_url: &str) -> Result<InstalledAddon>;
    pub async fn remove(&self, id: &str) -> Result<bool>;
    pub async fn set_enabled(&self, id: &str, enabled: bool) -> Result<InstalledAddon>;
    /// Applies enable flag, permissions and/or config map. A network permission
    /// of `false` forces status `Disabled`; `true` re-checks health best-effort.
    pub async fn update(&self, id: &str, patch: AddonConfigUpdate) -> Result<InstalledAddon>;
    pub async fn check_health(&self, id: &str) -> Result<AddonHealth>;
    pub async fn check_all_health(&self) -> Result<Vec<AddonHealth>>;

    /// Curated verified registry URLs (real, live-checked manifests):
    /// Cinemeta `https://v3-cinemeta.strem.io/manifest.json`,
    /// OpenSubtitles v3 `https://opensubtitles-v3.strem.io/manifest.json`,
    /// WatchHub `https://watchhub.strem.io/manifest.json`.
    pub fn curated_registry() -> Vec<&'static str>;
}

/// In-memory store used by tests.
pub struct MemoryAddonStore { /* ... */ }
```

Manifest validation: `id`, `name`, `version` non-empty; `resources` non-empty;
version must match `^\d+(\.\d+){0,3}([-+][A-Za-z0-9.-]+)?$`; id must match
`^[A-Za-z0-9._-]{1,128}$`. Description/name lengths capped (name ≤ 120).

URL handling: base URL = manifest URL minus trailing `/manifest.json`.
Resource URLs: `{base}/{resource}/{type}/{id}.json` or with extra:
`{base}/{resource}/{type}/{id}/{urlencoded-extra}.json`, where extra is
`k=v&k2=v2` with each k/v percent-encoded (`url::form_urlencoded` without `+` for spaces is fine).

`infoHash` in Stremio streams may be hex or base32 → store as given; providers
normalize. `behaviorHints` fields used: `filename`, `bingeGroup`, `videoSize`, `videoHash`.

Security requirements:

- Every outgoing request goes through `laflix_security` (URL validation + guarded
  redirects + timeout). Response body read with a hard byte cap (manifest 512 KiB,
  catalog/meta/streams 16 MiB, addon_catalog 2 MiB, subtitles 4 MiB).
- Never execute anything from an add-on. Only JSON is consumed.
- Unknown JSON fields ignored; malformed payloads return `LaflixError::Upstream`.
- SSRF: when `allow_local_network == false`, reject loopback, private, link-local,
  unique-local, multicast and unspecified targets after DNS resolution.

---

## laflix-metadata

```rust
#[async_trait]
pub trait MetadataCache: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<serde_json::Value>>;
    async fn put(&self, key: &str, value: &serde_json::Value, ttl_secs: i64) -> Result<()>;
}

pub struct NoopCache;        // default, used when no persistent cache is wired
pub struct MemoryCache;      // TTL-aware in-memory cache for tests/dev

pub struct MetadataEngine { /* Arc<AddonManager>, Arc<dyn MetadataCache>, ttl */ }

impl MetadataEngine {
    pub fn new(
        addons: Arc<AddonManager>,
        cache: Arc<dyn MetadataCache>,
        cache_ttl_secs: u64,
        addon_timeout: std::time::Duration,
    ) -> Self;

    /// All catalogs exposed by currently enabled, operational add-ons.
    pub fn catalogs(&self) -> Vec<CatalogDef>;
    pub fn catalogs_for(&self, media_type: &str) -> Vec<CatalogDef>;

    /// Resolve `CatalogRef` (addon_id None → first enabled add-on that has a
    /// matching catalog), fetch, cache (key includes addon id, type, catalog id,
    /// extra, skip), enrich pagination (`skip`, add `skip` to extra when the
    /// catalog supports it and skip > 0). `has_more = !items.is_empty()`.
    pub async fn catalog(
        &self,
        catalog: &CatalogRef,
        extra: &[(String, String)],
        skip: u32,
    ) -> Result<CatalogPage>;

    /// Fetch full detail (tries enabled add-ons in order, concurrently is fine),
    /// caches it, returns `NotFound` when no add-on supplies metadata.
    pub async fn meta(&self, media_type: &str, id: &str) -> Result<MetaDetail>;

    /// Search across every search-capable catalog of the requested types
    /// (`types` empty → movie + series). One query per add-on per type
    /// (first catalog supporting `search`), concurrent, dedupe by `id`
    /// (prefer record with poster+background). Filters applied to merged results:
    /// genre contains (case-insensitive), year equals `releaseInfo`/`year`,
    /// `imdbRating >= min_rating`. Returns `SearchResponse` with sections per
    /// catalog (filtered) and flat `results`.
    pub async fn search(
        &self,
        query: &str,
        types: &[String],
        filters: &DiscoverFilters,
    ) -> Result<SearchResponse>;

    /// Browse a catalog with optional genre/year filters and pagination; when
    /// `query` is empty the catalog's own `extra` defaults are used, otherwise
    /// `search={query}`. This powers Discover/type pages.
    pub async fn discover(
        &self,
        catalog: &CatalogRef,
        filters: &DiscoverFilters,
        skip: u32,
    ) -> Result<CatalogPage>;
}
```

Cache keys are `meta:{type}:{id}` and `catalog:{addon_id}:{type}:{id}:{extra-json}:{skip}`
with `serde_json::to_string` for values (normalized core models). Cache TTL from
`cache_ttl_secs`; cache failures are logged and ignored (never break a request).

All metadata returned must be normalized `laflix-core` types. Normalization rules:

- Stremio meta `type` → `MediaType`; `poster`, `background`, `logo` strings.
- Upgrade image size tokens when present: `/poster/small/` → `/poster/medium/`,
  `/background/medium/` → `/background/large/` (metahub URLs). Do not rewrite
  other hosts.
- `releaseInfo` → `year` (first 4-digit year found; keep full `release_info`).
- `imdbRating` may be a string or number; empty string → None.
- `genres` may be array, `genre` may be array or string; merge.
- `cast`, `director`, `writer` may be string or array; normalize to `Vec<String>`.
- `runtime` may be `"169 min"` or object-ish; keep string form if string.
- Series `videos`: id, title/name, season, episode/number, released/firstAired,
  overview/description, thumbnail, rating; clamp huge lists (max 5000).
- Drop records without non-empty `id` or `name`.
- `MetaDetail.trailer_youtube_ids` from `trailers`/`trailerStreams` `ytId`.

---

## laflix-providers

```rust
#[derive(Debug, Clone)]
pub struct ProviderRequest {
    pub media_type: String,
    pub media_id: String,
    pub title: String,
    pub year: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub imdb_id: Option<String>,
}

#[async_trait]
pub trait StreamProvider: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn kind(&self) -> &str;
    async fn resolve(&self, req: &ProviderRequest) -> Result<Vec<StreamCandidate>>;
}

/// Streams from every enabled add-on exposing a `stream` resource for this
/// title. `provider_id = "addon:{addon_id}"`, `provider_name = addon.name`,
/// `addon_id = Some(addon.id)`. ONE provider instance for all add-ons:
/// `AddonStreamsProvider::new(addons: Arc<AddonManager>)`.
pub struct AddonStreamsProvider;

/// User-configured provider records (`ProviderKind::DirectUrl` / `LocalLibrary`).
pub fn build_provider(record: &ProviderRecord) -> Result<Arc<dyn StreamProvider>>;
// Validates ProviderRecord::config for its kind before constructing.

/// Normalizes one Stremio stream into a StreamCandidate (pub for tests).
/// - magnet/url/info_hash → SourceType: Magnet/Torrent
/// - http(s) URL: .m3u8 → Hls, .mpd → Dash, else Http
/// - ytId only → External (`https://www.youtube.com/watch?v={ytId}`)
/// - info_hash only → source_type Magnet, url `magnet:?xt=urn:btih:{hash}`
/// - quality/resolution (2160p/4K/1080p/720p/480p), codecs (x265/hevc/h264/x264/av1,
///   dd+/dts/ac3/aac), language tags, seeders (`👤 12` / `seeders: 12`), size
///   (`💾 1.2 GB`, videoSize hint) parsed from name/title/description.
/// - `availability = Unverified` for remote sources; `compatibility = Unknown`
///   (resolver fills it); `score = 0.0`.
pub fn normalize_stremio_stream(
    addon: &InstalledAddon,
    stream: &laflix_addons::StremioStream,
    index: usize,
) -> StreamCandidate;
```

`DirectUrlProvider`: config is `DirectUrlProviderConfig` (core). `entries` match on
`match_id` (media_id or imdb_id), optional `media_type`, `season`, `episode`;
otherwise `url_template` is rendered replacing `{id}`, `{imdb_id}`, `{type}`,
`{season}`, `{episode}`, `{title}` (percent-encoded). Empty/unsafe result → no
candidates. URL must be http/https; otherwise `InvalidInput`. Availability
`Unverified`; runtime probing is not done here.

`LocalLibraryProvider`: expands `roots` (must exist; skip missing with a warning
log), recursive scan capped at depth 6 and 20 000 files. Media extensions: mp4,
mkv, webm, avi, mov, m4v, ts, m2ts, flv, wmv, mpg, mpeg, ogv, 3gp. Match filename
tokens against title (all meaningful tokens present, case-insensitive; strip
years/punctuation) and season/episode (`S01E02`, `1x02`, `Season 1 Episode 2`)
when episodic. Candidate `source_type = Local`, `url = Some(absolute path)`,
`availability = Available` (file exists), `id = "{provider_id}:{short_hash}"`.

Registry:

```rust
pub struct ProviderRegistry;
impl ProviderRegistry {
    /// All providers for a request: the single AddonStreamsProvider (always
    /// present; returns empty when no add-on streams apply) + one per enabled
    /// ProviderRecord (sorted by priority desc). Invalid records are logged and
    /// skipped, never fail the whole request.
    pub fn build(addons: Arc<AddonManager>, records: &[ProviderRecord]) -> Vec<Arc<dyn StreamProvider>>;
}
```

## laflix-resolver

```rust
pub struct Resolver;

impl Resolver {
    /// Queries every provider concurrently (`join_all`), tolerates individual
    /// failures (warning collected), merges + dedupes (same source_type + url +
    /// info_hash + quality), assigns compatibility + score, sorts by score desc
    /// then id, picks `recommended`.
    pub async fn resolve(
        providers: &[Arc<dyn StreamProvider>],
        request: &ProviderRequest,
        prefs: &ResolvePreferences,
        caps: &PlaybackCapabilities,
    ) -> ResolveOutcome;

    /// Pure scoring + compatibility; exposed for tests.
    pub fn finalize(
        candidates: Vec<StreamCandidate>,
        prefs: &ResolvePreferences,
        caps: &PlaybackCapabilities,
    ) -> ResolveOutcome;
}
```

Compatibility rules:

- `Http | Hls | Dash | Local | PersonalMedia` → if `caps.mpv_available`
  `Supported` else `Unavailable` with note "mpv playback engine not found".
- `Magnet | Torrent` → requires `caps.mpv_available && caps.torrent_engine_available`;
  note names whichever is missing.
- `External | Unknown` → `Unknown` with an honest note (e.g. "external target —
  LAFLIX cannot verify playability"); never recommended.
- If candidate availability is `Unavailable` → compatibility `Unavailable`.
- Local file missing → `Unavailable` note "file not found".

Scoring (deterministic, f32): availability Available +40 / Unverified +5 /
Unavailable −200; compatibility Supported +30 / Unknown −10 / Unavailable −200;
source type preference position: `(len - pos) * 6` (types not listed get 0);
quality: exact match to `prefs.preferred_quality` (when not "auto"/empty) +25,
else 1080p +10, 720p +5, 2160p +8, 480p 0; language: preferred_languages match
in `language` or title/description (word-boundary, case-insensitive) +12; seeders
`min(seeders, 5000) as f32 / 250.0` up to +20; size present +1; subtitles present +2.
`recommended` = first candidate with compatibility `Supported`, availability !=
`Unavailable`, and url present. If none, `None` (never label unverified/broken
as recommended).

`ResolveOutcome` gains `warnings: Vec<String>` (added to core).

---

## laflix-torrent

```rust
pub struct TorrentEngine;
impl TorrentEngine {
    /// Starts a librqbit session (DHT on, persistence off, uploads disabled)
    /// and a localhost-only Axum bridge on an ephemeral port. `download_dir` is
    /// created if missing.
    pub async fn new(download_dir: std::path::PathBuf) -> Result<Self>;

    /// Always true once `new` succeeded.
    pub fn is_available(&self) -> bool;

    /// Resolves metadata (list-only pass if needed), selects the media file
    /// (explicit file_index or largest video file), starts sequential download
    /// of only that file, registers the bridge URL and returns once the local
    /// stream URL is ready (does not wait for full download).
    pub async fn start(&self, req: TorrentStreamRequest, opts: TorrentOptions)
        -> Result<TorrentStatus>;

    pub async fn status(&self, id: &str) -> Result<Option<TorrentStatus>>;
    pub async fn list(&self) -> Vec<TorrentStatus>;
    /// Stops the torrent; `cleanup` removes partial files written by LAFLIX.
    pub async fn stop(&self, id: &str, cleanup: bool) -> Result<()>;
    pub async fn stop_all(&self, cleanup: bool) -> Result<()>;
    /// Applies download cap to active torrents/session; `None` = unlimited.
    /// Uploads stay disabled (feature `disable-upload`); API returns PermissionDenied
    /// or ignores upload caps — never enables uploading.
    pub async fn set_download_limit(&self, kbps: Option<u32>) -> Result<()>;
}
```

Bridge: `GET /stream/{id}/{token}` and `HEAD`, RFC 7233 `Range: bytes=a-b`,
suffix ranges, 206 + `Content-Range`, `Accept-Ranges: bytes`, `Content-Length`,
`Content-Type` from extension, streamed from librqbit's file byte stream with
bounded buffers. 404 for wrong id/token, 416 for unsatisfiable range, 405 for
other methods. Must work while the file is still downloading (sequential).

---

## laflix-player

```rust
pub fn discover_mpv() -> Option<PathBuf>;        // env LAFLIX_MPV_PATH, PATH, common dirs
pub fn mpv_version(binary: &Path) -> Option<String>;

pub struct MpvEngine;
impl MpvEngine {
    /// Spawns `mpv --idle=yes --no-terminal --force-window=yes ...` with a
    /// dedicated IPC endpoint (Windows named pipe `\\.\pipe\laflix-mpv-<uuid>`,
    /// Unix socket in temp dir), connects, observes properties, returns once
    /// the IPC handshake succeeded.
    pub async fn spawn(binary: PathBuf) -> Result<Arc<MpvEngine>>;
    pub fn snapshot(&self) -> MpvSnapshot;
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<MpvEvent>;
    pub fn is_alive(&self) -> bool;
    pub fn binary(&self) -> &Path;

    /// `loadfile <url> replace -1 start=<s>, ...` + optional external subs/audio
    /// selection + header fields (`http-header-fields`).
    pub async fn load(&self, url: &str, opts: MpvLoadOptions) -> Result<()>;
    pub async fn command(&self, cmd: &[serde_json::Value]) -> Result<serde_json::Value>;
    pub async fn set_property(&self, name: &str, value: serde_json::Value) -> Result<()>;
    /// Graceful quit; kills child if it doesn't exit within 2 s.
    pub async fn shutdown(&self);
}

#[derive(Debug, Clone, Default)]
pub struct MpvLoadOptions {
    pub start_seconds: Option<f64>,
    pub http_headers: Vec<(String, String)>,
    pub subtitle_files: Vec<(PathBuf, String, String)>, // path, lang, title
    pub subtitle_scale: Option<u32>,
    pub audio_language: Option<String>,
    pub subtitle_language: Option<String>,
}

#[derive(Debug, Clone)]
pub enum MpvEvent { FileLoaded, Ended { reason: String }, Error(String), Exited }

#[derive(Debug, Clone, Default)]
pub struct MpvSnapshot {
    pub alive: bool, pub idle: bool, pub paused: bool,
    pub position_seconds: f64, pub duration_seconds: f64,
    pub volume: f64, pub muted: bool, pub speed: f64, pub fullscreen: bool,
    pub tracks: Vec<MediaTrack>,          // ids as strings ("1", "2", "no", "auto")
    pub current_audio_id: Option<String>, pub current_subtitle_id: Option<String>,
    pub current_video_id: Option<String>,
    pub video_width: Option<u64>, pub video_height: Option<u64>,
    pub dropped_frames: Option<u64>, pub cache_seconds: Option<f64>,
    pub aspect_ratio: Option<String>, pub ended: bool, pub last_error: Option<String>,
    pub stats: PlaybackStats,
}
```

mpv commands used by the API layer from `snapshot()`/`command()`:
`set_property pause`, `seek <abs> absolute`, `set_property volume`, `set_property mute`,
`set_property speed`, `set_property fullscreen`, `set_property aid <id|no>`,
`set_property sid <id|no|auto>`, `sub-add <url|path> [select|auto|cached] [title] [lang]`,
`set_property video-aspect-override <ratio>`.

---

## laflix-database (owned by the integrator)

```rust
pub struct Database { /* SqlitePool */ }
impl Database {
    pub async fn connect(path: &std::path::Path) -> Result<Self>;
    pub async fn connect_memory() -> Result<Self>;
    pub fn pool(&self) -> &sqlx::SqlitePool;
    // settings, addons, providers, watchlist, favorites, progress, history,
    // search history, collections, cache_metadata, backup, storage report
}
```
