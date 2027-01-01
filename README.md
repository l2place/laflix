<p align="center">
  <img src="docs/assets/laflix-logo.svg" alt="LAFLIX" width="360">
</p>

<p align="center">
  <strong>Open-source cinematic streaming shell — pure Rust desktop app + browser web app, bring your own sources.</strong><br>
  eframe/egui + wgpu native desktop · React + Vite web app · torrent streaming · Stremio-compatible add-ons · FFmpeg-backed player
</p>

<p align="center">
  <a href="https://laflix.site"><img alt="Website: laflix.site" src="https://img.shields.io/badge/website-laflix.site-E50914.svg"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-E50914.svg"></a>
  <img alt="Rust" src="https://img.shields.io/badge/rust-native%20build-orange.svg">
  <img alt="UI" src="https://img.shields.io/badge/UI-eframe%20%C2%B7%20egui%20%C2%B7%20wgpu-24C8DB.svg">
  <img alt="Web" src="https://img.shields.io/badge/web-React%20%C2%B7%20Vite-61DAFB.svg">
  <a href="CHANGELOG.md"><img alt="Version" src="https://img.shields.io/badge/version-0.10.0-E50914.svg"></a>
</p>

---

## What is LAFLIX

LAFLIX is an open-source, local-first media streaming shell. It ships with **no bundled movies, series, channels, links, or credentials**. You install Stremio-compatible add-ons and point it at sources you already have or are entitled to use.

Version 0.10.0 ships two clients behind the same interface:

- **Native desktop app (pure Rust)** — one native executable built on eframe/egui 0.38 + wgpu, with FFmpeg/cpal playback, torrent streaming through the bundled `laflix-torrent` engine (librqbit), SQLite plus JSON library files and no webview, Tauri, Node.js or browser runtime.
- **Browser web app — [laflix.site](https://laflix.site)** — React 18 + TypeScript + Vite 6, Tailwind CSS 3 and HLS.js. It mirrors the 0.10 design, stores its profile in `localStorage` and streams direct HTTP/HLS sources in the browser; torrent sources stay desktop-only.

- **Metadata and catalogs** come from Stremio-compatible add-ons you install (for example Cinemeta).
- **Streams** come from installed add-ons that expose a `stream` resource. Direct `url` sources play in both apps; Torrentio-style `infoHash` sources play on the desktop app through the torrent engine (the web app lists them as *Torrent · desktop*).
- **Subtitles** come from add-ons exposing the `subtitles` resource (for example OpenSubtitles v3); SRT and WebVTT files are parsed and rendered in the player.
- **Playback** runs in-window on desktop (FFmpeg decodes video/audio, frames through an egui texture, sound via cpal, 0.25×–100× with pitch-preserved audio) and in the browser via HLS.js/HTML5 video (0.25×–16×).
- **Everything is stored locally**: SQLite + `config.json` / `library.json` under your OS profile on the desktop app, and `localStorage` in the browser. No account system, no telemetry.

## Screenshots

| Home | Playback | Settings |
| --- | --- | --- |
| ![Home](docs/assets/screenshots/home.png) | ![Playback](docs/assets/screenshots/player.png) | ![Settings](docs/assets/screenshots/settings.png) |

---

## Feature highlights

- **Netflix-inspired interface** — dark palette (`#141414` page, `#181818` cards, `#E50914` signal red), Archivo Black display type and Inter body type, custom-drawn folded-L mark, gradient-mesh hero shading, rounded controls and custom vector icons. The native app renders it with eframe/egui 0.38 + wgpu; [laflix.site](https://laflix.site) mirrors it in React + Tailwind.
- **Browser web app ([laflix.site](https://laflix.site))** — same design, billboard, card rows, expanding top-bar search with recent searches, Discover tabs, Categories dropdown filters, Add-ons browser, Details modal with source filters/sort, HLS/MP4 player with subtitles, resume, stats mini-window and autoplay next. Profile data lives in `localStorage`; the static bundle deploys to GitHub Pages from `web/`.
- **Borderless frameless desktop window** — no OS title bar or frame; the app paints edge to edge. Custom minimise / maximise-restore / close controls sit in the top-right corner across every view (including onboarding and the player, hidden during fullscreen video). Drag the top nav bar or the onboarding/player top strip to move the window, double-click to toggle maximise, and resize from any edge or corner with native resize cursors. Opens dead-centre in the primary monitor's work area.
- **Billboard hero** — rotating featured titles with crossfade, slow Ken Burns drift, animated position dots, Play and More Info actions; pauses while hovered or when a modal/player is open.
- **Hover preview cards** — a short intent delay expands a focused card (or the hero) into a floating preview with backdrop art, metadata, watchlist toggle, Play and More info buttons. A pointer corridor and grace timer keep the preview open while the cursor travels from the card to its buttons.
- **Carousels** — horizontal catalog rows with smooth arrow scrolling, edge fade, wheel/scroll support within the page, title/year/rating metadata and poster cards.
- **Fast poster & backdrop loading** — decoded images are cached to disk as raw RGBA (`%LOCALAPPDATA%\LAFLIX\images\*.rgba`, pruned to 512 MB); cache hits skip the network queue entirely. Cold loads fetch 16 images at a time (up from 8), prefetch posters as each catalog arrives, and queue visual priority order: hero art → Continue Watching → catalog rows in display order. Posters decode at 480 px and backdrops at 1440 px for quicker decode/upload without visible loss at card and hero sizes.
- **Details modal** — glass backdrop, animated entrance, metadata chips (type, year, runtime, IMDb rating, genres), plot, cast/director, watchlist / favorites / watched actions, season and episode picker for series, and a live source list queried from every enabled stream-capable add-on. Sources can be filtered (All / Playable / Torrent / External) and sorted (Default / Seeders / Size / Quality). Source rows show add-on badges, `SEEDERS N`, file size and tracker/provider when the add-on exposes them (Torrentio-style metadata). Direct `url` and Torrentio-style `infoHash` streams play in-window; external links open in the browser; blocked rows are shown honestly with no Play action.
- **Torrent streaming** — Torrentio-style `infoHash` sources play in-window through the bundled pure-Rust `laflix-torrent` engine (librqbit 9.1): DHT + tracker metadata, largest/selected media file only, sequential piece priority, uploads disabled (`disable-upload`), localhost-only HTTP range bridge feeding FFmpeg. Opening Details prefetches streams in the background, the Sources list shows the first 40 rows with **Show all N sources** for the rest, and clicking Play on a torrent shows a metadata overlay before the player starts. The previous torrent stops when switching sources or closing the player, and autoplay-next supports torrent-only episodes.
- **Native player** — full-window playback with auto-hiding controls, gradient scrims, play/pause, skip back/forward, hover time bubble and scrub on the seek bar, volume slider + mute, fullscreen toggle, error/retry overlay, preparing state and end-of-playback overlay. Progress is saved every five seconds and resumes from the saved position. The web player uses HLS.js for HLS streams and HTML5 video for progressive MP4/WebM.
- **Playback speed 0.25×–100× on desktop, 0.25×–16× on web** — speed picker in the top bar (or `,` / `.` keys), `atempo` audio chain keeps pitch matched, video resampled through `setpts`, position derived from FFmpeg's progress output scaled by speed. The last used speed is persisted in `config.json` (native) or `localStorage` (web).
- **Subtitles & sync** — CC menu lists tracks discovered from enabled subtitle add-ons for the current movie or episode. Selecting a track downloads the file through the guarded HTTP client, parses SRT or WebVTT and renders cues over the video. Sync controls (`-0.5s`, `-0.1s`, `+0.1s`, `+0.5s`, `[` / `]` keys) adjust the delay; **Auto sync** runs a bounded FFmpeg `silencedetect` pass over the first 150 s and correlates subtitle cue starts with speech onsets, applying the best offset when the evidence is strong enough.
- **Stats mini-window** — a `Stats` button sits beside the bottom playback controls. Hover it to preview the mini-window; click/tap it to pin the window for five seconds only. It shows source, seeders, size, measured speed (Mb/s and realtime rate), video format, position and active subtitle/offset.
- **Autoplay next episode** — when a series episode ends, LAFLIX shows an ended overlay with a five-second countdown, fetches a playable source for the next episode across enabled add-ons and starts it automatically (toggle in Settings); Replay and Back to browse stay available.
- **Onboarding** — first-run screen with the LAFLIX identity, a one-click **Install Cinemeta** action, **Browse add-ons**, **Restore backup** for imported profiles, guarded custom add-on URL entry, and a privacy note. After a profile reset, restoring a backup brings add-ons, settings and library straight back.
- **Anime** — first-class anime browsing through the curated **Anime Kitsu** add-on (`https://anime-kitsu.strem.fun/manifest.json`), automatically provisioned once for profiles that have catalog add-ons but no anime catalog (the `anime_addon_provisioned` marker in `config.json` makes a later manual removal stick). It adds an **Anime** type pill in Categories, anime catalog tabs (Kitsu Trending / Top Airing / Most Popular / Highest Rated, plus genre filters) in Categories and Discover, Home anime rows, an **Anime** Search chip, full Kitsu metadata with episode picker, and Torrentio/Torrent streaming for anime episodes including next-episode autoplay. [Anime screenshot](docs/assets/screenshots/anime.png).
- **Home** — featured hero, Continue Watching row (with resume progress bars and resume from last episode for series), and up to four catalog rows per enabled add-on (12 rows total), including the Anime Kitsu rows once provisioned, with skeleton placeholders while loading and error rows when a catalog fails.
- **Categories (Stremio-style browse)** — full-width catalog browser built for every option add-ons expose, wearing the LAFLIX design rather than a fixed Netflix layout. Content-type pills (All / Movies / Series / plus any other add-on types) sit above the filter panel; global search lives in the top navigation bar (see Search). The **Filters** toggle hides or shows a rounded filter panel with three compact dropdown selects — **Catalog** (every catalog across enabled add-ons, listed with add-on and type), **Genre/Year** (ordered options from the catalog's `genre` extra in a scrollable list for long year ranges) and **Sort** (Featured / Top rated / Newest / A–Z). Clicking a select opens its option list with the active choice checked; picking one applies it immediately, while clicking outside or pressing Escape dismisses the list without triggering anything underneath. The Filters button carries a red badge for active genre/sort filters, `Clear` resets everything, and the results meta line echoes the active genre and sort when the panel is hidden. **Load more** paginates through the `skip` extra with count, loading spinner, end-of-catalog notice and retry on failure. Catalogs whose required extras cannot be supplied are skipped cleanly instead of erroring.
- **Discover** — full-width catalog tab bar: every catalog exposed by enabled add-ons gets an equal-width tab across the content row with a bold Archivo Black title, small uppercase type tag, red underline and surface lift on the active tab; extra catalogs wrap into additional rows. Browse the selected catalog in a shared poster grid.
- **Search (top-bar expanding field)** — a magnifier button sits in the top navigation between My List and Add-ons. Clicking it animates open a glass pill (~0.26 s ease-out width expansion) that slides into the centre of the gap between My List and Add-ons, with a red LAFLIX focus ring, soft shadow, top sheen, optically centred text/icons, a circular clear X and an `esc` keycap hint when empty; typing immediately jumps to the Search page and runs debounced fan-out search across every enabled catalog that declares a `search` extra. Enter searches immediately, Esc or an outside click collapses the bar, and the clear X empties it. Collapsing the bar or leaving Search resets it completely — text, results and loading state — so every open starts fresh. While the bar is open and empty, a floating **Recent searches** menu lists up to 5 saved queries (`config.json` `recent_searches`): click one to run it again or hit **Clear** to wipe history. The Search page shows type chips (All / Movies / Series / Anime / Other), live loading state, poster results and fallback title cards; Categories and Discover have no inline search bars. Grids (Search, Discover, Categories, My List) keep lift/border hover and open Details on click.
- **Library** — **Continue** (in-progress titles), My List (watchlist / to-watch), **Watched**, Favorites and History tabs stored in SQLite on desktop and `localStorage` on web; mark titles watched manually from Details or automatically when playback finishes. Marking watched clears the resume point; history entries open details.
- **Add-ons** — install-by-manifest-URL, clean installed rows with wrapped descriptions and clipped metadata, enable/disable switches, uninstall, plus a **community Add-on browser** backed by `https://api.strem.io/addonscollection.json` (~130+ add-ons). The browser supports text search, resource filters (All / Catalogs / Streams / Subtitles), paged cards with logos, versions, descriptions and one-click Install, plus four featured quick picks (Cinemeta, OpenSubtitles v3, WatchHub, Anime Kitsu). Manifests and payloads are validated and clamped; add-ons are data only, never code.
- **Config & library files (desktop)** — `%APPDATA%\LAFLIX\config.json` stores settings, playback speed and subtitle sync; `library.json` stores watchlist, favorites, watched, continue-watching progress, history and installed add-ons. Both files are written automatically on every change (atomic temp-file replace) and merged back into SQLite at startup if the database is missing entries. Paths are shown in Settings → Storage. **Backup & reset** (Settings) provides **Export** (native save dialog → single `laflix-backup-*.json` containing config + library), **Import** (native open dialog accepting a combined backup, plain `config.json` or plain `library.json`) and a confirmed **Reset everything** factory reset. Onboarding also offers **Restore backup** so a reset profile can be restored immediately. The web build provides the same export/import/reset flow against its `localStorage` profile.
- **UI polish pass** — applied the `ui-ux-pro-max` desktop checklist: raised muted/secondary text and hints to ≥4.5:1 contrast (`DIM` token and hard-coded grays), added dedicated vector Download / Upload / Reset icons, introduced a distinct red destructive button hierarchy for reset vs. neutral glass secondary buttons, two-step confirmation with scoped red panel, consistent 8px spacing rhythm, and explicit recovery routes (onboarding Restore backup, Settings Backup & reset).
- **Settings** — skip intervals (normal and long, both 1–60 s, adjustable by slider or by typing directly into the numeric field beside it), autoplay-next, "Allow local-network add-ons" (desktop, applies after restart), volume, storage/config paths, backup/import/reset, clear watch history; the web Settings page adds poster size and the same typeable skip controls.
- **Security** — SSRF guard on every add-on fetch and redirect hop, pinned DNS addresses, hard response size limits, no telemetry, stream and subtitle URL validation before playback launches.

## Project layout

| Path | Purpose |
| --- | --- |
| `crates/laflix-core` | Shared models, `AppPaths`, settings, `profile.rs` (JSON config/library types + atomic writer) |
| `crates/laflix-security` | SSRF-guarded HTTP client with byte caps and redirect checks |
| `crates/laflix-database` | SQLite via SQLx: add-ons, settings, library, watched, progress, history |
| `crates/laflix-addons` | Stremio manifest/catalog/meta/stream/subtitles client, curated registry, community collection parser |
| `crates/laflix-player` | Native FFmpeg + cpal playback engine, subtitle parser, auto-sync heuristic |
| `crates/laflix-torrent` | librqbit BitTorrent streaming engine with localhost HTTP range bridge (uploads disabled) |
| `crates/laflix-app` | Native desktop binary (`laflix`) built on eframe/egui/wgpu |
| `crates/laflix-app/src/app.rs` | Runtime state, async tasks, hover/player/subtitle state machines |
| `crates/laflix-app/src/theme.rs` | Palette, fonts, gradient meshes, vector icons, logo mark, helpers |
| `crates/laflix-app/src/ui/` | `home.rs`, `pages.rs`, `details.rs`, `player.rs`, `widgets.rs`, `mod.rs` |
| `crates/laflix-app/assets/` | Embedded logo, icons (`icon.png`, `icon.ico`, `logo-mark.svg`) and fonts |
| `migrations/0001_init.sql`, `0002_watched.sql` | SQLite schema |
| `scripts/install-windows.ps1`, `uninstall-windows.ps1` | Per-user Windows app registration (Start Menu, App Paths, uninstall entry) |
| `web/` | React 18 + TypeScript + Vite 6 browser client (HLS.js, Tailwind, `localStorage` profile) |
| `web/public/` | Static assets for the web build, `CNAME` (`laflix.site`) and fonts |
| `docs/assets/` | Logo lockup, vector mark and screenshots (home, playback, settings) |

## Architecture

```mermaid
flowchart LR
    APP["laflix-app<br/>eframe + egui + wgpu<br/>single native window"]
    ADDONS["laflix-addons<br/>Stremio protocol"]
    SEC["laflix-security<br/>SSRF guard + capped HTTP"]
    DB["laflix-database<br/>SQLx"]
    FILES["config.json + library.json<br/>atomic JSON mirror"]
    PLAYER["laflix-player<br/>FFmpeg child processes + cpal"]
    TORRENT["laflix-torrent<br/>librqbit + localhost range bridge"]
    SQLITE[("laflix.db")]
    FFMPEG[("ffmpeg / ffprobe")]
    NET[("Configured add-ons<br/>and stream hosts")]

    APP --> ADDONS
    APP --> DB
    APP --> FILES
    APP --> PLAYER
    APP --> TORRENT
    ADDONS --> SEC
    SEC --> NET
    DB --> SQLITE
    PLAYER --> FFMPEG
    TORRENT --> FFMPEG
    FFMPEG --> NET
```

No HTTP API, token, CORS layer or JavaScript runtime exists in the native app: UI and services share one process. The only listening socket is the torrent engine's loopback-only (`127.0.0.1`) HTTP range bridge while a torrent is streaming. Add-on requests and images go directly through `laflix-security`; cached textures are sized to the display. The web build is a static Vite bundle with no backend server.

---

## Requirements

- **Rust stable** — native desktop build, tested on Rust 1.101. No Node.js or npm required for desktop.
- **Node.js 22+** — only for building or developing the browser web app in `web/`.
- **FFmpeg + FFprobe** — required for native desktop playback. LAFLIX looks for:
  1. `LAFLIX_FFMPEG_PATH` / `LAFLIX_FFPROBE_PATH` (or a sibling `ffprobe` next to ffmpeg),
  2. `%LOCALAPPDATA%\LAFLIX\ffmpeg\bin\ffmpeg.exe` on Windows,
  3. `ffmpeg` / `ffprobe` on `PATH`.
  Install with `winget install Gyan.FFmpeg`, `brew install ffmpeg`, or your package manager.
- **Audio output device** — for native sound (video still plays if no audio device is available).
- **Modern browser** — for the web build; HLS playback uses HLS.js and stream hosts must allow CORS.

## Build and run

```bash
# Debug run
cargo run -p laflix-app

# Release binary
cargo build --release -p laflix-app
# -> target/release/laflix.exe (Windows) / target/release/laflix
```

First run opens the onboarding screen. Click **Install Cinemeta** (or install any add-on from **Add-ons**) to populate Home, Discover and Search. Add a stream-capable add-on, open a title, pick a source and press **Play**. Add OpenSubtitles v3 (or another subtitle add-on) to enable the CC menu.

### Build and run the web app

The live browser build is at [laflix.site](https://laflix.site). To run it locally:

```bash
cd web
npm install
npm run dev      # http://127.0.0.1:5173
npm run build    # typecheck + production bundle into web/dist
npm run preview  # serve web/dist on http://127.0.0.1:4173
```

See [`web/README.md`](web/README.md) for the feature list, browser limits and Pages deployment notes.

### Install as a Windows app

The release executable embeds the LAFLIX icon and version info. To register it as a normal per-user Windows app (Start Menu entry, Windows Search / Start result, `Win+R laflix`, and an **Installed apps** uninstall entry):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-windows.ps1
```

What the script does:

- copies `laflix.exe` and `icon.ico` to `%LOCALAPPDATA%\Programs\LAFLIX`
- creates **LAFLIX** in `%APPDATA%\Microsoft\Windows\Start Menu\Programs\LAFLIX.lnk` with the LAFLIX icon and the shared `LAFLIX.Desktop` AppUserModelID (the app sets the same ID at startup for taskbar grouping)
- creates a Desktop shortcut when run with `-DesktopShortcut`; `-Launch` starts the app afterwards
- registers `HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\laflix.exe` and an uninstall entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\LAFLIX`
- re-enables `Start_TrackProgs` if it was `0` — Windows stops updating its Start/Search app index (`AppsIndex.db`) while *Settings → Privacy & security → Recommendations & offers → Improve Start and search results* is off
- notifies the shell so Explorer picks up the new app entry

If Start/Search does not list **LAFLIX** immediately, sign out and back in once (or reboot); Windows rebuilds the Start app list from the Start Menu Programs folder at sign-in. Uninstall from **Settings → Apps → Installed apps → LAFLIX**, or run `scripts\uninstall-windows.ps1` (user data in `%APPDATA%\LAFLIX` is kept).

### Environment variables

| Variable | Default | Purpose |
| --- | --- | --- |
| `LAFLIX_DATA_DIR` | OS data dir + `LAFLIX` (`%APPDATA%\LAFLIX`, `~/.local/share/LAFLIX`) | Root for `laflix.db`, `config.json`, `library.json`, `downloads/`, `logs/` |
| `LAFLIX_CACHE_DIR` | OS cache dir + `LAFLIX` (`%LOCALAPPDATA%\LAFLIX`, `~/.cache/LAFLIX`) | Root for `images/` |
| `LAFLIX_FFMPEG_PATH` | auto-discovered | Explicit FFmpeg executable |
| `LAFLIX_FFPROBE_PATH` | sibling / auto-discovered | Explicit FFprobe executable |
| `RUST_LOG` | `info,laflix_app=debug` | `tracing` filter |

Debug builds also honour `LAFLIX_DEV_PAGE`, `LAFLIX_DEV_OPEN`, `LAFLIX_DEV_PLAY` and `LAFLIX_DEV_SEARCH` for driving smoke tests into a specific view.

### Player shortcuts

| Key | Action |
| --- | --- |
| `Space` | Play / pause |
| `←` / `→` | Skip back / forward |
| `↑` / `↓` | Volume |
| `M` | Mute |
| `F` | Fullscreen |
| `Esc` | Close menu, exit fullscreen, or leave player |
| `,` / `.` | Previous / next playback speed preset |
| `[` / `]` | Subtitle sync -0.1 s / +0.1 s |
| `C` | Subtitles menu |
| `I` | Show stats mini-window for 5 seconds |

## Testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Opt-in live Cinemeta test (network)
cargo test -p laflix-addons -- --ignored live_cinemeta --nocapture

# Opt-in FFmpeg playback test (generates a 3 s test clip with FFmpeg)
$env:LAFLIX_FFMPEG_PATH = "C:\path\to\ffmpeg.exe"
cargo test -p laflix-player -- --ignored --nocapture

# Web typecheck and production build
cd web
npm run build
```

Default suite covers manifest URL normalisation, Stremio manifest parsing, mock add-on catalog/search/meta/stream/subtitle round-trips, community collection parsing, SSRF private-IP classification, database round-trips (including watched items), subtitle parsing/offset estimation, Torrentio metadata parsing (seeders/size/provider), profile JSON round-trips, hover corridor geometry and add-on browser filtering. The opt-in tests verified live Cinemeta (manifest, catalog, metadata) and the native playback pipeline.

## Security summary

- **SSRF guard.** Add-on, subtitle and image fetches resolve the host first; private, loopback, link-local, CGNAT, multicast, benchmarking, documentation and reserved addresses are rejected unless the user enables *Allow local-network add-ons* (read at startup). Connections are pinned to the checked addresses. Redirects are re-validated per hop (max 5) and HTTPS→HTTP downgrades are refused. Every response is read with a hard byte cap.
- **No remote server or account backend.** The native app has no HTTP API or CORS layer; the only local listening socket is the torrent engine's `127.0.0.1` HTTP range bridge while streaming. The web build is a static frontend with no server code.
- **Add-ons are data.** Only JSON is parsed; manifests and payloads are clamped (catalog items, videos, streams, subtitles, description sizes).
- **Stream and subtitle URL validation.** URLs returned by add-ons are validated before FFmpeg launches or a subtitle is downloaded: http/https only, no embedded credentials, no port 0, and public-only DNS resolution unless *Allow local-network add-ons* is enabled. FFmpeg resolves independently, so this does not pin the connection — see [`SECURITY.md`](SECURITY.md). Browser playback relies on the stream host's CORS policy.
- **No accounts, no telemetry.** Data stays in local files on desktop (`config.json` + `library.json`) and in `localStorage` on web. Clearing watch history removes progress and history rows and updates `library.json`.
- **No bundled media and no upload logic.** Torrent uploads are disabled (`disable-upload`) and only the selected media file is read through the loopback bridge.

## Current limitations and roadmap

- **Browser build limits** — `infoHash` torrents cannot join a swarm from a web page and are listed as *Torrent · desktop*; the web player depends on stream-host CORS headers and tops out at 16× speed (native reaches 100×).
- **Subtitle auto sync** — on desktop, a best-effort speech-onset alignment against FFmpeg `silencedetect` output; it reports failure and leaves the offset unchanged when audio is continuous (music/sine) or the evidence is weak. Subtitle styling/positioning is not customisable yet.
- **Sparse/embedded subtitles** are not extracted from containers; only text subtitle URLs from `subtitles` add-ons are downloaded (SRT/WebVTT).
- **Add-on configuration fields** are not implemented yet; install manifests that require setup may expose only their defaults.
- **TV mode / D-pad navigation**, multi-profile UI and Windows installers are future work.

See [`CHANGELOG.md`](CHANGELOG.md) for the 0.10.0, 0.9.x, 0.8.0, 0.7.0 and 0.6.0 entries, and [`web/README.md`](web/README.md) for the browser build.
