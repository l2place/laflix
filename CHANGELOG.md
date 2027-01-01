# Changelog

All notable changes to LAFLIX are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.10.0] - 2026-12-30

### Added

- **Anime support across the app.** Added the official **Anime Kitsu** add-on (`community.anime.kitsu`, `https://anime-kitsu.strem.fun/manifest.json`) to the curated registry and featured picks. Profiles that have catalog add-ons but no anime catalog auto-provision it once (persisted marker `anime_addon_provisioned` in `config.json`, so a manual removal is respected). With it installed: **Categories** gains an **Anime** type pill and anime catalogs (Kitsu Trending / Top Airing / Most Popular / Highest Rated) with poster grids; **Discover** shows the anime catalog tabs in its full-width tab bar; **Home** adds the anime catalog rows; **Search** gains an **Anime** kind chip (matches `anime` items and `kitsu:` ids) and includes Kitsu results in fan-out search; anime episode metadata, episode picker, Torrentio streams and next-episode autoplay work through the shared episodic pipeline (`is_episodic_type` covers `series` and `anime`), and episode rows for season-less anime videos default to Season 1.
- **Typeable skip intervals (1–60 s).** Settings → Playback skip sliders now cover 1–60 s for both Skip forward / back and Long skip, and each has an editable numeric field (`widgets::number_input`) beside it: type a value and it clamps live to 1–60, updates the slider immediately, normalises on blur/Enter, and saves with Settings. `Settings::normalize` clamps both fields to 1–60.

- **Torrent streaming engine.** Restored and wired the pure-Rust `laflix-torrent` crate (librqbit 9.1, DHT/tracker metadata, single-file sequential piece priority, localhost-only HTTP range bridge, uploads compiled out with `disable-upload`). Torrent-only add-on sources (Torrentio `infoHash` + `fileIdx`) now show a real **Play** button instead of "Torrent engine pending". Clicking it opens a "Opening torrent stream" overlay while metadata resolves, then hands the bridge URL to the native FFmpeg player — 1080p/4K torrents stream and seek progressively. The engine is created lazily on first use, shares one session across playback, stops the previous torrent when switching sources, and stops on player close. Autoplay-next also accepts torrent-only sources for the next episode.
- **Background stream prefetch.** Opening Details (or picking another episode) starts fetching sources immediately in the background instead of waiting for the Play button, so the Sources list is already populated the moment Play is clicked — matching Stremio's flow.
- **Capped source list.** Sources render the first 40 rows instantly with a **Show all N sources** button for the rest, instead of laying out up to 200 heavy immediate-mode rows every frame; filters and sort changes reset the cap.

### Changed

- **Top-bar expanding search.** Search moved out of Categories, Discover and the Search page into the top navigation, between My List and Add-ons. Collapsed it is a round magnifier button; clicking expands it with an eased width animation into a glass pill that also slides to the centre of the gap between My List and Add-ons. The refined pill uses a soft shadow halo, raised dark glass fill, top sheen, hairline border, animated focus glow and LAFLIX-red ring; glyphs and icons are optically centred vertically, the clear control is a subtle circular X, and an `esc` keycap hint sits on the right while the field is empty. Typing jumps to Search and runs the existing debounced fan-out search live; Enter searches immediately, Esc or an outside click collapses it, and the clear X empties it. The bar now resets every time it closes or the user leaves Search — query, results and loading state clear via `reset_search`, so reopening always starts empty. **Recent searches** (up to 5) are stored in `config.json` (`recent_searches`), deduplicated with prefix cleanup, and shown as a floating dropdown under the bar while it is open and empty: click a row to search it again, or **Clear** to wipe the history. The Search page keeps type chips and results without duplicating the input; Categories and Discover reverted to their clean layouts with no inline search bars. `widgets::search_field*` and the temporary `centered_search` helper were removed.
- Workspace version bumped to 0.10.0; added `librqbit`, `axum`, `tokio-util`, `parking_lot`, `uuid`, `anyhow`, `bytes`, `tower` workspace dependencies and the `laflix-torrent` member.
- `LaflixError` gained `InvalidInput`, `Unsupported`, `Timeout`, `Upstream`, `Conflict` variants plus `code()` for the torrent crate.

### Fixed

- **Scrolling beats the hover preview card.** The floating hover preview on Home now gets out of the way on any wheel input: a scroll event immediately clears the preview and keeps it suppressed for 0.35 s while the scroll is in motion (momentum included), so the overlay can no longer sit under the pointer and swallow the scroll. It returns only after the pointer rests on a card again once scrolling stops.
- **Hover preview thumbnail and title open Details.** Clicking the backdrop art or the title inside the Home hover preview now enters the Details modal for that title, with a pointing-hand cursor on both, matching the Info button.

## [0.9.1] - 2026-12-30

### Changed

- **Borderless frameless window.** Removed the Windows title bar and frame entirely (`with_decorations(false)` plus `DWMWA_BORDER_COLOR = none`), so the app paints edge to edge. Native-feeling window controls (minimise, maximise/restore, close with red hover) are drawn in the top-right corner on every screen — Home, Categories, Discover, onboarding, Details and the player. The top nav background is draggable to move the window (double-click toggles maximise), onboarding/player get a top drag strip, and invisible edge/corner hit zones invoke native resizing with the proper resize cursors. The player's CC/speed buttons shift left to make room; chrome hides in fullscreen playback. Centring now lands exact in the work area since outer size equals client size (1440×900 at 240,66 on 1920×1080).
- **Discover catalog tabs span the full row.** The old small left-aligned chips are replaced by equal-width tabs that stretch edge to edge across the content area. Labels now use the Archivo Black display face (19 px, auto-shrinking to fit narrower windows) paired with a smaller uppercase type tag; the active tab gets white text, a subtle surface lift and a red underline across its slot, inactive tabs are muted with a hover lift. Extra catalogs from more add-ons wrap into balanced rows using the same slot width.
- **Categories filters are now dropdown selects.** Catalog, Genre/Year and Sort render as three compact select boxes inside the filter panel; clicking one opens a styled dropdown list of its options (Catalog rows show add-on + type and check the active catalog; Genre/Year is a scrollable list with the active option checked and brought into view; Sort lists the four orders). Selecting an option applies it and closes the menu; clicking outside, pressing Escape, or toggling the same select closes it, and an outside click that dismisses a menu no longer opens a title underneath. Long lists show a persistent scrollbar. The old inline card grid, chip walls and per-section headers are gone.

### Fixed

- **Details modal dimming after an outside click.** Dismissing Details by clicking the dimmed backdrop raises that backdrop layer to the top of egui's foreground area order. The modal nonce was derived from the currently open details (`unwrap_or(1)`), so the next open reused the same layer ids and inherited the reordered stack — drawing the dim backdrop over the panel and making the whole Details view look dark. `open_details` now advances a monotonic `details_nonce` counter, so every open gets fresh layer ids in the correct order (backdrop → panel → close button) and the modal always renders at full brightness.

## [0.9.0] - 2026-12-30

### Added

- **Categories page.** New top-level **Categories** view that exposes every option catalog add-ons publish, in LAFLIX styling: content-type pills (All / Movies / Series / any other add-on type), catalog picker cards for every supported catalog across enabled add-ons, genre/year chips parsed from each catalog's `genre` extra (wrapping chips, horizontal strip for long year lists), in-catalog search through the `search` extra with debounced server requests (local title/genre filtering for catalogs with no search extra), sort chips (Featured / Top rated / Newest / A–Z), and **Load more** pagination through the `skip` extra with title count, loading spinner, end-of-catalog notice and retry. Stale responses are discarded by request id, duplicate IDs are de-duplicated, and posters prefetch up to 96 titles as results arrive.
- **Collapsible Categories filters.** The filter area is now a single rounded panel with three disclosure sections — Catalog, Genre/Year and Sort — each with an animated chevron and a right-aligned summary of its current value. A **Filters** toggle button beside the type pills hides or shows the whole panel (red count badge for active genre/sort filters, `Clear` beside it when anything including search is active), and the results meta line echoes the active genre and sort so context stays visible while the panel is hidden. Search now spans the full content width above the toolbar, matching the Search page.
- **Catalog extras parsing.** `CatalogOption` now carries genres/options, `genre` required flag, `search`/`skip` support and a `supported` flag; catalogs with unsatisfiable required extras (e.g. `lastVideosIds`) are skipped from Home/Discover/Categories instead of showing error rows.
- **Search type chips.** All / Movies / Series / Other filter applied to fan-out search results.
- **Source filters & sorting.** Details → Sources gains filter chips (All / Playable / Torrent / External) and sort chips (Default / Seeders / Size / Quality, tie-broken by seeders).
- **Library Continue tab.** Continue (in-progress items from the progress table) returns as the first My List tab with its own count and empty state.

### Changed

- **Centred window at launch.** The app now opens dead-centre in the primary monitor's work area on every launch. eframe's `centered` option places the client area, leaving the frame slightly low/right; a Win32 pass on the created HWND measures the real outer window rect (title bar + borders) and centres it against `SPI_GETWORKAREA` without resizing or stealing focus.
- Workspace version bumped to 0.9.0.
- Removed unused player `fit_mode` / `help_open` state left over from planning.

## [0.8.0] - 2026-12-27

### Added

- **Community Add-on browser.** Fetches `https://api.strem.io/addonscollection.json` through the SSRF-guarded client, parses and clamps ~130 add-on manifests, and exposes search, resource filters (All / Catalogs / Streams / Subtitles), paged logo cards and one-click install. Installed rows were rebuilt with dynamic heights, wrapped descriptions, clipped metadata and non-overlapping actions.
- **Subtitle support.** `laflix-addons::fetch_subtitles` / `download_subtitle`, a native SRT/WebVTT parser in `laflix-player`, CC track menu in the player, on-video cue rendering, sync controls (`±0.1 s`, `±0.5 s`, `[` / `]`), persisted subtitle offset, and a best-effort **Auto sync** heuristic (FFmpeg `silencedetect` speech onsets correlated against cue starts).
- **Playback speed up to 100×.** Speed presets 0.25×–100× via top-bar picker or `,` / `.`; `atempo` filter chain with pitch preservation, `setpts` video resampling, FFmpeg `-progress` clock and pacing fixes so audio/video stay together at any speed. Preferred speed is saved.
- **Seeders / speed mini-window.** Parses Torrentio-style `👤 N`, `💾 size`, `⚙ tracker` metadata (plus `behaviorHints.videoSize` and `Seeders:` spellings), shows badges on source rows, and adds a `Stats` playback control: hovering previews the mini-window; tapping pins it for exactly five seconds. Displays source, seeders, size, measured speed (Mb/s + realtime rate), video format, position and subtitle state.
- **Watched library + autoplay next episode.** New `watched_items` table and Library **Watched** tab, mark watched/unwatched from Details, automatic marking on playback end (clearing resume points for manual marks), and an ended overlay with 5-second countdown that finds a stream for the next episode and starts it when *Autoplay next episode* is on.
- **Config & library files.** `AppConfig` writes `%APPDATA%\LAFLIX\config.json` (settings, playback speed, subtitle offset); `LibraryConfig` writes `library.json` (watchlist, favorites, watched, progress, history, add-ons) atomically on every change. Startup hydrates and merges missing entries back into SQLite.
- **Backup export / import + fresh reset.** Settings → **Backup & reset** adds native file-dialog Export (single `laflix-backup-*.json` with format/version/config/library) and Import (accepts combined backup, `config.json` or `library.json` via `parse_imported_profile`), applying it transactionally through `Database::replace_profile`. **Reset everything** uses a two-step red confirmation, runs `Database::reset_all`, rewrites fresh JSON files and returns to onboarding. Onboarding gains a **Restore backup** button for one-click recovery.
- **UI design pass (ui-ux-pro-max).** Raised low-contrast grays and `theme::DIM` to ≥4.5:1 on dark surfaces, added vector Download / Upload / Reset icons, added a distinct red `danger_button` hierarchy for destructive actions, expanded the reset confirmation into a scoped red panel with a clear recovery explanation, and kept spacing on the 8px rhythm.
- **Series resume** selects the last watched episode when opening details from progress; Continue Watching saves progress every five seconds plus on close.

### Fixed

- **Faster thumbnails.** Added a raw-RGBA disk cache for decoded posters/backdrops under the cache directory (`LFX1` header, corrupt files rejected, startup prune to 512 MB); cache hits bypass the network semaphore. Image concurrency raised 8 → 16, poster decode size trimmed 600 → 480 px and backdrops 1600 → 1440 px, catalog responses prefetch their first 24 posters immediately, and home prefetch now follows display order (hero, Continue Watching, then catalog rows) instead of unordered HashMap iteration.
- **Hover preview pop-out.** The preview now stays open while moving the pointer from the card to its buttons via a convex-hull corridor between the card and panel plus a 0.5 s exit grace timer. Pointer containment in the preview/corridor takes priority over hover signals emitted by cards underneath the floating preview, so the popup no longer collapses and aims at another card when reaching for its Play button. Play from the preview opens Details with sources loaded; More info opens Details.
- **Search appearance.** Standard page header, aligned full-width field, posters fetched for the whole result set, title-based fallback cards, and no floating hover overlay on grid pages (Search, Discover, My List).
- Add-ons installed row text no longer collides with the types/URL metadata line.
- Stats window never stays permanently visible and hides while player menus are open.

### Changed

- `NativePlayer` dropped `-re` pacing in favour of paced raw frame/audio readers, progress-file-driven position, probe now reads both duration and bitrate, and `set_speed` restarts the decoder at the current position.
- Audio starts only after the first video frame lands, reducing initial lip-sync drift.
- Workspace version bumped to 0.8.0.

## [0.7.0] - 2026-12-27

### Changed

- **Netflix-style native UI.** Replaced the first plain egui dashboard with a full cinematic interface rendered entirely in Rust via eframe/egui 0.38 + wgpu: dark palette (`#141414` page, `#181818` surfaces, `#E50914` signal red), Archivo Black display type, Inter body type, custom-drawn folded-L logo mark and vector icon set.
- **Motion system.** Per-vertex gradient mesh shading for hero scrims, crossfading billboard hero with Ken Burns drift and animated position dots, staggered row entrance, smooth carousel arrow scrolling, hover-expand preview cards (delay, growth, layer transform, fade), animated modal entrance, animated buttons/switches/sliders/seek bar.
- **In-window native player UI.** Full-window FFmpeg/cpal playback view with auto-hiding controls, gradient scrims, custom seek bar with hover time bubble, skip buttons, volume slider/mute, fullscreen toggle, keyboard shortcuts, preparing/error/ended overlays and saved progress/resume.
- **Details modal** rewritten as a glass-backdrop dialog with pinned close button, metadata chips, action buttons, season/episode picker, live source list and blocked/external source states.
- **All screens reworked:** onboarding, Home (billboard hero, hover previews, Continue Watching, catalog carousels), Discover (catalog picker + poster grid), Search (debounced, generation-guarded), Library (watchlist/favorites/history tabs), Add-ons (curated registry cards, URL install, enable/disable/remove) and Settings (skip intervals, autoplay, local add-ons, storage, clear history).
- **Workspace cleanup.** Removed the abandoned web/Tauri/React/HLS experiment completely; the workspace builds one native binary. Dead code, deprecated egui APIs and all compiler/clippy warnings cleared; `cargo clippy --workspace --all-targets -- -D warnings` is clean.

### Added

- Aspect-correct cover-fit textures with cached guard, async image fetching through the SSRF-guarded client, and bounded decode (12 MiB, thumbnail to display size).
- Keyboard shortcuts in the native player (`Space`, arrows, `M`, `F`, `Esc`).
- Debug-only `LAFLIX_DEV_PAGE` / `LAFLIX_DEV_OPEN` / `LAFLIX_DEV_PLAY` / `LAFLIX_DEV_SEARCH` hooks for deterministic UI smoke tests.
- New native screenshots under `docs/assets/screenshots/`.
- **Native Windows app registration.** `crates/laflix-app/build.rs` embeds the LAFLIX icon and version resource (`ProductName`, `FileDescription`, `ProductVersion`, `FileVersion`) into `laflix.exe` via `winresource`. The app sets `SetCurrentProcessExplicitAppUserModelID("LAFLIX.Desktop")` at startup. `scripts/install-windows.ps1` installs per-user to `%LOCALAPPDATA%\Programs\LAFLIX`, adds a Start Menu shortcut tagged with the same AppUserModelID, registers App Paths and an uninstall entry, and turns `Start_TrackProgs` back on if it was disabled; `scripts/uninstall-windows.ps1` removes the registration while keeping library data.

## [0.6.0] - 2026-12-26

### Changed

- **Pure Rust native rewrite.** Removed the Tauri 2 shell, React/Vite frontend, hls.js, Node toolchain and loopback Axum API from the build. The app is now one native Rust binary (`cargo build --release -p laflix-app` -> `laflix.exe`) rendered with eframe/egui 0.38 on wgpu.
- Playback is handled in-process by `laflix-player`: FFmpeg child processes decode video to raw RGBA frames (1280x720, 30 fps) and audio to PCM; frames are uploaded to an egui texture and audio is played through cpal. Pause/resume and seeking restart the decoder at the current timestamp.
- Rebuilt workspace: `laflix-core`, `laflix-security`, `laflix-database` (SQLite), `laflix-addons` (Stremio protocol), `laflix-player` and `laflix-app`.
- New logo lockup and icon set: vector mark (`crates/laflix-app/assets/logo-mark.svg`), README SVG (`docs/assets/laflix-logo.svg`), cropped raster lockup (`docs/assets/laflix-lockup.png`), window icon (`crates/laflix-app/assets/icon.png`, `icon.ico`).

### Added

- Native screens: onboarding, Home with featured hero and catalog rows, Discover, debounced Search, Details with season/episode picker and source list, Library (watchlist, favorites, history), Add-ons (registry + install by URL + enable/disable/remove), Settings, and the native player view.
- SSRF-guarded HTTP client with DNS resolution checks, pinned addresses, capped bodies, redirect revalidation and HTTPS downgrade refusal.
- SQLite storage for add-ons, settings, library items, watch progress and history, with automatic schema creation.
- Embedded Archivo Black and Inter fonts.
- Unit tests for URL normalisation, manifest parsing, mock add-on protocol round-trips, SSRF IP classification and database round-trips; opt-in live Cinemeta and FFmpeg playback tests.

### Known limitations

- Torrent info-hash streams are listed but not playable yet; Torrentio is not in the curated registry.
- Subtitle resources are not consumed or overlaid yet.
- Direct URL / Local Library providers, add-on configuration fields, TV mode, backup export/import and installers are future work.

## [Unreleased]

### Added

- Repository infrastructure: README, security policy, contributing guide, code of conduct and license.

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
