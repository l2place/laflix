# Changelog

All notable changes to LAFLIX are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Repository infrastructure: README, docs set (`docs/ARCHITECTURE.md`, `API.md`, `ADDONS.md`, `PROVIDERS.md`, `PLAYBACK.md`, `SECURITY.md`, `DEVELOPMENT.md`, `TESTING.md`, `ANDROID_TV.md`, `IMPLEMENTATION_STATUS.md`, `ROADMAP.md`), setup/dev/build/test scripts, GitHub Actions CI, issue and PR templates, Dependabot configuration.
- Android TV shell source scaffold under `apps/android/` (Kotlin + WebViewAssetLoader + `LaflixAndroid` JS bridge). Not compiled or tested yet.

## [0.5.0] - 2026-12-24

### Added

- **Windows setup installs the media engine automatically.** The NSIS installer runs `nsis/install-ffmpeg.ps1` during install: if no `ffmpeg.exe` + `ffprobe.exe` pair is already on `PATH` or in the known folders, it downloads the FFmpeg essentials build (gyan.dev, about 120 MB) and extracts only `ffmpeg.exe` and `ffprobe.exe` into `%LOCALAPPDATA%\LAFLIX\ffmpeg\bin`. FFmpeg discovery now searches that folder, so HLS/DASH/MKV/HEVC/torrent/local playback works immediately after setup with no manual step. Existing installs are detected and skipped.
- **Optional Torrentio auto-install from the setup finish screen.** A custom NSIS page after installation offers "Install Torrentio add-on automatically on first start" (checked on a fresh install; unchecked when an existing `%APPDATA%\LAFLIX\laflix.db` is found, so removed add-ons are not silently reinstalled). Checking it writes `%APPDATA%\LAFLIX\install-torrentio.flag`; the Rust backend consumes the flag on startup and installs `https://torrentio.strem.fun/manifest.json` (Torrentio, https://torrentio.org) asynchronously. Already-installed is treated as success; failures are logged and the add-on store stays usable.
- **Configurable skip durations.** Settings → Playback has **Skip step (← / →)** (default 10 s, presets 5–60 s, valid 1–120) and **Long skip (Shift + ← / →)** (default 30 s, presets 15–300 s, valid 5–600). Both fields (`skipSeconds`, `skipLongSeconds`) are validated in `PUT /api/settings`, default for older saved settings/backups, and drive the embedded player's arrow keys, Shift+arrow, ± skip buttons and tooltips — and the optional mpv engine's shortcut/buttons too.
- **Timeline tooltip while aiming at the seek bar.** Hovering or dragging the embedded player's seek bar shows a floating bubble with the target time (`m:ss`/`h:mm:ss`) and percent at the pointer; it hides on pointer leave/blur.
- **Torrent HUD auto-hides with the player controls.** The embedded player's torrent panel (filename, progress bar, speed/bytes, seeds/peers/upload) now fades out with the auto-hiding control overlay and returns on mouse move; the optional mpv engine's `PlayerTorrentHud` does the same.

- **Automatic subtitle sync + manual timing controls.** Selecting any subtitle track (or automatic preferred-language selection) calls `POST /api/webplayer/sync-subtitle`: FFmpeg extracts up to 240 s around playback as 8 kHz mono PCM, the backend computes 50 ms log-RMS energy frames and cross-correlates them with merged cue intervals across offsets −60…+60 s (0.05 s steps). A shift is applied automatically only for a strong, separated peak (`confident`: correlation ≥ 0.10, margin ≥ 0.02 outside ±2 s, log-RMS std ≥ 0.25, coverage ≤ 85%). The subtitle menu now shows **Subtitle timing** with the current offset, an Auto-sync button + status, manual nudge buttons (−5 s, −0.5 s, +0.5 s, +5 s) and Reset; the offset shifts the cue overlay lookup (`currentAbs − subtitleOffset`) and the stats panel shows the offset. Player toasts moved to top-center so they no longer cover bottom controls.

### Fixed

- Removed a duplicated Windows-console note in `docs/PLAYBACK.md` and refreshed the playback intro to reflect the embedded default.

## [0.4.1] - 2026-12-23

### Fixed

- **Cancelled starts can no longer leave an orphan session.** The cancellation check now runs inside the start mutation function itself (`useStartPlayback`) before the result reaches any query cache, so it still cleans up when the picker's observer has already been reset. If a cancelled request commits late (or `cancelStart` arrives before the start request reaches the backend), the session is stopped immediately and the UI stays on the source list with no navigation or error.
- **Backend cancel race:** `cancel_start()` now returns the cancelled start generation; `cancelStart` stops a live session that committed for that generation in the same instant. Start registration happens before the first await.
- **Torrent cleanup:** after `add_torrent` succeeds, a late cancellation now deletes the torrent by the returned handle id (instead of a registry lookup that could not find it yet). `resolve_input` is no longer dropped from an outer `select!`, so engine cleanup runs. Spawn errors remove the HLS session directory instead of leaving a log/empty dir behind.
- **Data file import validation:** all sections (library refs, progress numbers, history rows, add-ons, providers) are validated before any write; provider configs go through the same `validate_provider_record` check as the providers API; provider ids are required; foreign `valueSealed` header blobs are rejected (headers in a portable file must be plaintext `value`). Export drops undecryptable headers instead of blanking them, so re-import cannot overwrite a working credential with an empty one.
- **Import counts:** `watchHistory` and `searchHistory` summary counts only include rows actually inserted/updated (re-importing the same file reports 0, not a phantom count).

## [0.4.0] - 2026-12-23

### Added

- **Cancel a slow start from the source picker.** While a source is starting (torrent metadata fetch, FFprobe probe, FFmpeg spawn), the picker shows a **Cancel** button and the close button/Esc work too instead of being blocked.
  - New command `POST /api/webplayer/command` → `{ "action": "cancelStart" }` aborts the in-flight start immediately: torrent metadata resolution is cancelled and cleaned up (`TorrentEngine::start_cancellable`), FFprobe is killed (`kill_on_drop`), pending sessions are never published, and the cancelled `/api/webplayer/start` returns `409 conflict` (`"playback start cancelled"`).
  - A new start supersedes an older pending one; `stop` also cancels any pending start. Backend start work (network probe, torrent lookup) no longer holds the webplayer state lock, so `state`/`command` stay responsive while a source is preparing.
  - Frontend invalidates the pending request so a late response can neither navigate nor show an error; if the backend already committed the session it is stopped silently. Cancelling returns you to the same source list to pick another source.
- **Full data file export/import for account-free sync across devices (backup format v2).** Settings → Storage → **Data & sync** has **Export data file** / **Import data file**, with a short sync guide and a privacy note.
  - The JSON now carries the whole setup: watch progress (resume points/Continue Watching), watch history, search history, watchlist, favorites, collections, settings, installed add-ons (manifest snapshot, enabled state, permissions, config) and configured providers.
  - Importing on another device restores add-ons straight from the snapshot (no refetch needed, in-memory manager reloaded) and re-seals provider header credentials (e.g. `Authorization`) with that device's own `secret.key`; the exported file contains those headers decrypted so they transfer.
  - Watch history keeps original timestamps and de-duplicates (same media + episode + watched_at), search history keeps the newest timestamp per query, add-on/provider imports are upserts, and importing the same file twice is idempotent. Version 1 backups still import.
  - Limits: versions 1–2, 100,000 combined rows, at most 500 add-ons; providers are validated (name, priority, config object) before any mutation.
  - The file is unencrypted and may contain API keys/provider headers — the UI warns to keep it private. Nothing is uploaded; LAFLIX still has no accounts and no cloud.

### Changed

- Backup import response adds `watchHistory`, `searchHistory`, `addons` and `providers`; ImportSummary gains `watchHistory`, `searchHistory`, `addons`.
- The backup payload model is now version 2 with defaulted new fields for v1 compatibility.

## [0.3.0] - 2026-12-23

### Added

- **Playback speed up to 50× in the embedded in-window player.** The speed menu now offers 0.5×, 0.75×, 1×, 1.25×, 1.5×, 1.75×, 2×, 3×, 4×, 8×, 12×, 16×, 25× and 50×.
  - **Up to 16× natively:** sets the HTML `<video>` element's `playbackRate` (the Chromium/WebView2 ceiling; above 16 throws `NotSupportedError`). No FFmpeg restart, pitch preserved.
  - **25× and 50× (any speed above 16×) as FFmpeg turbo playback:** FFmpeg renders a time-compressed event-HLS stream with `setpts=PTS/N,fps=25` (intermediate frames dropped to a 25 fps output instead of encoding 1000+ fps), `atempo=N` for pitch-preserved audio, 2 s turbo segments for fast first play, and H.264/AAC re-encode. The compressed epoch timeline is N times shorter. `GET /api/webplayer/state` exposes `streamSpeed`.
  - **New command:** `POST /api/webplayer/command` with `{ "action": "setSpeed", "speed": 0.5..50, "positionSeconds": sourceSeconds }`. Turbo starts a new FFmpeg epoch at the current source position; returning to ≤16× restarts a normal 1× stream. Seeking and audio-track switches inside a turbo session keep the accelerated factor. Direct MP4/WebM sessions upgrade to the FFmpeg HLS pipeline the first time a speed above 16× is chosen (FFmpeg required; honest error otherwise).
  - **Turbo-aware timeline:** the player maps `sourcePosition = startOffsetSeconds + currentTime × streamSpeed` so the seek bar, clock, ±10 s/±30 s skips, subtitle cue sync, progress saving and watch history stay in source seconds. The stats panel shows `FFmpeg turbo stream (50× baked in)`.
- Verified in Chrome E2E: 4× native without an epoch restart; 50× switches to `streamSpeed=50` and advances 25 source seconds per 0.5 s real time; +10 s skip maps to 0.2 s on the compressed timeline; switching back to 1× restores a normal epoch; direct MP4 upgrades to turbo HLS at 50× and plays.

### Notes

- Turbo playback re-encodes with libx264/AAC and reads the source at N× realtime, so 50× needs FFmpeg + CPU headroom and fast storage/network; slow torrents may pause on the localhost bridge while FFmpeg reads ahead. Audio at high factors uses FFmpeg's WSOLA `atempo` (pitch preserved, speech-like).

## [0.2.1] - 2026-12-23

### Fixed

- **No more FFmpeg console window popping up during playback.** FFmpeg and FFprobe child processes are now spawned with `CREATE_NO_WINDOW` on Windows (for version probing, stream probing and HLS transcoding), so MKV/HLS/DASH/torrent/local playback runs silently in the background; only the embedded player inside the app window is visible.

## [0.2.0] - 2026-12-22

### Added

- **Embedded in-window player (new default engine)**: playback happens inside the app window via HTML5 `<video>` + hls.js. Direct MP4/WebM/OGV URLs play natively; HLS, DASH, MKV/HEVC files, torrents and local files are converted by FFmpeg into a local event-HLS playlist served from the authenticated API (`/api/webplayer/*`). FFmpeg/FFprobe are auto-discovered (`PATH`, common folders, `LAFLIX_FFMPEG_PATH` / `LAFLIX_FFPROBE_PATH`).
- **Full embedded controls**: cinematic auto-hiding overlay with seek bar, ±10 s skip (Shift ±30 s), play/pause, volume slider + mute, playback speed 0.5×–2×, audio-track (dub) switching (FFprobe enumerates every embedded audio stream and FFmpeg restarts on the selected one), external subtitle tracks from add-ons converted to WebVTT and overlaid, fullscreen, keyboard shortcuts (`←/→`, `↑/↓`, `m`, `f`, `s`, `k`, `Esc`), next-episode hand-off, resume position, and a live stats panel.
- **Torrent HUD in the embedded player**: seeders from the selected source, live peer count, download speed, percent and bytes, and `↑ 0 B/s` while streaming through the FFmpeg HLS pipeline.
- **New API surface**: `POST /api/webplayer/start`, `GET /api/webplayer/state`, `POST /api/webplayer/command` (`seek`, `setAudio`, `stop`), `GET /api/webplayer/hls/{sessionId}/{epoch}/{file}`, and `POST /api/history`; `/api/bootstrap` now reports `ffmpegAvailable`, `ffmpegPath`, `ffmpegVersion`.
- **Settings**: `playback.playerEngine` accepts `embedded` (new default), `auto` (embedded with mpv fallback) and `mpv`; Settings → Playback shows FFmpeg engine status alongside mpv and torrent.

### Changed

- Home page payloads are capped at 24 items per row; rows now use CSS `content-visibility` and memoized cards, cutting the DOM in half and making homepage scrolling smooth (measured 60 steps at ~62 fps, 23 ms worst frame gap in headless Chrome).
- The legacy mpv player remains available as an optional external engine; its IPC engine and tests are unchanged.
- Embedded playback persists progress every 5 s plus on stop/end and appends watch-history entries (same SQLite tables as the mpv engine).

### Verified

- Chrome end-to-end (`frontend/scripts/e2e-webplayer.mjs`): embedded HLS playback, pause/resume, keyboard seek, speed, mute, audio-dub switch, OpenSubtitles subtitle overlay, stats panel, direct MP4 mode, terminate + cleanup, progress/history persistence; optional live-torrent phase verified seeders/peers HUD with a public-domain magnet.
- Rust: `laflix-api` webplayer unit tests (URL classification, safe HLS file names, FFprobe JSON parsing, audio selection, playlist readiness) plus a real FFmpeg integration test (`laflix-it`) covering start → playlist/segment serving → seek epoch → audio switch → stop/cache cleanup.
- `cargo test --workspace --exclude laflix-desktop --locked`, `tsc --noEmit`, Vitest and `vite build` all clean.

## [0.1.0] - 2026-12-22

First public release of LAFLIX: a local-first, open-source streaming shell. No content is bundled.

### Added

- **Rust workspace** with `laflix-core`, `laflix-security`, `laflix-database`, `laflix-addons`, `laflix-metadata`, `laflix-subtitles`, `laflix-providers`, `laflix-resolver`, `laflix-torrent`, `laflix-player`, `laflix-api` and the Tauri 2 desktop crate `laflix-desktop` (binary `laflix`).
- **Local API** (`laflix-api`, standalone binary `laflix-server`) bound to `127.0.0.1` with per-run bearer token auth, CORS allowlist, 8 MiB request body limit, and structured `{ "error": { "code", "message", "status" } }` errors. Endpoints cover system/bootstrap, home, catalogs/meta/discover, search and history, streams, subtitles and subtitle conversion, playback and torrents, library/progress/history/collections, add-ons, providers, settings, storage/backup/privacy.
- **Stremio-compatible add-ons**: manifest, catalog, meta, stream, subtitles and `addon_catalog` resources; URL normalization; manifest validation; per-resource permissions; enable/disable; configuration map; health checks with latency and update detection. Curated registry URLs for Cinemeta, OpenSubtitles v3 and WatchHub, plus community/official listings from installed `addon_catalog` resources, each verified live (cap 60, API cache 5 minutes, `?refresh=1`).
- **Metadata engine**: catalogs, catalog pages with extras/pagination, meta detail merging across add-ons, multi-add-on search with filters and merged sections, discover with genre/year/rating filters and anime→series+Animation mapping; SQLite-backed cache (6 h TTL).
- **Stream providers**: add-on streams provider (always on), Direct URL provider (template placeholders, per-title entries, mode/quality/language), Local Library provider (recursive folder scan with bounded depth/file counts and filename matching).
- **Resolver**: concurrent fan-out, dedupe, engine compatibility checks (mpv / torrent engine), deterministic scoring, recommended-source selection that never recommends unplayable or external targets.
- **Torrent streaming**: librqbit 9.1 session with DHT, metadata-first file selection (largest video or explicit index), single-file download, optional download rate cap, uploads disabled at compile time and in session options, localhost-only HTTP range bridge with constant-time per-torrent capability token, RFC 7233 range handling, cleanup confined to the download directory.
- **mpv playback**: mpv discovery via `LAFLIX_MPV_PATH`, `PATH` and platform common directories; version probe; per-session JSON IPC engine (Windows named pipe / Unix socket); 30 observed properties; 15 spawn flags; transport commands for play/pause/seek/volume/mute/speed/fullscreen/tracks/aspect ratio/subtitle add; stats snapshot.
- **Player controller**: single active session, target preparation per source type, automatic subtitle pickup from subtitle add-ons with WebVTT conversion and caching, progress saved every 5 s and on end/stop, watch-history finalisation once per session, completion threshold, resume position, torrent cleanup on stop, ordered shutdown, decrypted Direct URL provider headers forwarded to mpv via `http-header-fields`.
- **Subtitles**: SRT, WebVTT, ASS and SSA parsing and WebVTT conversion (8 MiB cap).
- **SQLite library** (SQLx migrations): seeded local user/profile; watchlist, favorites, playback progress, watch history, collections with captured card metadata, search history, settings, metadata cache, add-ons, providers. JSON backup export/import (version 1) and storage report.
- **Security crate**: per-run tokens, constant-time comparison, AES-256-GCM sealing primitive, SSRF-aware URL validation with DNS resolution and guarded redirects, capped response fetching, path confinement, filename sanitization.
- **Secrets at rest**: Direct URL provider HTTP `headers[].value` entries are sealed with AES-256-GCM using `<data>/secret.key` (created on first start, `0600` on Unix) before SQLite persistence (`valueSealed`), decrypted only for the authenticated local API, provider validation, stream resolution and mpv header forwarding.
- **React frontend** (Vite + TypeScript): Home, Discover, Movies, Series, Anime, Search, Details (movie/series, seasons/episodes, source picker, collection modal), full-screen Player with controls overlay and stats panel, Library, Add-ons store, Settings (General, Playback, Streaming with provider manager, Add-ons, Appearance, Storage, Privacy), TV mode with D-pad spatial navigation and `?tv=1`.
- **Tauri 2 desktop shell**: pre-bound loopback listener, dedicated async runtime thread, `api_bootstrap` and `app_version` commands, waiting for core readiness, graceful player/torrent teardown on exit.
- **Developer tooling**: standalone backend with `dev-port`/`dev-token` discovery files, Vite dev bootstrap middleware, UI audit, E2E playback flow and interactive UI Playwright scripts, `laflix-it` black-box API integration tests, icon generator, cross-platform setup/dev/build/test scripts, GitHub Actions CI workflow, issue/PR templates and Dependabot.

### Verified

- Cinemeta catalogs, metadata and search; OpenSubtitles v3 subtitle listing; Direct URL provider → mpv 0.42 HLS playback → pause/seek/volume/speed/resume → progress and history persistence.
- Live automatic subtitle pickup: preferred language `en` fetched from OpenSubtitles v3, converted to WebVTT and attached to mpv as a selected external track.
- Live public-domain torrent playback: magnet metadata resolved, single-file 1080p MP4 streamed through the localhost bridge into mpv (32.6% / 413 MB at ~33 MB/s, 10 peers, 0 B/s upload), clean stop, partial-file cleanup and progress/history persistence.
- Local Library provider matched movie and episode filenames through the API; 54-entry live add-on registry cached by the API.
- Tauri 2 desktop shell built with `cargo build -p laflix-desktop` and launched on Windows: window rendered the onboarding UI and called the local API through `api_bootstrap`.
- UI audit (15 page targets, zero console errors) and interactive UI flow (add-on install/remove, settings persistence, search, collections, TV D-pad focus) passed.
- 304 Rust tests (300+ unit/integration, including `laflix-it` API flow tests) and 37 Vitest tests; `tsc --noEmit` and `vite build` clean.

### Known limitations

- No bundled content; mpv must be installed separately (0.37+ recommended).
- `.torrent` file URLs are not supported (magnet / info hash only).
- External and YouTube (`ytId`) sources are listed as External and cannot be played inside LAFLIX.
- WatchHub results depend on region and may return none.
- Single local profile; interface copy is English only.
- Add-on timeout and local-network permission changes apply after a restart.
- Direct URL provider headers are sealed at rest and forwarded to mpv; other config JSON (add-on `config`, settings, non-header provider fields) is still plaintext.
- Android TV shell is a source scaffold and has not been compiled or tested.
