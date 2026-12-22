# LAFLIX Architecture

This document describes how LAFLIX is put together: the Rust workspace, the local API, storage, the frontend, and the Tauri desktop shell. It reflects the code in this repository at version 0.1.0.

Related documents: [`API.md`](API.md) · [`ADDONS.md`](ADDONS.md) · [`PROVIDERS.md`](PROVIDERS.md) · [`PLAYBACK.md`](PLAYBACK.md) · [`SECURITY.md`](SECURITY.md) · [`INTERNAL_CONTRACTS.md`](INTERNAL_CONTRACTS.md)

## System overview

```mermaid
flowchart LR
    subgraph Shells["Shells"]
        T["Tauri 2 desktop<br/>laflix-desktop / laflix"]
        W["Browser + Vite<br/>(dev or static hosting)"]
        A["Android TV scaffold<br/>apps/android"]
    end

    subgraph FE["frontend/ — React + TypeScript + Vite"]
        APIJS["lib/api.ts<br/>bootstrap + fetch + bearer"]
        PAGES["pages/* · components/*<br/>hooks/* · stores/uiStore.ts"]
    end

    subgraph BE["Rust core (in-process in Tauri)"]
        AX["laflix-api<br/>Axum on 127.0.0.1"]
        META["laflix-metadata"]
        ADD["laflix-addons"]
        PROV["laflix-providers"]
        RES["laflix-resolver"]
        TOR["laflix-torrent"]
        PLY["laflix-player"]
        SUB["laflix-subtitles"]
        DB["laflix-database"]
        SEC["laflix-security"]
        CORE["laflix-core"]
    end

    T -->|"WebView"| FE
    W --> FE
    A -->|"WebViewAssetLoader"| FE
    FE -->|"HTTP + Bearer"| AX
    AX --> META & PROV & RES & PLY & DB & SUB & SEC & TOR
    META --> ADD
    PROV --> ADD
    ADD --> SEC
    RES --> PROV
    ADD -->|"https"| EXT1["Add-on servers"]
    PROV -->|"https"| EXT2["Stream hosts"]
    TOR -->|"BitTorrent"| EXT3["Swarm (DHT / trackers)"]
    PLY -->|"JSON IPC"| MPV["mpv process"]
    DB --> SQL[("SQLite")]
```

At runtime there are up to three kinds of processes:

1. **The host** — either `laflix` (Tauri desktop shell) or `laflix-server` (standalone API for development). The Tauri shell embeds the entire Rust core and a Tokio runtime inside the desktop process.
2. **The UI** — a WebView (Tauri, Android) or a browser tab (Vite dev server or static hosting).
3. **mpv** — one child process per playback session, spawned by `laflix-player`.

## Workspace crates

| Crate | Path | Responsibility |
| --- | --- | --- |
| `laflix-core` | `crates/laflix-core` | Domain models (`MediaSummary`, `MetaDetail`, `CatalogPage`, `StreamCandidate`, `Settings`, `HomeConfig`, `ProviderRecord`, `PlayerState`, `PlaybackProgress`, `Collection`, `BackupPayload`, `StorageReport`, …), `LaflixError` with HTTP status/code mapping, `AppPaths` filesystem layout, default homepage composition. No I/O beyond path resolution. |
| `laflix-security` | `crates/laflix-security` | 64-hex per-run token generation, constant-time comparison, AES-256-GCM seal/open + key file handling, `UrlPolicy` SSRF validation (syntactic + DNS-aware), guarded `reqwest` client builder with redirect re-validation, `fetch_limited_bytes` capped reader, `ensure_within_root` path confinement, `sanitize_filename`. |
| `laflix-database` | `crates/laflix-database` | SQLite access via SQLx: migrations from `migrations/`, settings, home config, add-ons, providers, watchlist, favorites, progress, history, search history, collections, metadata cache, backup export/import, storage report. Profile-scoped tables use the seeded `default` profile. |
| `laflix-addons` | `crates/laflix-addons` | Stremio-compatible protocol: URL normalization, manifest fetch/parse/validate/sanitize, resource URL building, `StremioClient` (manifest, catalog, meta, streams, subtitles, `addon_catalog`, live `registry`), `AddonManager` (install/remove/update/enable/health, in-memory cache), `AddonStore` trait, `MemoryAddonStore`. |
| `laflix-metadata` | `crates/laflix-metadata` | `MetadataEngine` over operational add-ons: catalog definitions, catalog pages with extras and `skip`, detail fetch and cross-add-on fallback merge, multi-add-on search, discover filtering; `MetadataCache` trait with `NoopCache` and `MemoryCache`. |
| `laflix-subtitles` | `crates/laflix-subtitles` | Subtitle format detection, parsing and WebVTT conversion for SRT, WebVTT, ASS and SSA. 8 MiB input cap. |
| `laflix-providers` | `crates/laflix-providers` | `StreamProvider` trait, `ProviderRequest`, `AddonStreamsProvider` (one provider fanning out to all stream-capable add-ons), `DirectUrlProvider`, `LocalLibraryProvider`, Stremio stream normalization, `ProviderRegistry::build` / `build_provider`, language canonicalisation helpers, FNV short hashes. |
| `laflix-resolver` | `crates/laflix-resolver` | `Resolver::resolve` (concurrent provider fan-out) and `Resolver::finalize` (dedupe, engine compatibility, deterministic scoring, sorting, recommendation). |
| `laflix-torrent` | `crates/laflix-torrent` | `TorrentEngine` around one `librqbit::Session` plus a localhost Axum range bridge: magnet/info-hash identity, metadata-first selection, single-file download, download limiter, status snapshots, RFC 7233 range parsing, stop/cleanup. |
| `laflix-player` | `crates/laflix-player` | mpv binary discovery (`LAFLIX_MPV_PATH` → `PATH` → platform dirs), `--version` probe, `MpvEngine` process + JSON IPC client (Windows named pipe / Unix socket), spawn arguments, observed property state machine, commands, shutdown. |
| `laflix-api` | `crates/laflix-api` | `AppState` wiring, router, bearer-auth middleware, CORS, body limit, error envelope, all route handlers, `PlayerController` (session lifecycle, auto subtitles, progress/history persistence, mpv header forwarding, torrent/subtitle cleanup), database adapters, `secrets.rs` (AES-256-GCM sealing of DirectUrl provider headers), `webplayer.rs` (embedded FFmpeg-backed HLS player), 5-minute registry cache, `laflix-server` binary. |
| `laflix-desktop` | `apps/desktop/src-tauri` | Tauri 2 shell crate (lib `laflix_desktop_lib`, binary `laflix`): binds the listener, starts the core on a dedicated thread, exposes `api_bootstrap`/`app_version`, shuts down player and torrents on exit. |

### Dependency graph

```mermaid
flowchart BT
    core["laflix-core"]
    security["laflix-security"] --> core
    subtitles["laflix-subtitles"]
    torrent["laflix-torrent"] --> core
    player["laflix-player"] --> core
    addons["laflix-addons"] --> core
    addons --> security
    metadata["laflix-metadata"] --> core
    metadata --> addons
    providers["laflix-providers"] --> core
    providers --> addons
    resolver["laflix-resolver"] --> core
    resolver --> providers
    database["laflix-database"] --> core
    api["laflix-api"] --> core & security & subtitles & torrent & player & addons & metadata & providers & resolver & database
    desktop["laflix-desktop (Tauri)"] --> core & security & api
```

`laflix-core`, `laflix-security` and `laflix-subtitles` have no workspace dependencies; every other crate depends only on crates lower in this graph (plus external crates).

## Request flow

All frontend calls go through `frontend/src/lib/api.ts`, which resolves the bootstrap object once per page load, attaches `Authorization: Bearer <token>`, applies a timeout (30 s default; up to 60–90 s for slow metadata, playback start and registry calls), and converts failures into `ApiError(message, code, status)` from the `{ "error": { code, message, status } }` body.

### Metadata: catalogs, home, search, discover

```
React Query hook
  → GET /api/catalog/{type}/{id} | /api/home | /api/search | /api/discover | /api/meta/{type}/{id}
  → laflix-api route handler
  → MetadataEngine
      → AddonManager::list() filtered to enabled + network permission + not Unreachable
      → StremioClient → laflix-security guarded client (SSRF + cap + timeout)
      → normalize::* → laflix-core models
      → MetadataCache (SQLite cache_metadata, 6 h TTL) when cacheable/present
  → route enriches MediaSummary with inWatchlist / isFavorite / watched / progress
  → JSON response
```

- `Home` is composed server-side by `GET /api/home`: hero items from configured hero catalogs (default `movie/top` and `series/top`, up to 6), then rows from `HomeConfig` (`catalog`, `genre`, `continueWatching`, `watchlist`, `recentlyWatched`) evaluated concurrently. Failing rows/catalogs produce entries in `warnings` rather than failing the page.
- Catalog/search payloads from add-ons are untrusted JSON. Normalization upgrades `metahub.space` thumbnail size tokens, extracts years from `releaseInfo`, merges string/array fields, clamps list sizes and drops records without an id/name.
- Search selects the first search-capable catalog per add-on per type (preferring id `top`), queries up to 8 add-ons concurrently, applies genre/year/min-rating filters locally and returns both per-catalog `sections` and a merged `results` list deduped by `(id, type)` with the most complete record winning.
- Anime is not a native Stremio type on most metadata add-ons: `discover` and `search` map `type=anime` to `series` with an `Animation` genre (added when no genre filter is given).

### Streams

```
GET /api/streams/{type}/{id}?season=&episode=&episodeId=&title=&year=
  → optional meta lookup (failure tolerated; request fields fill gaps)
  → target id: episodeId, or `{base}:{season}:{episode}` for episodic types, else base id
  → ProviderRequest { media_type, media_id, title, year, season, episode, imdb_id }
  → db.list_providers() → ProviderRegistry::build(addons, records)
      = [AddonStreamsProvider] + enabled user providers sorted by priority DESC, id ASC
  → Resolver::resolve()
      = concurrent provider.resolve() with per-provider failure warnings
      → dedupe → compatibility vs engine capabilities → score → sort → recommended id
  → enrich media flags → StreamsResponse { media, episode, sources, providersQueried, warnings }
```

### Playback

See [`PLAYBACK.md`](PLAYBACK.md) for the full lifecycle. In short: `POST /api/play` takes the chosen `StreamCandidate` plus title/episode metadata and an optional `startPositionSeconds`. `PlayerController` stops any previous session, validates the target against the configured engines, starts a torrent if needed, optionally downloads/converts an automatic subtitle, spawns mpv, loads the URL and starts a watcher task that mirrors events into persisted progress and history.

### Subtitles

- `GET /api/subtitles/{type}/{id}` queries every enabled add-on that permits `subtitles` and whose manifest supports the target, concurrently with a 15 s per-add-on timeout; each add-on's tracks are flattened and returned.
- `POST /api/subtitles/convert` validates the URL with the configured URL policy (private network only when `allowLocalNetworkAddons` is on), fetches up to 8 MiB, detects the format and returns WebVTT plus cue count.

## Data storage

`AppPaths::resolve()` derives everything from two roots:

| Path | Default on Windows | Default on Linux | Default on macOS |
| --- | --- | --- | --- |
| `data_dir` | `%APPDATA%\LAFLIX` | `~/.local/share/LAFLIX` | `~/Library/Application Support/LAFLIX` |
| `cache_dir` | `%LOCALAPPDATA%\LAFLIX` | `~/.cache/LAFLIX` | `~/Library/Caches/LAFLIX` |

Overrides: `LAFLIX_DATA_DIR` (the whole data root) and `LAFLIX_CACHE_DIR` (the whole cache root). `AppPaths::ensure()` creates the directories on startup.

| Location | Contents |
| --- | --- |
| `<data>/laflix.db` | SQLite database (all persistent state). |
| `<data>/downloads/` | Default torrent download directory (overridable in Settings → Streaming). |
| `<data>/addons/` | Created per layout; reserved for per-add-on storage (no files written by 0.1.0). |
| `<data>/logs/` | Created per layout; logging currently goes to stdout/stderr via `tracing`, not to files. |
| `<data>/dev-port`, `<data>/dev-token` | Written by the standalone `laflix-server` binary only, for the Vite dev middleware; `0600` on Unix; removed on clean shutdown. The Tauri shell does not write them. |
| `<data>/secret.key` | AES-256-GCM sealing key (`laflix-security::load_or_create_key`), created on first start (`0600` on Unix). Used by `laflix-api/src/secrets.rs` to seal DirectUrl provider header values in SQLite (`valueSealed`) and to decrypt them for the authenticated API, provider validation, resolution and mpv header forwarding. Losing this file blanks stored provider headers (other data is unaffected). |
| `<cache>/subtitles/` | Auto-picked subtitle WebVTT files, named `<sanitized id>-<trackId>.vtt`. |
| `<cache>/images/` | Created per layout; image caching is left to the browser/WebView. |

### SQLite schema (`migrations/0001_init.sql`)

| Table | Purpose |
| --- | --- |
| `users`, `profiles` | Seeded with user `local` and profile `default`. All user-data tables are scoped by `profile_id`; only `default` is used. |
| `addons` | Installed add-on records: manifest JSON, URLs, enabled flag, status, health timestamps, permissions JSON, config JSON. |
| `providers` | User-configured providers: kind (`directUrl` / `localLibrary`), name, `config_json`, enabled, priority. |
| `watchlist`, `favorites` | Media saved by the user, keyed by `(profile_id, media_id, media_type)` with card metadata captured at add time. |
| `playback_progress` | Resume points: position/duration seconds, completed flag, episode info, updated timestamp. |
| `watch_history` | Append-only viewing history rows with timestamp, duration and completed flag. |
| `collections`, `collection_items` | Named collections with ordered captured card metadata. |
| `search_history` | Saved search queries per profile. |
| `settings` | JSON documents keyed by name: `app` (all settings) and `home_config` (Home composition). |
| `cache_metadata` | Metadata engine cache entries: key, JSON value, expiry, size. |

Migrations run automatically when `Database::connect` opens the pool (`sqlx::migrate!`). No destructive schema changes exist beyond the initial migration.

### Persistence behavior

- **Progress**: saved by the API's player watcher every 5 seconds while a session is active (position > 0), and on finalize (position ≥ 1 s or completed). The UI may also `PUT /api/progress` directly.
- **Completion**: at `playback.completedThreshold` percent (default 92, valid 80–99), or forced when playback ends with `reason=eof` in the final persist.
- **History**: one row appended per finalized session when `privacy.saveWatchHistory` is true and position ≥ 1 s. Rewatching appends another row.
- **Settings**: `PUT /api/settings` validates and normalises every field before saving. Torrent download limit is applied live to the running engine. Add-on timeout and local-network permission are read at startup only.
- **Data files / backups**: `GET /api/backup` exports a version-2 JSON snapshot: watchlist, favorites, progress, collections, watch history, search history, settings, installed add-ons and providers (provider header values decrypted from the local key). `POST /api/backup` validates settings/providers before mutating and merges (nothing is deleted; collections match by name; history de-duplicated; add-ons reloaded into the manager; providers re-sealed with the receiving device's `secret.key`). Version 1 files still import. This is the account-free cross-device sync path.

## Frontend structure

```
frontend/
├── index.html
├── vite.config.ts          Vite + Vitest config; dev bootstrap middleware
├── package.json            scripts: dev, build, preview, typecheck, test
├── scripts/
│   ├── ui-audit.mjs        screenshot + console-error audit across pages
│   └── e2e-flow.mjs        playback E2E flow (DirectUrl + mpv)
└── src/
    ├── App.tsx             Routes
    ├── main.tsx            QueryClient + Router bootstrap
    ├── index.css           Tailwind layers and design tokens
    ├── pages/              Home, Discover, Browse (movies/series/anime), Search,
    │                       Details, Player, Library, Addons, Settings, NotFound
    ├── components/
    │   ├── layout/         AppShell, TopNav
    │   ├── media/          Hero, MediaRow, MediaGrid, PosterCard, WideCard, ContinueCard, Artwork
    │   ├── discover/       CatalogBrowser, filters
    │   ├── details/        DetailsHero, DetailsSections, EpisodeList, CollectionModal
    │   ├── sources/        SourcePicker, SourceCard, sourceUtils (pickRecommendedSource, filter/sort)
    │   ├── player/         PlayerControls, PlayerMenus, PlayerSlider, PlayerStates, PlayerStatsPanel, PlayerTopBar, PlayerTorrentHud
    │   ├── library/        LibraryPosterGrid, HistoryList, CollectionsSection, modals, toolbar
    │   ├── addons/         install bar, installed cards, registry grid, configure modal, onboarding
    │   ├── settings/       General, Playback, Streaming, ProvidersPanel, ProviderEditorModal, Addons, Appearance, Storage, Privacy
    │   ├── search/         SearchBox
    │   ├── brand/          Logo (mark + wordmark)
    │   └── ui/             Button, Badge, Field, Modal, Tabs, Toggle, Toaster, States
    ├── hooks/              usePlayer, useSettings, useMediaActions, useSpatialNavigation, useDebounced, useScrolled
    ├── lib/                api.ts (bootstrap + typed endpoint client), utils.ts
    ├── stores/uiStore.ts   TV mode, appearance mirrors, toasts, search overlay
    └── types/api.ts        camelCase mirror of the Rust core models
```

- **Routing**: `/` Home, `/discover`, `/movies`, `/series`, `/anime`, `/search`, `/details/:type/:id`, `/library`, `/addons`, `/settings` render inside `AppShell` (TopNav, toaster, skip link, spatial navigation). `/player` renders full-screen outside the shell.
- **Server state**: TanStack Query with invalidation on library mutations (`useLibraryInvalidation`). **Client state**: Zustand `uiStore` for toast notifications, search overlay, and resolved TV/appearance state.
- **Design tokens**: dark surfaces (`ink` `#080808`), red accent (`#E50914` default, user-overridable in Appearance), Archivo display + Inter text via `@fontsource-variable`.
- **TV mode**: resolved from `?tv=1` / `?tv=0`, then the `appearance.tvMode` setting (`on`/`off`/`auto`), then a TV user-agent regex. In TV mode `useSpatialNavigation` handles arrows/Enter by moving DOM focus geometrically between visible interactive elements; Escape/GoBack navigates history unless a modal or text field is focused. Modals trap focus navigation via `data-modal-open`.

### Bootstrap resolution order

`resolveBootstrap()` in `frontend/src/lib/api.ts` tries, in order:

1. `window.__LAFLIX_BOOTSTRAP__` (`{ baseUrl, token }`) — for tests or custom embedding.
2. **Tauri**: `window.__TAURI_INTERNALS__.invoke('api_bootstrap')` → returns `{ baseUrl, token }` from the shell's managed `BootstrapInfo`.
3. **Android bridge (optional)**: `window.LaflixAndroid.getBootstrap()` → JSON string `{"baseUrl":"http://127.0.0.1:<port>","token":"..."}`, or `null` in which case `getLastError()` supplies a message and the client throws `ApiError(..., 'android_core_unavailable', 503)`. This bridge is defined by the source scaffold in `apps/android/` and is not yet functional in a shipped Android build.
4. **Build-time env**: `VITE_LAFLIX_API_URL` + `VITE_LAFLIX_TOKEN` for static hosting against a backend you run.
5. **Dev middleware**: `GET /__laflix/bootstrap` served by Vite's `laflixDevBootstrap` plugin. It reads `dev-port` and `dev-token` from `LAFLIX_DATA_DIR` or `<repo>/.laflix-dev`, validates the port/token shape and returns the bootstrap object or a `503` with `{ error: { code: 'api_not_running', message, detail } }`.

The resolved bootstrap is cached for the life of the page; failures clear the cache so a reload/retry can succeed once the backend is up.

## Tauri desktop shell startup sequence

Source: `apps/desktop/src-tauri/src/lib.rs`. Config: `tauri.conf.json` (window 1440×900, min 1024×680, `#080808` background, CSP limiting `connect-src` to self/ipc/loopback).

1. Initialise `tracing_subscriber` with `RUST_LOG` or default `info,laflix_api=info`.
2. Resolve `AppPaths` and create directories; exit 1 on failure.
3. **Pre-bind the API listener synchronously** with `std::net::TcpListener::bind(("127.0.0.1", 0))`, set non-blocking, read the assigned port. This guarantees the port is known before the webview loads and avoids a race between window load and server start.
4. Generate the per-run bearer token (`laflix_security::generate_token`, 32 random bytes hex-encoded) and build `BootstrapInfo { base_url, token }`, registered as Tauri managed state.
5. Spawn a dedicated OS thread named `laflix-core`. On it:
   - build a multi-thread Tokio runtime,
   - `AppState::initialize(paths, token)` (database, add-on manager, metadata engine, torrent engine, mpv discovery, background health checks),
   - adopt the std listener via `tokio::net::TcpListener::from_std`,
   - spawn `laflix_api::serve(state, listener, pending())`,
   - report `Result<AppState, String>` back over an `mpsc` channel.
   The thread then `mem::forget`s the runtime (kept alive for the process lifetime) and parks forever.
6. Build the Tauri app with commands `api_bootstrap` (returns the managed `BootstrapInfo`) and `app_version` (returns `laflix_api::VERSION`), and a `setup` hook that waits up to **45 seconds** on the ready channel. On success the `AppState` is stored in a `Mutex<Option<AppState>>`; on error or timeout the app exits with code 1.
7. `app.run(...)` handles `RunEvent::Exit`: take the `AppState` and run, with 4-second timeouts each, `player.shutdown()` (persists progress, stops mpv, stops active torrent with cleanup) and `torrent.stop_all(true)`.

The Linux desktop build links against WebKitGTK; see the Tauri prerequisites. The `laflix-desktop` crate embeds `frontend/dist` at compile time via `tauri::generate_context!()`, so a frontend build must exist before compiling it (CI and the build scripts handle this).

## Standalone server (`laflix-server`)

Source: `crates/laflix-api/src/bin/laflix-server.rs`. Used for development, headless testing and non-Tauri setups.

1. Initialise tracing with default `info,laflix_api=debug`.
2. Resolve paths, ensure directories, generate a token, initialise `AppState`.
3. Read `LAFLIX_PORT` (default `0`), bind `127.0.0.1:<port>`.
4. Write `<data>/dev-port` and `<data>/dev-token` (`0600` on Unix) atomically enough for the Vite middleware; log the URL and print `LAFLIX backend ready: http://127.0.0.1:<port> (token in dev-token)`.
5. Serve until Ctrl+C (or `SIGTERM` on Unix). After shutdown, stop the player and all torrents (5 s timeout each) and remove the discovery files.

## Extractors and shared state

- `AppState` holds `db`, `paths`, `addons`, `metadata`, `torrent: Option<TorrentEngine>`, `player: PlayerController`, `token`, `started_at`, `addonTimeoutSecs`, and the live registry cache.
- `require_auth` middleware wraps every `/api/*` route except `/api/health`; it reads `Authorization: Bearer …` and compares with `constant_time_eq`.
- `RequestBodyLimitLayer` caps request bodies at **8 MiB** for all routes.
- `CorsLayer` allows exactly `http://127.0.0.1:5173`, `http://localhost:5173`, `http://127.0.0.1:4173`, `http://localhost:4173`, `tauri://localhost`, `http://tauri.localhost`, `https://tauri.localhost`; methods GET/POST/PUT/PATCH/DELETE/OPTIONS; headers Authorization/Content-Type/Accept; preflight max-age 3600 s.
- `AppState::initialize` starts a background add-on health-check task when `addons.autoCheckUpdates` is true: it sleeps `max(5, healthCheckIntervalMinutes)` minutes, then checks all enabled add-ons (if any) and repeats. The first check happens after one interval.

## Android TV integration (optional shell)

The frontend already supports TV mode (see above). `apps/android/` contains a Kotlin WebView scaffold that:

- serves the built frontend from `https://appassets.androidplatform.net/assets/www/` through `WebViewAssetLoader` (so the Vite build needs `--base ./`),
- loads `…/index.html?tv=1`,
- injects a `LaflixAndroid` JavaScript interface whose `getBootstrap()` is expected to start a native Rust core over JNI and return `{"baseUrl","token"}`.

The scaffold is **source only** and has not been compiled or tested. See [`ANDROID_TV.md`](ANDROID_TV.md).


## Embedded playback pipeline (default)

The default player runs inside the webview: `WebPlayerPage.tsx` renders an HTML5 `<video>` and `hls.js` attaches to local event-HLS playlists produced by the Rust `WebPlayer` (`crates/laflix-api/src/webplayer.rs`).

1. `POST /api/webplayer/start` resolves the source (HTTP/HLS/DASH URL, local file, or a torrent bridge URL after `librqbit` metadata/selection).
2. HTTP(S) URLs ending in `.mp4/.webm/.m4v/.mov/.ogv` are played directly by `<video>` with no FFmpeg process.
3. Every other source is probed by FFprobe (`duration`, video codec, all audio streams) and handed to FFmpeg, which writes `index.m3u8` + MPEG-TS segments into `<cache>/hls/<session>/e<epoch>/` (H.264/AAC copied, other codecs transcoded to H.264/AAC).
4. `GET /api/webplayer/hls/{sessionId}/e{epoch}/{file}` serves the playlist/segments only to requests carrying the per-run bearer token.
5. Seeking outside the current window or switching audio tracks starts a fresh FFmpeg epoch at the new position/stream; the frontend reattaches hls.js at `video.currentTime = 0` with `startOffsetSeconds` mapped to the absolute timeline. Speeds up to 16× use the element's native `playbackRate`; speeds above 16× (25×/50× presets) start a turbo epoch where FFmpeg bakes the multiplier in (`setpts=PTS/N,fps=25`, `atempo=N`, 2 s segments, `streamSpeed = N`), and source time is `startOffsetSeconds + currentTime × streamSpeed`.
6. Stop or route exit kills FFmpeg, stops the torrent (if any), removes the session's HLS directory, saves progress (`PUT /api/progress`) and appends history (`POST /api/history`).

The mpv-based `PlayerController` remains in `crates/laflix-api/src/player.rs` and is selected when `playback.playerEngine` is `mpv` (or as the `auto` fallback).
