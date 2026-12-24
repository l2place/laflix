<p align="center">
  <img src="docs/assets/laflix-logo.svg" alt="LAFLIX" width="360">
</p>

<p align="center">
  <strong>Open-source cinematic streaming shell — bring your own sources.</strong><br>
  Rust core · Local-first SQLite library · Stremio-compatible add-ons · embedded in-window player · Tauri 2 desktop shell
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-E50914.svg"></a>
  <img alt="Rust 1.80+" src="https://img.shields.io/badge/rust-1.80%2B-orange.svg">
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-24C8DB.svg">
  <img alt="Platforms" src="https://img.shields.io/badge/desktop-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-lightgrey.svg">
  <a href="docs/IMPLEMENTATION_STATUS.md"><img alt="Status" src="https://img.shields.io/badge/status-0.1.0%20%C2%B7%20early-E50914.svg"></a>
</p>

---

## What is LAFLIX

LAFLIX is an open-source, local-first media streaming application. It is a **shell, not a content service**: it ships with **no bundled movies, series, channels, links, or credentials**. You point it at sources you already have or are entitled to use, and LAFLIX gives them a single cinematic interface and a real playback pipeline.

- **Metadata and catalogs** come from Stremio-compatible add-ons you install (for example the Cinemeta catalog and metadata add-on).
- **Streams** come from installed add-ons that expose a `stream` resource, from **Direct URL** providers you configure, or from **Local Library** folders scanned on your machine.
- **Playback** runs **inside the app window** by default: the embedded player plays direct MP4/WebM URLs natively and uses a local FFmpeg-backed HLS stream (with hls.js) for HLS, DASH, MKV/HEVC files, torrents and local media. An optional external [mpv](https://mpv.io/) engine (JSON IPC) can be selected in Settings → Playback. Neither FFmpeg nor mpv is bundled.
- **Everything is stored locally** in a single SQLite database under your OS user profile. There is no account system and **no telemetry**.

Under the hood it is a real Rust workspace (11 library crates, an integration-test crate and the Tauri 2 desktop shell) serving a local Axum API on `127.0.0.1` with a per-run bearer token, wrapped by a React + TypeScript interface.

### Honest scope and current limitations

- **No content is included.** A fresh install shows an onboarding screen until you install a metadata add-on.
- **FFmpeg/FFprobe are required for embedded playback of HLS/DASH/MKV/torrents/local files** (direct MP4/WebM plays natively without it). The Windows setup automatically downloads FFmpeg/FFprobe into `%LOCALAPPDATA%\LAFLIX\ffmpeg\bin` when no existing pair is found. Without FFmpeg the player shows an honest error and points to Settings; mpv is optional and only used when you switch Player engine to mpv.
- **Uploads are disabled everywhere.** Torrent streaming is compiled with librqbit's `disable-upload` feature and the session is created with uploads disabled; LAFLIX never seeds.
- **`.torrent` file URLs are not supported** — magnets and info hashes only.
- **External / YouTube (`ytId`) sources are listed as External** and cannot be played inside LAFLIX.
- **WatchHub results depend on your region** and may legitimately return nothing.
- **One local profile.** The schema is profile-scoped, but only the seeded `default` profile is used.
- **Interface copy ships in English.** The interface-language setting is forwarded to metadata requests where supported, but does not translate the UI.
- **Some settings apply after a restart** — the add-on timeout and the "allow local-network add-ons" switch are baked into the HTTP client at startup.
- **The Android TV shell is source-only.** The TV frontend is complete, but the native Android wrapper is a scaffold under [`apps/android/`](apps/android/) and has not been compiled or tested yet.

See [`docs/IMPLEMENTATION_STATUS.md`](docs/IMPLEMENTATION_STATUS.md) for the full, itemized status.

---

## Screenshots

| Home | Discover |
| --- | --- |
| ![Home](docs/assets/screenshots/home.png) | ![Discover](docs/assets/screenshots/discover.png) |

| Details | Source picker |
| --- | --- |
| ![Details](docs/assets/screenshots/details-movie.png) | ![Source picker](docs/assets/screenshots/source-picker.png) |

| Player controls | Add-ons |
| --- | --- |
| ![Player](docs/assets/screenshots/player.png) | ![Add-ons](docs/assets/screenshots/add-ons.png) |

| Settings |
| --- |
| ![Settings](docs/assets/screenshots/settings.png) |

---

## Feature highlights

- **Cinematic UI** — dark two-tone theme (`#080808` ink, red `#E50914` accent), heavy display typography, hero backdrop, poster and wide rows, responsive layout, reduced-motion option and custom accent colour.
- **Metadata & catalogs via add-ons** — Stremio-compatible manifest, catalog, meta, stream, subtitles and `addon_catalog` resources. Catalogs, search, discover filters and homepage rows are generated dynamically from whatever the enabled add-ons expose.
- **Source resolver** — queries every provider concurrently, deduplicates, checks compatibility against the local engines, scores deterministically (availability, compatibility, source-type preference, quality, language, seeders, size, subtitles) and only recommends sources that are actually playable.
- **Built-in torrent streaming (no upload)** — DHT-enabled librqbit session, metadata-first file selection, single-file streaming over a localhost-only HTTP range bridge protected by a per-torrent random capability token. Download speed cap is honoured; uploads are always zero.
- **Embedded in-window player (default)** — plays inside the same LAFLIX window with a custom cinematic control surface: cancel a slow/pending start to pick another source, seek bar with a hover time bubble, configurable skip (default ±10 s, Shift ±30 s — change both in Settings → Playback), play/pause, volume slider + mute, playback speed (0.5×–16× natively in the webview, plus 25×/50× FFmpeg time-compressed turbo playback), audio-track (dub) switching, subtitles (external add-on tracks converted to WebVTT and overlaid, with **automatic audio-matched timing sync** plus manual −5/−0.5/+0.5/+5 s nudge and Reset controls), resume, fullscreen, keyboard shortcuts and a live stats panel. Direct MP4/WebM/OGV URLs play natively via HTML5 `<video>`; HLS, DASH, MKV/HEVC, local files and torrents go through FFmpeg into a local event-HLS playlist served by the authenticated API. Seeking/audio switches and native↔turbo speed changes restart FFmpeg at the target offset in a new epoch; temporary segments are cleaned on stop.
- **Torrent HUD** — the embedded player shows seeders from the chosen source plus live peers, download speed, progress and `↑ 0 B/s` while streaming a torrent. It fades away with the auto-hiding player controls and returns on mouse move.
- **mpv playback (optional external engine)** — dedicated IPC endpoint per session (Windows named pipe / Unix socket), real seek, volume, mute, speed, fullscreen, audio/subtitle track switching, aspect ratio override, stats overlay, resume position and clean teardown.
- **Subtitles** — subtitle add-ons (OpenSubtitles v3-style) are queried with video hints; tracks can be converted to WebVTT. When a preferred subtitle language is configured, the best matching track is fetched, converted and injected into mpv automatically.
- **Library & collections** — watchlist, favorites, in-progress, completed, recently watched history, search history with suggestions, and user collections with captured card metadata.
- **Add-on store** — installed list, live registry browser (curated verified URLs plus `addon_catalog` listings from installed add-ons, each verified live), install by URL, enable/disable, permission toggles per resource, configuration fields and health checks with latency.
- **Settings & data sync** — general, playback, streaming (including provider manager), add-ons, appearance, storage (cache clear, **Data & sync**: export/import one JSON data file with progress, history, watchlist, favorites, collections, settings, add-ons and providers — no account or cloud) and privacy (clear viewing activity, reset local data).
- **TV mode** — 10-foot layout, D-pad spatial navigation, focus handling and TV user-agent detection. Enable explicitly with `?tv=1` or Appearance → TV mode. The Android TV wrapper lives under `apps/android/` (scaffold, not yet built).

---

## Architecture

```mermaid
flowchart TB
    subgraph Clients["Clients"]
        Tauri["Tauri 2 desktop shell<br/>apps/desktop/src-tauri<br/>(laflix-desktop, binary: laflix)"]
        Android["Android TV shell (scaffold)<br/>apps/android<br/>WebView + LaflixAndroid bridge"]
        Browser["Browser (dev / static hosting)<br/>Vite dev server :5173"]
    end

    UI["React 18 + TypeScript + Vite frontend<br/>TanStack Query · Zustand · Tailwind · framer-motion"]
    API["Local Axum API (127.0.0.1, ephemeral port)<br/>Authorization: Bearer <per-run token> · CORS allowlist · 8 MiB body limit"]

    subgraph Core["Rust workspace"]
        Addons["laflix-addons<br/>Stremio client · manager · live registry"]
        Metadata["laflix-metadata<br/>catalogs · meta · search · discover"]
        Providers["laflix-providers<br/>add-on streams · DirectUrl · LocalLibrary"]
        Resolver["laflix-resolver<br/>dedupe · compatibility · scoring"]
        Torrent["laflix-torrent<br/>librqbit session + localhost range bridge"]
        Player["laflix-player<br/>mpv discovery + JSON IPC engine"]
        Subtitles["laflix-subtitles<br/>SRT/VTT/ASS/SSA → WebVTT"]
        Database["laflix-database<br/>SQLite (sqlx) · library · cache · backup"]
        Security["laflix-security<br/>token · SSRF guard · capped HTTP · AES-256-GCM primitive"]
        CoreCrate["laflix-core<br/>models · AppPaths · errors · Settings"]
    end

    SQLite[("laflix.db<br/>SQLite")]
    Mvp[("mpv process<br/>(user-installed)")]
    Net[("User-configured add-ons<br/>and stream hosts")]

    Tauri -->|"invoke api_bootstrap"| API
    Android -->|"JNI → embedded core (planned)"| API
    Browser -->|"dev middleware /__laflix/bootstrap"| API
    Tauri --> UI
    Android --> UI
    Browser --> UI
    UI -->|"fetch /api/* + Bearer token"| API

    API --> Metadata
    API --> Providers
    API --> Resolver
    API --> Torrent
    API --> Player
    API --> Database
    API --> Subtitles
    Metadata --> Addons
    Providers --> Addons
    Addons --> Security
    API --> Security
    Database --> SQLite
    Player --> Mvp
    Torrent --> Net
    Addons --> Net
    Core --> CoreCrate
```

In the default embedded mode there is no external player process: the **Tauri shell** hosts the Rust core/API in-process and the webview plays video itself (hls.js + FFmpeg child processes only for transcoded streams). A separate **mpv child process** is spawned per session only when you select the external mpv engine. In standalone development the same core runs as `laflix-server` plus the Vite dev server.

Deep-dives:

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — crate responsibilities, dependency graph, request flows, Tauri startup, bootstrap resolution.
- [`docs/API.md`](docs/API.md) — every HTTP endpoint.
- [`docs/ADDONS.md`](docs/ADDONS.md), [`docs/PROVIDERS.md`](docs/PROVIDERS.md), [`docs/PLAYBACK.md`](docs/PLAYBACK.md), [`docs/SECURITY.md`](docs/SECURITY.md).

---

## Tech stack

| Layer | Technology |
| --- | --- |
| Core / API | Rust 2021 edition (verified on Rust 1.100.1), Tokio, Axum 0.8, tower-http, serde |
| Storage | SQLite via SQLx 0.8 (migrations in `migrations/`) |
| HTTP client / security | reqwest 0.12 (rustls), ring 0.17, url |
| Torrents | librqbit 9.1 (`default-features = false`, features `rust-tls`, `disable-upload`) |
| Playback | Embedded HTML5 `<video>` + hls.js + FFmpeg-backed local HLS (default) · mpv JSON IPC (optional external engine) |
| Desktop shell | Tauri 2 (`apps/desktop/src-tauri`, crate `laflix-desktop`, binary `laflix`) |
| Frontend | React 18, TypeScript ~5.7, Vite 6, TanStack Query 5, Zustand 5, React Router 6, Tailwind CSS 3, framer-motion, lucide-react, Archivo + Inter variable fonts |
| Tests | `cargo test` (workspace), Vitest + Testing Library, Playwright-core audit scripts |
| Android (scaffold) | Kotlin, AndroidX WebKit `WebViewAssetLoader` |

---

## Requirements

- **Rust** stable 1.80+ (via [rustup](https://rustup.rs/)); the workspace is tested on Rust 1.100.1.
- **Node.js 20+** and **npm** (tested with Node 24).
- **Desktop build prerequisites** for Tauri 2 — see the official [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/):
  - Windows: Microsoft C++ Build Tools + WebView2 (WebView2 ships with Windows 10/11).
  - macOS: Xcode Command Line Tools.
  - Linux: `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`, `libssl-dev`, `libayatana-appindicator3-dev`, `build-essential`.
- **FFmpeg + FFprobe** — required for embedded playback of HLS, DASH, MKV/HEVC, torrents and local files. The Windows installer installs them automatically to `%LOCALAPPDATA%\LAFLIX\ffmpeg\bin` if missing (about 120 MB download). LAFLIX also looks on `PATH`, common install folders, or `LAFLIX_FFMPEG_PATH` / `LAFLIX_FFPROBE_PATH`. Direct MP4/WebM URLs play natively without FFmpeg.
- **mpv 0.37+** — optional; only needed if you select the external mpv engine in Settings → Playback. Install it from [mpv.io](https://mpv.io/installation/). LAFLIX never downloads or installs mpv for you.
- Platform build tools (a C compiler/linker) for Rust crates.

---

## Quick start

Clone the repository and run the setup script for your shell.

**Windows (PowerShell 5.1+):**

```powershell
./scripts/setup.ps1
./scripts/dev.ps1
```

**Linux / macOS:**

```bash
./scripts/setup.sh
./scripts/dev.sh
```

`setup` checks for `rustc`, `cargo`, Node 20+ and npm, then runs `npm --prefix frontend install`. `dev` starts the standalone API and the Vite dev server together (API data directory defaults to `<repo>/.laflix-dev`), waits until the API has written its port/token files, and prints the URLs. Press `Ctrl+C` to stop both.

### Run the pieces manually

```bash
# Terminal 1 — standalone local API
cargo run -p laflix-api --bin laflix-server

# Terminal 2 — frontend dev server
npm --prefix frontend run dev
```

By default the standalone API writes `dev-port` and `dev-token` into its data directory. The Vite dev middleware reads them from `<repo>/.laflix-dev` unless `LAFLIX_DATA_DIR` is set — so either use `scripts/dev.*` (which sets it), set `LAFLIX_DATA_DIR` yourself to the data directory the API is using, or start the API with `LAFLIX_DATA_DIR=<repo>/.laflix-dev`.

Open <http://127.0.0.1:5173>.

### Run the desktop shell (Tauri)

```bash
cd apps/desktop
npx @tauri-apps/cli@2 dev
```

`tauri.conf.json` starts the Vite dev server itself (`npm --prefix ../../../frontend run dev`) and loads `http://127.0.0.1:5173`. In this mode the Rust API runs inside the Tauri process on an ephemeral loopback port; the webview obtains the base URL and bearer token through the `api_bootstrap` Tauri command. No `dev-port` files are needed.

### First-run guide

1. **Install a metadata add-on.** Open **Add-ons → Browse** and install **Cinemeta** (the curated registry lists `https://v3-cinemeta.strem.io/manifest.json`), or paste a manifest URL. Cinemeta supplies catalogs, metadata and search.
2. **Browse.** Home, Discover, Movies, Series, Anime and Search populate from enabled add-ons. With no catalogs installed, Home shows onboarding.
3. **FFmpeg is installed automatically on Windows.** The setup file downloads the FFmpeg/FFprobe media engine (about 120 MB) into `%LOCALAPPDATA%\LAFLIX\ffmpeg\bin` when no existing pair is found — no separate install needed. The finish screen also offers to auto-install the **Torrentio** add-on (https://torrentio.org) on first launch. Manual installs still work (`winget install Gyan.FFmpeg`, `brew install ffmpeg`, `apt install ffmpeg`); mpv is optional and only needed for the external mpv engine. Restart LAFLIX after changing either.
4. **Add sources.** Either install a stream-capable add-on, add a **Direct URL** provider, or add a **Local Library** folder under **Settings → Streaming → Providers**.
5. **Play.** Open a title → **Play** → pick a source in the source picker. The embedded player opens in the same window with full controls, and progress is saved every 5 seconds and when playback ends or stops. (If Player engine is set to mpv, playback opens in the separate mpv window instead.)

---

## Building desktop bundles

```bash
# 1. Build the frontend into frontend/dist (also a compile-time input for Tauri)
npm --prefix frontend run build

# 2. Build the desktop crate (debug/release binary without installers)
cargo build --release -p laflix-desktop

# 3. Build installers/bundles (NSIS/MSI on Windows, .app/.dmg on macOS, .deb/.rpm/.AppImage on Linux)
cd apps/desktop
npx @tauri-apps/cli@2 build
```

Or use `./scripts/build.ps1` / `./scripts/build.sh` (add `-Bundle` / `--bundle` to also run the Tauri bundler). Bundle targets are configured in `apps/desktop/src-tauri/tauri.conf.json` (`targets: "all"`).

> The `laflix-desktop` crate embeds `frontend/dist` through `tauri::generate_context!()`, so the frontend must be built before `cargo check -p laflix-desktop`, `cargo build -p laflix-desktop`, or `cargo test --workspace` includes it.

---

## Environment variables

| Variable | Read by | Default | Purpose |
| --- | --- | --- | --- |
| `LAFLIX_DATA_DIR` | Core (`AppPaths::resolve`), standalone server, Vite dev middleware | OS data dir + `LAFLIX` (`%APPDATA%\LAFLIX`, `~/.local/share/LAFLIX`, `~/Library/Application Support/LAFLIX`) | Root for `laflix.db`, `downloads/`, `addons/`, `logs/`, `dev-port`, `dev-token`. Overrides the whole data root. |
| `LAFLIX_CACHE_DIR` | Core (`AppPaths::resolve`) | OS cache dir + `LAFLIX` (`%LOCALAPPDATA%\LAFLIX`, `~/.cache/LAFLIX`, `~/Library/Caches/LAFLIX`) | Root for `subtitles/` (auto-caption WebVTT cache) and `images/`. |
| `LAFLIX_PORT` | Standalone `laflix-server` only | `0` (OS picks a free port) | Loopback port to bind (`127.0.0.1`). Invalid values fall back to `0`. The Tauri shell always binds an ephemeral port itself. |
| `LAFLIX_MPV_PATH` | `laflix-player::discover_mpv` at API startup | unset | Explicit path to the mpv executable. Quotes and surrounding whitespace are trimmed; must be an existing executable file. Restart required. |
| `LAFLIX_FFMPEG_PATH` | Embedded player at API startup | unset | Explicit path to the ffmpeg executable. Its sibling `ffprobe` (or `LAFLIX_FFPROBE_PATH` / `PATH`) is used for stream probing. Restart required. |
| `LAFLIX_FFPROBE_PATH` | Embedded player at API startup | unset | Explicit path to the ffprobe executable. |
| `RUST_LOG` | `tracing_subscriber` in both binaries | standalone: `info,laflix_api=debug`; desktop: `info,laflix_api=info` | `EnvFilter` directives for logs. |
| `VITE_LAFLIX_API_URL` | Frontend build/dev | unset | Base URL of a LAFLIX API for static hosting (paired with `VITE_LAFLIX_TOKEN`). Requires a backend whose token you control. |
| `VITE_LAFLIX_TOKEN` | Frontend build/dev | unset | Bearer token for the above. |

Testing-related variables (`CHROME_PATH`, `LAFLIX_AUDIT_TARGETS`, `LAFLIX_DEV_DIR`) are documented in [`docs/TESTING.md`](docs/TESTING.md).

---

## Testing

```bash
# Rust: all library crates and integration tests (excludes the Tauri shell, which needs frontend/dist)
cargo test --workspace --exclude laflix-desktop

# Individual crates
cargo test -p laflix-security -p laflix-resolver -p laflix-torrent

# Frontend
npm --prefix frontend run typecheck
npm --prefix frontend test

# Visual/console audit (requires API + Vite running, plus a Chromium/Playwright browser)
cd frontend
node scripts/ui-audit.mjs

# End-to-end mpv playback flow (requires API + Vite + mpv + a DirectUrl provider for tt0816692)
cd frontend && node scripts/e2e-flow.mjs

# End-to-end embedded in-window player (requires API + Vite + FFmpeg + Chrome; local MKV fixture is generated)
cd frontend && node scripts/e2e-webplayer.mjs        # add LAFLIX_E2E_TORRENT=1 for the live torrent + HUD check
```

Current coverage: **300+ Rust tests** (321 unit/integration tests across the workspace) plus **40 Vitest tests** in `frontend/src/test/`. The Playwright scripts (`ui-audit.mjs`, `e2e-ui.mjs`, `e2e-flow.mjs`, `e2e-webplayer.mjs`) verified rendering and playback live on the development machine: embedded in-window HLS/MKV/direct-MP4/torrent playback, mpv HLS playback, progress and history persistence, UI interactions, and zero console errors on all audited pages. They are not part of `cargo test` or Vitest and require a running stack.

Details, per-script environment variables and what was verified live versus unit-tested: [`docs/TESTING.md`](docs/TESTING.md).

---

## Security summary

- **Loopback-only API.** The API binds `127.0.0.1` only. The Tauri shell pre-binds an ephemeral port before the webview loads; the standalone server writes its port and token to private files for the Vite dev middleware.
- **Per-run bearer token.** Every `/api/*` route except `GET /api/health` requires `Authorization: Bearer <token>`, compared in constant time. Tokens are 32 random bytes (64 hex characters) from `ring::SystemRandom`.
- **CORS allowlist.** Only the Vite dev/preview origins and Tauri origins are allowed.
- **SSRF guard.** Add-on and subtitle fetches go through `laflix-security`, which rejects private, loopback, link-local, CGNAT, multicast and local-hostname targets after DNS resolution unless the user enables **Allow local-network add-ons** (read at startup). Redirects are re-validated per hop (max 5, no HTTPS→HTTP downgrade). Every response is read with a hard byte cap.
- **Add-ons are data, not code.** Only JSON is consumed; nothing from an add-on is executed. Manifests are validated; payloads are defensively normalized and list sizes clamped.
- **No torrent uploads.** Uploads are disabled at compile time and at session creation; the API forces the upload-cap setting to zero.
- **Torrent range bridge.** Bound to `127.0.0.1` on an ephemeral port; each stream URL carries a random 128-bit capability token compared in constant time; only `GET`/`HEAD` are served.
- **Filesystem confinement.** User-supplied relative paths are confined under their root and filenames are sanitized. Torrent cleanup only deletes files whose output folder is under the configured download directory.
- **Secrets at rest.** Direct-URL provider HTTP headers (for example `Authorization` tokens) are sealed with AES-256-GCM (`ring::aead`, fresh nonce per value, AAD-bound) before they are written to SQLite; `<data>/secret.key` is created on first start (`0600` on Unix). Sealed values are opened only for the authenticated local API, provider validation, stream resolution and mpv's `http-header-fields`. Other provider/add-on configuration is plaintext — do not put unrelated secrets there. See [`docs/SECURITY.md`](docs/SECURITY.md).

Report vulnerabilities per [`SECURITY.md`](SECURITY.md). Full threat model: [`docs/SECURITY.md`](docs/SECURITY.md).

---

## Implementation status

| Area | Status |
| --- | --- |
| Core models, paths, settings, error mapping | Implemented & verified |
| SQLite schema, library, collections, progress/history, data file export/import (v2) | Implemented & verified (single local profile) |
| Stremio add-on client, manager, permissions, health, live registry | Implemented; Cinemeta / OpenSubtitles v3 / WatchHub URLs live-verified, WatchHub results region-dependent |
| Metadata engine: catalogs, meta, search, discover, caching | Implemented & verified live with Cinemeta |
| Providers: add-on streams, DirectUrl, LocalLibrary | Implemented & verified (DirectUrl → mpv HLS live; LocalLibrary via API; decrypted provider headers forwarded to mpv) |
| Resolver scoring/compatibility/recommendation | Implemented (unit tested + exercised through the live API) |
| Torrent streaming (librqbit, range bridge, no uploads) | Implemented & verified live against a public-domain swarm (metadata, sequential streaming in mpv, 0 B/s upload, stop + cleanup) |
| Embedded in-window player (HTML5 video + hls.js + FFmpeg HLS) | Implemented & verified live in Chrome: HLS/MKV transcode playback, pause/resume, seek, 1.25× native speed, 4×–16× element speed, 25×/50× FFmpeg turbo speed, mute, audio-dub switch (French/English), OpenSubtitles track overlay, stats panel, direct MP4 mode, torrent playback with seeders/peers HUD, progress + history persistence, cache cleanup |
| mpv engine, IPC, command surface (optional external engine) | Implemented & verified live with a real mpv process |
| Player controller: sessions, progress, history, auto subtitles | Implemented & verified live (pause/seek/resume, SRT → WebVTT auto-subtitle picked from OpenSubtitles v3 and attached to mpv, progress + history persisted) |
| Local Axum API (all routes) | Implemented & verified (Rust unit tests + black-box integration tests) |
| React frontend pages, TV mode layout/navigation | Implemented; all pages render with zero console errors in the UI audit; interactive flows pass (Vitest + Playwright scripts) |
| Tauri 2 desktop shell | Implemented & verified on Windows (`cargo build -p laflix-desktop`, launched, window rendered the onboarding UI and called the local API through `api_bootstrap`) |
| Android TV shell (`apps/android/`) | Scaffold only — source provided, not compiled or tested |
| Multi-profile UI, i18n, web playback fallback, `.torrent` files | Not implemented / roadmap |

Full per-phase and per-rule table: [`docs/IMPLEMENTATION_STATUS.md`](docs/IMPLEMENTATION_STATUS.md).

---

## Roadmap

See [`docs/ROADMAP.md`](docs/ROADMAP.md). Highlights: Android JNI embedding of the Rust core and a Media3 playback option, multi-profile UI, web playback fallback, `.torrent` file support, more provider adapters, i18n, and a plugin registry.

---

## Contributing

Contributions are welcome. Read [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) first.

- Development setup and commands: [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md)
- Tests and audit scripts: [`docs/TESTING.md`](docs/TESTING.md)
- Architecture and contracts: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/INTERNAL_CONTRACTS.md`](docs/INTERNAL_CONTRACTS.md)

---

## License

LAFLIX is released under the [MIT License](LICENSE). Copyright (c) 2026 LAFLIX Contributors.

---

## Acknowledgements

- **Stremio add-on protocol** and the **Cinemeta** manifest used for metadata — the open add-on model that LAFLIX speaks.
- **OpenSubtitles v3** Stremio add-on and **WatchHub** — subtitle and availability add-ons listed in the curated registry.
- **rqbit / librqbit** — the Rust BitTorrent client powering torrent streaming.
- **FFmpeg** — transcoding/remuxing to local HLS for the embedded player; **hls.js** for HLS playback in the WebView; **mpv** — optional external playback engine over JSON IPC.
- **Tauri**, **React**, **TanStack Query**, **Vite**, **Tailwind CSS**, **lucide-react**, **framer-motion**, **Zustand** and the Rust ecosystem (Tokio, Axum, SQLx, reqwest, ring, serde).
- The **ffmpeg/mpv** community for format documentation that shaped the media handling.
- Every upstream add-on author and open-source contributor who makes projects like this possible.

LAFLIX does not host, bundle, index or distribute media. Users are responsible for the sources they configure and for complying with the laws that apply to them.
